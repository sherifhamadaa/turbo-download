//! Video tools: yt-dlp reads video pages, ffmpeg joins the picture and the
//! sound that sites like YouTube send separately above 360p.

use crate::state::AppState;
use futures_util::StreamExt;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;
use turbo_engine::video::{find_ffmpeg, ytdlp_download_url, ytdlp_file_name};

const FFMPEG_WIN_URL: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";

#[derive(Clone, Serialize)]
struct ToolProgress {
    step: &'static str,
    done: u64,
    total: u64,
}

pub fn ffmpeg_needed_here() -> bool {
    cfg!(windows)
}

pub fn tools_ready(st: &AppState) -> bool {
    st.tools_dir.join(ytdlp_file_name()).exists() && (find_ffmpeg(&st.tools_dir).is_some() || !ffmpeg_needed_here())
}

async fn download_to(app: &AppHandle, client: &reqwest::Client, url: &str, dest: &Path, step: &'static str) -> Result<(), String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("connection failed: {e}"))?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    let total = resp.content_length().unwrap_or(0);
    let tmp = dest.with_extension("download");
    let mut file = tokio::fs::File::create(&tmp).await.map_err(|e| e.to_string())?;
    let mut done = 0u64;
    let mut last_emit = 0u64;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("connection lost: {e}"))?;
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        done += chunk.len() as u64;
        if done - last_emit > 512 * 1024 || done == total {
            last_emit = done;
            let _ = app.emit("tools_progress", ToolProgress { step, done, total });
        }
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);
    if total > 0 && done != total {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err("download incomplete, try again".into());
    }
    tokio::fs::rename(&tmp, dest).await.map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dest, std::fs::Permissions::from_mode(0o755));
    }
    Ok(())
}

/// Takes ffmpeg.exe and ffprobe.exe out of the downloaded zip.
fn extract_ffmpeg(zip_path: &Path, tools_dir: &Path) -> Result<(), String> {
    let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("damaged ffmpeg archive: {e}"))?;
    let mut found = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.replace('\\', "/");
        let base = name.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
        if base == "ffmpeg.exe" || base == "ffprobe.exe" {
            let out = tools_dir.join(&base);
            let tmp = out.with_extension("part");
            let mut w = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut w).map_err(|e| e.to_string())?;
            drop(w);
            std::fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
            found += 1;
        }
    }
    if found < 2 {
        return Err("ffmpeg was not found in the archive".into());
    }
    Ok(())
}

pub async fn install(app: AppHandle, st: Arc<AppState>) -> Result<(), String> {
    let client = st.mgr.client();
    tokio::fs::create_dir_all(&st.tools_dir).await.map_err(|e| e.to_string())?;
    let ytdlp = st.tools_dir.join(ytdlp_file_name());
    if !ytdlp.exists() {
        download_to(&app, &client, ytdlp_download_url(), &ytdlp, "ytdlp").await?;
    }
    if ffmpeg_needed_here() && find_ffmpeg(&st.tools_dir).is_none() {
        let zip_path: PathBuf = st.tools_dir.join("ffmpeg.zip");
        download_to(&app, &client, FFMPEG_WIN_URL, &zip_path, "ffmpeg").await?;
        let _ = app.emit("tools_progress", ToolProgress { step: "extract", done: 0, total: 0 });
        let dir = st.tools_dir.clone();
        let zp = zip_path.clone();
        let res = tauri::async_runtime::spawn_blocking(move || extract_ffmpeg(&zp, &dir))
            .await
            .map_err(|e| e.to_string())?;
        let _ = tokio::fs::remove_file(&zip_path).await;
        res?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn extracts_ffmpeg_from_zip() {
        let dir = std::env::temp_dir().join(format!("td-ff-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let zp = dir.join("ff.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zp).unwrap());
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, body) in [("ffmpeg-master/bin/ffmpeg.exe", b"FFMPEG" as &[u8]), ("ffmpeg-master/bin/ffprobe.exe", b"PROBE"), ("ffmpeg-master/doc/x.html", b"x")] {
            w.start_file(name, opt).unwrap();
            w.write_all(body).unwrap();
        }
        w.finish().unwrap();
        extract_ffmpeg(&zp, &dir).unwrap();
        assert_eq!(std::fs::read(dir.join("ffmpeg.exe")).unwrap(), b"FFMPEG");
        assert_eq!(std::fs::read(dir.join("ffprobe.exe")).unwrap(), b"PROBE");
        assert!(!dir.join("x.html").exists());
    }
}
