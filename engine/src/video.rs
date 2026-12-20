//! Video pages (YouTube and the other sites yt-dlp supports) are downloaded
//! by running yt-dlp. Direct video files go through the normal downloader.

use crate::filter;
use crate::task::{Outcome, Progress};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

pub struct VideoJob {
    pub ytdlp: PathBuf,
    pub ffmpeg: Option<PathBuf>,
    pub page_url: String,
    pub save_dir: PathBuf,
    /// "best" or "audio"
    pub format: String,
    pub speed_limit: u64,
    pub cancel: CancellationToken,
    pub progress: Arc<Progress>,
}

pub enum VideoEvent {
    Title(String),
    File(PathBuf),
}

pub fn ytdlp_file_name() -> &'static str {
    if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" }
}

pub fn ytdlp_download_url() -> &'static str {
    if cfg!(windows) {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
    } else if cfg!(target_os = "macos") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos"
    } else {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux"
    }
}

/// ffmpeg next to yt-dlp, or on PATH.
pub fn find_ffmpeg(tools_dir: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let local = tools_dir.join(name);
    if local.exists() {
        return Some(local);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.exists())
}

pub async fn run_video(job: VideoJob, mut on_event: impl FnMut(VideoEvent)) -> Outcome {
    let format = match (job.format.as_str(), job.ffmpeg.is_some()) {
        ("audio", _) => "ba[ext=m4a]/ba/b",
        (_, true) => "bv*+ba/b",
        // Without ffmpeg only files that already hold sound and picture together.
        (_, false) => "b",
    };
    let mut cmd = Command::new(&job.ytdlp);
    cmd.arg("--newline")
        .arg("--no-playlist")
        .arg("--no-colors")
        .arg("--no-simulate")
        .arg("--progress")
        .arg("--continue")
        .arg("-f")
        .arg(format)
        .arg("-P")
        .arg(&job.save_dir)
        .arg("-o")
        .arg("%(title).150B [%(id)s].%(ext)s")
        .arg("--progress-template")
        .arg("download:TDPROG %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s")
        .arg("--print")
        .arg("before_dl:TDTITLE %(title)s")
        .arg("--print")
        .arg("after_move:TDFILE %(filepath)s");
    if let Some(ff) = &job.ffmpeg {
        cmd.arg("--ffmpeg-location").arg(ff);
    }
    if job.speed_limit > 0 {
        cmd.arg("-r").arg(job.speed_limit.to_string());
    }
    cmd.arg("--").arg(&job.page_url);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // no console window

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Outcome::Failed(format!("cannot start yt-dlp: {e}")),
    };
    let mut out = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut err = BufReader::new(child.stderr.take().unwrap()).lines();
    let mut last_err = String::new();
    let mut out_done = false;
    let mut err_done = false;
    job.progress.connections.store(1, Ordering::Relaxed);

    let result = loop {
        if out_done && err_done {
            break None;
        }
        tokio::select! {
            _ = job.cancel.cancelled() => {
                let _ = child.kill().await;
                break Some(Outcome::Cancelled);
            }
            line = out.next_line(), if !out_done => match line {
                Ok(Some(l)) => {
                    if let Some(o) = handle_line(&l, &job, &mut on_event) {
                        let _ = child.kill().await;
                        break Some(o);
                    }
                }
                _ => out_done = true,
            },
            line = err.next_line(), if !err_done => match line {
                Ok(Some(l)) => {
                    if l.contains("ERROR") { last_err = l.replace("ERROR: ", ""); }
                }
                _ => err_done = true,
            },
        }
    };
    job.progress.connections.store(0, Ordering::Relaxed);
    if let Some(o) = result {
        return o;
    }
    match child.wait().await {
        Ok(s) if s.success() => Outcome::Completed,
        Ok(_) => Outcome::Failed(if last_err.is_empty() { "yt-dlp could not download this video".into() } else { last_err }),
        Err(e) => Outcome::Failed(e.to_string()),
    }
}

fn handle_line(l: &str, job: &VideoJob, on_event: &mut impl FnMut(VideoEvent)) -> Option<Outcome> {
    if let Some(rest) = l.strip_prefix("TDPROG ") {
        let mut it = rest.split_whitespace().map(|s| s.parse::<f64>().ok());
        let done = it.next().flatten();
        let total = it.next().flatten().or(it.next().flatten());
        if let Some(d) = done {
            job.progress.downloaded.store(d as u64, Ordering::Relaxed);
        }
        if let Some(t) = total {
            job.progress.total.store(t as u64, Ordering::Relaxed);
        }
    } else if let Some(title) = l.strip_prefix("TDTITLE ") {
        if filter::check_text_rules(title, "video title").is_err() {
            return Some(Outcome::Failed(format!("BLOCKED: {}", filter::BLOCK_MESSAGE_AR)));
        }
        on_event(VideoEvent::Title(title.to_string()));
    } else if let Some(path) = l.strip_prefix("TDFILE ") {
        on_event(VideoEvent::File(PathBuf::from(path)));
    }
    None
}
