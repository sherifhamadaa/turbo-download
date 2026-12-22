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
    Planned(PathBuf),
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
    let (format, sort) = format_args(&job.format, job.ffmpeg.is_some());
    let mut cmd = Command::new(&job.ytdlp);
    cmd.arg("--newline")
        .arg("--no-playlist")
        .arg("--no-colors")
        .arg("--no-simulate")
        .arg("--progress")
        .arg("--continue")
        .arg("-f")
        .arg(&format)
        .arg("-S")
        .arg(&sort)
        .arg("--merge-output-format")
        .arg("mp4")
        .arg("-P")
        .arg(&job.save_dir)
        .arg("-o")
        .arg("%(title).150B [%(id)s].%(ext)s")
        .arg("--progress-template")
        .arg("download:TDPROG %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s")
        .arg("--print")
        .arg("before_dl:TDTITLE %(title)s")
        .arg("--print")
        .arg("before_dl:TDPLAN %(filename)s")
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

/// "best", "audio" or a height such as "1080" -> yt-dlp format and sort order.
/// mp4/m4a are preferred at equal quality so the file plays everywhere.
pub fn format_args(quality: &str, has_ffmpeg: bool) -> (String, String) {
    if quality == "audio" {
        return ("ba[ext=m4a]/ba/b".into(), "ext:m4a".into());
    }
    let sort = match quality.parse::<u32>() {
        Ok(h) => format!("res:{h},ext:mp4:m4a"),
        Err(_) => "res,ext:mp4:m4a".into(),
    };
    // Without ffmpeg only files that hold sound and picture together can be used.
    let format = if has_ffmpeg { "bv*+ba/b" } else { "b" };
    (format.into(), sort)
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
    } else if let Some(path) = l.strip_prefix("TDPLAN ") {
        on_event(VideoEvent::Planned(PathBuf::from(path)));
    } else if let Some(path) = l.strip_prefix("TDFILE ") {
        on_event(VideoEvent::File(PathBuf::from(path)));
    }
    None
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct PlaylistEntry {
    pub url: String,
    pub title: String,
    pub blocked: bool,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct VideoProbe {
    pub is_playlist: bool,
    pub title: String,
    pub entries: Vec<PlaylistEntry>,
    /// Video heights the single video offers, highest first (empty for playlists).
    pub heights: Vec<u32>,
}

/// Reads what a link holds without downloading: one video, or the list of
/// videos in a playlist.
pub async fn probe_video_url(ytdlp: &Path, url: &str) -> Result<VideoProbe, String> {
    let mut cmd = Command::new(ytdlp);
    cmd.arg("--flat-playlist")
        .arg("--yes-playlist")
        .arg("-J")
        .arg("--no-warnings")
        .arg("--")
        .arg(url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = tokio::time::timeout(std::time::Duration::from_secs(180), cmd.output())
        .await
        .map_err(|_| "reading the link took too long".to_string())?
        .map_err(|e| format!("cannot start yt-dlp: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let line = err.lines().rev().find(|l| l.contains("ERROR")).unwrap_or("yt-dlp could not read this link");
        return Err(line.replace("ERROR: ", ""));
    }
    parse_probe_json(&String::from_utf8_lossy(&out.stdout), url)
}

pub fn parse_probe_json(json: &str, original_url: &str) -> Result<VideoProbe, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| "unexpected answer from yt-dlp".to_string())?;
    let title = v.get("title").and_then(|t| t.as_str()).unwrap_or("").to_string();
    let is_playlist = v.get("_type").and_then(|t| t.as_str()) == Some("playlist");
    if !is_playlist {
        let url = v
            .get("webpage_url")
            .and_then(|u| u.as_str())
            .unwrap_or(original_url)
            .to_string();
        let blocked = filter::check_text_rules(&title, "video title").is_err();
        let mut heights: Vec<u32> = v
            .get("formats")
            .and_then(|f| f.as_array())
            .map(|fs| {
                fs.iter()
                    .filter(|f| f.get("vcodec").and_then(|c| c.as_str()).is_some_and(|c| c != "none"))
                    .filter_map(|f| f.get("height").and_then(|h| h.as_u64()))
                    .map(|h| h as u32)
                    .filter(|&h| h >= 144)
                    .collect()
            })
            .unwrap_or_default();
        heights.sort_unstable_by(|a, b| b.cmp(a));
        heights.dedup();
        return Ok(VideoProbe { is_playlist: false, title: title.clone(), entries: vec![PlaylistEntry { url, title, blocked }], heights });
    }
    let entries = v
        .get("entries")
        .and_then(|e| e.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|e| {
                    let id = e.get("id").and_then(|x| x.as_str()).unwrap_or("");
                    let url = e
                        .get("url")
                        .and_then(|x| x.as_str())
                        .or_else(|| e.get("webpage_url").and_then(|x| x.as_str()))
                        .map(|u| u.to_string())
                        .filter(|u| u.starts_with("http"))
                        .or_else(|| {
                            (e.get("ie_key").and_then(|x| x.as_str()) == Some("Youtube") && !id.is_empty())
                                .then(|| format!("https://www.youtube.com/watch?v={id}"))
                        })?;
                    let t = e.get("title").and_then(|x| x.as_str()).unwrap_or(id).to_string();
                    let blocked = filter::check_text_rules(&t, "video title").is_err() || filter::check_url_rules(&url).is_err();
                    Some(PlaylistEntry { url, title: t, blocked })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if entries.is_empty() {
        return Err("the playlist is empty or private".into());
    }
    Ok(VideoProbe { is_playlist: true, title, entries, heights: vec![] })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_youtube_playlist() {
        let json = r#"{"_type":"playlist","id":"PL1","title":"Rust course","entries":[
            {"_type":"url","ie_key":"Youtube","id":"aaa","url":"https://www.youtube.com/watch?v=aaa","title":"Lesson 1"},
            {"_type":"url","ie_key":"Youtube","id":"bbb","url":"bbb","title":"Lesson 2"},
            {"_type":"url","ie_key":"Youtube","id":"ccc","url":"https://www.youtube.com/watch?v=ccc","title":"hot nsfw clip"}]}"#;
        let p = parse_probe_json(json, "https://www.youtube.com/playlist?list=PL1").unwrap();
        assert!(p.is_playlist);
        assert_eq!(p.title, "Rust course");
        assert_eq!(p.entries.len(), 3);
        assert_eq!(p.entries[1].url, "https://www.youtube.com/watch?v=bbb");
        assert!(!p.entries[0].blocked && p.entries[2].blocked);
    }

    #[test]
    fn parses_single_video() {
        let json = r#"{"id":"aaa","title":"One video","webpage_url":"https://www.youtube.com/watch?v=aaa","formats":[
            {"vcodec":"none","acodec":"mp4a"},{"vcodec":"avc1","height":360},{"vcodec":"avc1","height":1080},
            {"vcodec":"vp9","height":1080},{"vcodec":"vp9","height":2160},{"vcodec":"avc1","height":720}]}"#;
        let p = parse_probe_json(json, "https://youtu.be/aaa").unwrap();
        assert!(!p.is_playlist);
        assert_eq!(p.heights, vec![2160, 1080, 720, 360]);
        assert_eq!(format_args("720", true), ("bv*+ba/b".to_string(), "res:720,ext:mp4:m4a".to_string()));
        assert_eq!(format_args("best", false).0, "b");
        assert_eq!(p.entries.len(), 1);
        assert_eq!(p.entries[0].url, "https://www.youtube.com/watch?v=aaa");
    }
}
