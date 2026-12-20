use crate::settings::AppSettings;
use crate::state::{AppState, Pending};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;
use tauri_plugin_opener::OpenerExt;
use turbo_engine::video::{find_ffmpeg, probe_video_url, ytdlp_file_name, VideoProbe};
use turbo_engine::{AddError, AddRequest, DownloadView, ProbeInfo};

type St<'a> = State<'a, Arc<AppState>>;

#[derive(Serialize)]
pub struct Snapshot {
    downloads: Vec<DownloadView>,
    ytdlp_installed: bool,
    ffmpeg_found: bool,
    tools_ready: bool,
    pending: usize,
}

#[tauri::command]
pub fn snapshot(st: St) -> Snapshot {
    Snapshot {
        downloads: st.mgr.list(),
        ytdlp_installed: st.tools_dir.join(ytdlp_file_name()).exists(),
        ffmpeg_found: find_ffmpeg(&st.tools_dir).is_some(),
        tools_ready: crate::tools::tools_ready(&st),
        pending: st.pending.lock().unwrap().len(),
    }
}

#[derive(Serialize)]
pub struct AppInfo {
    settings: AppSettings,
    version: &'static str,
    bridge_port: u16,
}

#[tauri::command]
pub fn app_info(st: St) -> AppInfo {
    AppInfo { settings: st.settings.read().unwrap().clone(), version: env!("CARGO_PKG_VERSION"), bridge_port: crate::bridge::PORT }
}

#[tauri::command]
pub fn save_settings(st: St, settings: AppSettings) -> AppSettings {
    let mut s = settings;
    s.accepted_terms = st.settings.read().unwrap().accepted_terms || s.accepted_terms;
    st.update_settings(s);
    st.settings.read().unwrap().clone()
}

#[tauri::command]
pub fn accept_terms(st: St) {
    let mut s = st.settings.read().unwrap().clone();
    s.accepted_terms = true;
    st.update_settings(s);
}

#[derive(Serialize)]
pub struct Inspected {
    info: ProbeInfo,
    save_dir: PathBuf,
}

#[tauri::command]
pub async fn inspect(st: St<'_>, request: AddRequest) -> Result<Inspected, AddError> {
    let info = st.mgr.inspect(&request).await?;
    let save_dir = st.settings.read().unwrap().folder_for(info.category);
    Ok(Inspected { info, save_dir })
}

#[tauri::command]
pub fn add_download(
    st: St,
    request: AddRequest,
    info: ProbeInfo,
    save_dir: String,
    file_name: Option<String>,
    start: bool,
) -> Result<String, String> {
    if !st.settings.read().unwrap().accepted_terms {
        return Err("terms not accepted".into());
    }
    let dir = if save_dir.trim().is_empty() { st.settings.read().unwrap().folder_for(info.category) } else { PathBuf::from(save_dir) };
    Ok(st.mgr.add_file(request, info, dir, file_name, start))
}

#[tauri::command]
pub async fn add_video(st: St<'_>, page_url: String, format: String, start: bool) -> Result<String, AddError> {
    if !st.settings.read().unwrap().accepted_terms {
        return Err(AddError::Invalid("terms not accepted".into()));
    }
    let dir = {
        let s = st.settings.read().unwrap();
        s.folder_for(if format == "audio" { turbo_engine::Category::Music } else { turbo_engine::Category::Video })
    };
    st.mgr.add_video(page_url, dir, format, start).await
}

/// One video or a playlist: lists what the link holds before anything downloads.
#[tauri::command]
pub async fn inspect_video(st: St<'_>, page_url: String) -> Result<VideoProbe, AddError> {
    let url = page_url.trim().to_string();
    if url::Url::parse(&url).map(|u| !matches!(u.scheme(), "http" | "https")).unwrap_or(true) {
        return Err(AddError::Invalid("الرابط غير صحيح".into()));
    }
    st.mgr.check_allowed(&[url.as_str()], None).await?;
    let ytdlp = st.tools_dir.join(ytdlp_file_name());
    if !ytdlp.exists() {
        return Err(AddError::Invalid("YTDLP_MISSING".into()));
    }
    let mut probe = probe_video_url(&ytdlp, &url).await.map_err(AddError::Network)?;
    if !probe.is_playlist && probe.entries.iter().all(|e| e.blocked) {
        return Err(AddError::Blocked(turbo_engine::filter::BLOCK_MESSAGE_AR.into()));
    }
    for e in probe.entries.iter_mut() {
        if !e.blocked && st.mgr.check_allowed(&[e.url.as_str()], Some(&e.title)).await.is_err() {
            e.blocked = true;
        }
    }
    Ok(probe)
}

#[derive(serde::Deserialize)]
pub struct VideoItem {
    url: String,
    title: Option<String>,
}

/// Adds every chosen video of a playlist as its own download, in a folder
/// named after the playlist.
#[tauri::command]
pub async fn add_videos(
    st: St<'_>,
    items: Vec<VideoItem>,
    format: String,
    folder: Option<String>,
    start: bool,
) -> Result<usize, AddError> {
    if !st.settings.read().unwrap().accepted_terms {
        return Err(AddError::Invalid("terms not accepted".into()));
    }
    let mut dir = {
        let s = st.settings.read().unwrap();
        s.folder_for(if format == "audio" { turbo_engine::Category::Music } else { turbo_engine::Category::Video })
    };
    if let Some(f) = folder.filter(|f| !f.trim().is_empty()) {
        dir = dir.join(turbo_engine::probe::sanitize_file_name(&f));
    }
    let mut added = 0;
    for it in items {
        if st.mgr.add_video_titled(it.url, it.title, dir.clone(), format.clone(), start).await.is_ok() {
            added += 1;
        }
    }
    Ok(added)
}

#[tauri::command]
pub fn take_pending(st: St) -> Vec<Pending> {
    std::mem::take(&mut *st.pending.lock().unwrap())
}

#[tauri::command]
pub fn pause(st: St, id: String) {
    st.mgr.pause(&id);
}

#[tauri::command]
pub fn resume(st: St, id: String) {
    st.mgr.resume(&id);
}

#[tauri::command]
pub fn remove(st: St, id: String, delete_file: bool) {
    st.mgr.remove(&id, delete_file);
}

#[tauri::command]
pub fn pause_all(st: St) {
    st.mgr.pause_all();
}

#[tauri::command]
pub fn resume_all(st: St) {
    st.mgr.resume_all();
}

#[tauri::command]
pub fn remove_completed(st: St) {
    st.mgr.remove_completed();
}

#[tauri::command]
pub fn open_file(app: tauri::AppHandle, st: St, id: String) -> Result<(), String> {
    let rec = st.mgr.get(&id).ok_or("not found")?;
    app.opener().open_path(rec.target_path().to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_folder(app: tauri::AppHandle, st: St, id: Option<String>) -> Result<(), String> {
    match id.and_then(|id| st.mgr.get(&id)) {
        Some(rec) if rec.target_path().exists() => app.opener().reveal_item_in_dir(rec.target_path()).map_err(|e| e.to_string()),
        Some(rec) => {
            let _ = std::fs::create_dir_all(&rec.save_dir);
            app.opener().open_path(rec.save_dir.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
        }
        None => {
            let dir = st.settings.read().unwrap().download_dir.clone();
            let _ = std::fs::create_dir_all(&dir);
            app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
        }
    }
}

/// Downloads yt-dlp and (on Windows) ffmpeg into the app's tools folder.
#[tauri::command]
pub async fn install_video_tools(app: tauri::AppHandle, st: St<'_>) -> Result<(), String> {
    crate::tools::install(app, st.inner().clone()).await
}

#[tauri::command]
pub fn read_clipboard(app: tauri::AppHandle) -> String {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    app.clipboard().read_text().unwrap_or_default()
}

#[tauri::command]
pub fn write_clipboard(app: tauri::AppHandle, text: String) {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    let _ = app.clipboard().write_text(text);
}

#[tauri::command]
pub fn list_browsers() -> Vec<crate::browsers::Browser> {
    crate::browsers::detect()
}

#[derive(Serialize)]
pub struct ExtensionSetup {
    path: String,
    kind: String,
    name: String,
    opened: bool,
}

/// Puts the extension in a fixed folder, copies that folder's path and opens
/// the browser on its extensions page.
#[tauri::command]
pub fn setup_extension(app: tauri::AppHandle, st: St, browser: String) -> Result<ExtensionSetup, String> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    let b = crate::browsers::detect().into_iter().find(|b| b.id == browser).ok_or("browser not found")?;
    let dir = crate::browsers::prepare(&st.bundled_extension, &st.data_dir, b.kind)?;
    let shown = if b.kind == "firefox" { dir.join("manifest.json") } else { dir.clone() };
    let path = shown.to_string_lossy().to_string();
    let _ = app.clipboard().write_text(path.clone());
    let opened = crate::browsers::open_extensions_page(&b).is_ok();
    Ok(ExtensionSetup { path, kind: b.kind.into(), name: b.name.into(), opened })
}

#[tauri::command]
pub fn open_extension_folder(app: tauri::AppHandle, st: St, kind: String) -> Result<(), String> {
    let dir = crate::browsers::prepare(&st.bundled_extension, &st.data_dir, &kind)?;
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_shutdown(st: St) {
    crate::scheduler::cancel_shutdown(&st);
}

#[tauri::command]
pub fn quit_app(app: tauri::AppHandle, st: St) {
    crate::quit(&app, &st);
}
