use crate::filter::{ContentFilter, BLOCK_MESSAGE_AR, BLOCK_MESSAGE_EN};
use crate::limiter::RateLimiter;
use crate::model::*;
use crate::probe::{self, request_headers};
use crate::task::{self, Job, Outcome, Progress};
use crate::video::{self, VideoEvent, VideoJob};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EngineConfig {
    pub max_concurrent: usize,
    pub connections: usize,
    /// Bytes per second for all downloads together. 0 = no limit.
    pub speed_limit: u64,
    /// Where yt-dlp (and optionally ffmpeg) live.
    pub tools_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", content = "message", rename_all = "snake_case")]
pub enum AddError {
    Blocked(String),
    Invalid(String),
    Network(String),
}

impl std::fmt::Display for AddError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AddError::Blocked(m) | AddError::Invalid(m) | AddError::Network(m) => f.write_str(m),
        }
    }
}

struct Runtime {
    cancel: CancellationToken,
    progress: Arc<Progress>,
}

struct Entry {
    rec: DownloadRecord,
    rt: Option<Runtime>,
    speed: f64,
    last_bytes: u64,
    /// Set when the user removed this download while it was running: `Some(delete_file)`.
    /// The worker removes the entry and its files when it stops.
    doomed: Option<bool>,
}

struct Inner {
    client: reqwest::Client,
    filter: ContentFilter,
    limiter: Arc<RateLimiter>,
    config: RwLock<EngineConfig>,
    entries: Mutex<Vec<Entry>>,
    store_path: PathBuf,
    dirty: AtomicBool,
    queue_idle_flag: AtomicBool,
}

#[derive(Clone)]
pub struct Manager {
    inner: Arc<Inner>,
}

pub fn build_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(45))
        .redirect(reqwest::redirect::Policy::limited(15))
        .build()
        .expect("http client")
}

impl Manager {
    /// Must be called inside a tokio runtime.
    pub fn new(data_dir: &Path, config: EngineConfig) -> Manager {
        let client = build_client();
        let store_path = data_dir.join("downloads.json");
        let records: Vec<DownloadRecord> = std::fs::read(&store_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let entries = records
            .into_iter()
            .map(|mut rec| {
                if matches!(rec.status, Status::Downloading) {
                    rec.status = Status::Paused;
                }
                Entry { rec, rt: None, speed: 0.0, last_bytes: 0, doomed: None }
            })
            .collect();
        let inner = Arc::new(Inner {
            filter: ContentFilter::new(client.clone()),
            client,
            limiter: Arc::new(RateLimiter::new(config.speed_limit)),
            config: RwLock::new(config),
            entries: Mutex::new(entries),
            store_path,
            dirty: AtomicBool::new(false),
            queue_idle_flag: AtomicBool::new(true),
        });
        let m = Manager { inner };
        let m2 = m.clone();
        tokio::spawn(async move { m2.tick_loop().await });
        m
    }

    pub fn client(&self) -> reqwest::Client {
        self.inner.client.clone()
    }

    pub fn set_config(&self, cfg: EngineConfig) {
        self.inner.limiter.set_rate(cfg.speed_limit);
        *self.inner.config.write().unwrap() = cfg;
    }

    pub fn config(&self) -> EngineConfig {
        self.inner.config.read().unwrap().clone()
    }

    /// Runs the filter only (used by the browser bridge before showing a dialog).
    pub async fn check_allowed(&self, urls: &[&str], file_name: Option<&str>) -> Result<(), AddError> {
        self.inner
            .filter
            .check(urls, file_name)
            .await
            .map_err(|b| {
                eprintln!("blocked: {}", b.reason);
                AddError::Blocked(format!("{BLOCK_MESSAGE_AR}\n\n{BLOCK_MESSAGE_EN}"))
            })
    }

    /// Filter + ask the server about the file.
    pub async fn inspect(&self, req: &AddRequest) -> Result<ProbeInfo, AddError> {
        let parsed = url::Url::parse(req.url.trim()).map_err(|_| AddError::Invalid("الرابط غير صحيح".into()))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(AddError::Invalid("يدعم البرنامج روابط http و https فقط".into()));
        }
        let pre: Vec<&str> = [Some(req.url.as_str()), req.page_url.as_deref(), req.referer.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        self.check_allowed(&pre, req.file_name.as_deref()).await?;
        let info = probe::probe(&self.inner.client, req).await.map_err(AddError::Network)?;
        if info.content_type.as_deref().is_some_and(|c| c.to_ascii_lowercase().starts_with("text/html")) {
            return Err(AddError::Invalid("IS_WEBPAGE".into()));
        }
        self.check_allowed(&[info.final_url.as_str()], Some(&info.file_name)).await?;
        Ok(info)
    }

    pub fn add_file(&self, req: AddRequest, info: ProbeInfo, save_dir: PathBuf, file_name: Option<String>, start: bool) -> String {
        let wanted = probe::sanitize_file_name(file_name.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or(&info.file_name));
        let mut entries = self.inner.entries.lock().unwrap();
        let name = probe::unique_name(&save_dir, &wanted, &|n| {
            entries.iter().any(|e| e.rec.save_dir == save_dir && e.rec.file_name == n && e.rec.status != Status::Completed)
        });
        let id = uuid::Uuid::new_v4().to_string();
        let rec = DownloadRecord {
            id: id.clone(),
            kind: Kind::File,
            url: req.url,
            final_url: Some(info.final_url),
            page_url: req.page_url,
            referer: req.referer,
            cookies: req.cookies,
            user_agent: req.user_agent,
            category: Category::from_file_name(&name),
            file_name: name,
            save_dir,
            total_size: info.total_size,
            downloaded: 0,
            resumable: info.resumable,
            status: if start { Status::Queued } else { Status::Paused },
            error: None,
            segments: vec![],
            video_format: None,
            planned_name: None,
            created_at: Utc::now(),
            finished_at: None,
        };
        entries.push(Entry { rec, rt: None, speed: 0.0, last_bytes: 0, doomed: None });
        self.inner.dirty.store(true, Ordering::Relaxed);
        id
    }

    pub async fn add_video(&self, page_url: String, save_dir: PathBuf, format: String, start: bool) -> Result<String, AddError> {
        self.add_video_titled(page_url, None, save_dir, format, start).await
    }

    /// `title` is shown until yt-dlp reports the real one.
    pub async fn add_video_titled(
        &self,
        page_url: String,
        title: Option<String>,
        save_dir: PathBuf,
        format: String,
        start: bool,
    ) -> Result<String, AddError> {
        let parsed = url::Url::parse(page_url.trim()).map_err(|_| AddError::Invalid("الرابط غير صحيح".into()))?;
        self.check_allowed(&[page_url.as_str()], None).await?;
        let host = parsed.host_str().unwrap_or("video").to_string();
        let id = uuid::Uuid::new_v4().to_string();
        let rec = DownloadRecord {
            id: id.clone(),
            kind: Kind::Video,
            url: page_url.clone(),
            final_url: None,
            page_url: Some(page_url),
            referer: None,
            cookies: None,
            user_agent: None,
            file_name: title.filter(|t| !t.trim().is_empty()).unwrap_or_else(|| format!("Video - {host}")),
            save_dir,
            category: if format == "audio" { Category::Music } else { Category::Video },
            total_size: None,
            downloaded: 0,
            resumable: true,
            status: if start { Status::Queued } else { Status::Paused },
            error: None,
            segments: vec![],
            video_format: Some(format),
            planned_name: None,
            created_at: Utc::now(),
            finished_at: None,
        };
        self.inner.entries.lock().unwrap().push(Entry { rec, rt: None, speed: 0.0, last_bytes: 0, doomed: None });
        self.inner.dirty.store(true, Ordering::Relaxed);
        Ok(id)
    }

    pub fn list(&self) -> Vec<DownloadView> {
        let entries = self.inner.entries.lock().unwrap();
        entries
            .iter()
            .map(|e| {
                let mut rec = e.rec.clone();
                let mut connections = 0;
                if let Some(rt) = &e.rt {
                    rec.downloaded = rt.progress.downloaded.load(Ordering::Relaxed);
                    connections = rt.progress.connections.load(Ordering::Relaxed);
                    if rec.kind == Kind::File {
                        rec.segments = rt.progress.segments();
                    } else {
                        let t = rt.progress.total.load(Ordering::Relaxed);
                        if t > 0 {
                            rec.total_size = Some(t);
                        }
                    }
                }
                rec.cookies = None; // never sent to the UI
                let speed = if rec.status == Status::Downloading { e.speed as u64 } else { 0 };
                let eta_secs = match (rec.total_size, speed) {
                    (Some(t), s) if s > 0 && t >= rec.downloaded => Some((t - rec.downloaded) / s),
                    _ => None,
                };
                DownloadView { record: rec, speed, eta_secs, connections }
            })
            .collect()
    }

    pub fn resume(&self, id: &str) {
        let mut entries = self.inner.entries.lock().unwrap();
        if let Some(e) = entries.iter_mut().find(|e| e.rec.id == id) {
            if matches!(e.rec.status, Status::Paused | Status::Failed) {
                e.rec.status = Status::Queued;
                e.rec.error = None;
                self.inner.dirty.store(true, Ordering::Relaxed);
            }
        }
    }

    pub fn pause(&self, id: &str) {
        let mut entries = self.inner.entries.lock().unwrap();
        if let Some(e) = entries.iter_mut().find(|e| e.rec.id == id) {
            match e.rec.status {
                Status::Queued => e.rec.status = Status::Paused,
                Status::Downloading => {
                    if let Some(rt) = &e.rt {
                        rt.cancel.cancel();
                    }
                }
                _ => {}
            }
            self.inner.dirty.store(true, Ordering::Relaxed);
        }
    }

    pub fn pause_all(&self) {
        let ids: Vec<String> = self.inner.entries.lock().unwrap().iter().map(|e| e.rec.id.clone()).collect();
        ids.iter().for_each(|id| self.pause(id));
    }

    pub fn resume_all(&self) {
        let ids: Vec<String> = self.inner.entries.lock().unwrap().iter().map(|e| e.rec.id.clone()).collect();
        ids.iter().for_each(|id| self.resume(id));
    }

    /// Removes from the list. With `delete_file`, the file on disk goes too.
    /// A running download is stopped first; its entry and files are removed when the worker has ended.
    pub fn remove(&self, id: &str, delete_file: bool) {
        let removed = {
            let mut entries = self.inner.entries.lock().unwrap();
            let Some(i) = entries.iter().position(|e| e.rec.id == id) else { return };
            if let Some(rt) = &entries[i].rt {
                rt.cancel.cancel();
                entries[i].doomed = Some(delete_file);
                None
            } else {
                Some(entries.remove(i).rec)
            }
        };
        self.inner.dirty.store(true, Ordering::Relaxed);
        if let Some(rec) = removed {
            delete_files(&rec, delete_file);
        }
    }

    pub fn remove_completed(&self) {
        self.inner.entries.lock().unwrap().retain(|e| e.rec.status != Status::Completed);
        self.inner.dirty.store(true, Ordering::Relaxed);
    }

    pub fn get(&self, id: &str) -> Option<DownloadRecord> {
        self.inner.entries.lock().unwrap().iter().find(|e| e.rec.id == id).map(|e| e.rec.clone())
    }

    /// True once all queued and running downloads have ended (used by the scheduler).
    pub fn is_idle(&self) -> bool {
        !self
            .inner
            .entries
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e.rec.status, Status::Queued | Status::Downloading))
    }

    pub fn save_now(&self) {
        let records: Vec<DownloadRecord> = self.list().into_iter().map(|v| {
            let mut r = v.record;
            // keep cookies on disk so resumes of signed-in downloads still work
            if let Some(e) = self.inner.entries.lock().unwrap().iter().find(|e| e.rec.id == r.id) {
                r.cookies = e.rec.cookies.clone();
            }
            r
        }).collect();
        if let Ok(json) = serde_json::to_vec_pretty(&records) {
            if let Some(dir) = self.inner.store_path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let tmp = self.inner.store_path.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, &self.inner.store_path);
            }
        }
        self.inner.dirty.store(false, Ordering::Relaxed);
    }

    async fn tick_loop(self) {
        let mut tick: u64 = 0;
        let mut interval = tokio::time::interval(Duration::from_millis(500));
        loop {
            interval.tick().await;
            tick += 1;
            let any_running = {
                let mut entries = self.inner.entries.lock().unwrap();
                let mut running = 0;
                for e in entries.iter_mut() {
                    if let Some(rt) = &e.rt {
                        let now = rt.progress.downloaded.load(Ordering::Relaxed);
                        let delta = now.saturating_sub(e.last_bytes) as f64 * 2.0;
                        e.speed = if e.speed == 0.0 { delta } else { e.speed * 0.7 + delta * 0.3 };
                        e.last_bytes = now;
                    }
                    if e.rec.status == Status::Downloading {
                        running += 1;
                    }
                }
                let max = self.inner.config.read().unwrap().max_concurrent.max(1);
                let mut to_start = vec![];
                for e in entries.iter_mut() {
                    if running >= max {
                        break;
                    }
                    if e.rec.status == Status::Queued && e.rt.is_none() {
                        e.rec.status = Status::Downloading;
                        let progress = Arc::new(Progress::from_segments(&e.rec.segments, e.rec.downloaded));
                        let cancel = CancellationToken::new();
                        e.rt = Some(Runtime { cancel: cancel.clone(), progress: progress.clone() });
                        e.speed = 0.0;
                        e.last_bytes = e.rec.downloaded;
                        to_start.push((e.rec.clone(), cancel, progress));
                        running += 1;
                    }
                }
                drop(entries);
                for (rec, cancel, progress) in to_start {
                    self.inner.dirty.store(true, Ordering::Relaxed);
                    let me = self.clone();
                    tokio::spawn(async move { me.run(rec, cancel, progress).await });
                }
                running > 0
            };
            self.inner.queue_idle_flag.store(!any_running, Ordering::Relaxed);
            if self.inner.dirty.load(Ordering::Relaxed) || (any_running && tick.is_multiple_of(6)) {
                self.save_now();
            }
        }
    }

    async fn run(self, rec: DownloadRecord, cancel: CancellationToken, progress: Arc<Progress>) {
        let outcome = match rec.kind {
            Kind::File => self.run_file(&rec, cancel, progress.clone()).await,
            Kind::Video => self.run_video(&rec, cancel, progress.clone()).await,
        };
        let mut entries = self.inner.entries.lock().unwrap();
        let Some(i) = entries.iter().position(|e| e.rec.id == rec.id) else { return };
        let e = &mut entries[i];
        e.rec.downloaded = progress.downloaded.load(Ordering::Relaxed);
        if e.rec.kind == Kind::File {
            e.rec.segments = progress.segments();
        }
        e.rt = None;
        e.speed = 0.0;
        match outcome {
            Ok(Outcome::Completed) => {
                e.rec.status = Status::Completed;
                e.rec.finished_at = Some(Utc::now());
                if let Some(t) = e.rec.total_size {
                    e.rec.downloaded = t;
                } else {
                    e.rec.total_size = Some(e.rec.downloaded);
                }
                e.rec.segments.clear();
            }
            Ok(Outcome::Cancelled) => {
                e.rec.status = Status::Paused;
                if !e.rec.resumable {
                    e.rec.downloaded = 0;
                }
            }
            Ok(Outcome::Failed(msg)) | Err(msg) => {
                e.rec.status = Status::Failed;
                e.rec.error = Some(msg);
            }
        }
        if let Some(delete_file) = e.doomed {
            let removed = entries.remove(i).rec;
            drop(entries);
            delete_files(&removed, delete_file);
        }
        self.inner.dirty.store(true, Ordering::Relaxed);
    }

    async fn run_file(&self, rec: &DownloadRecord, cancel: CancellationToken, progress: Arc<Progress>) -> Result<Outcome, String> {
        let cfg = self.config();
        let job = Job {
            client: self.inner.client.clone(),
            url: rec.final_url.clone().unwrap_or_else(|| rec.url.clone()),
            headers: request_headers(rec.referer.as_deref(), rec.cookies.as_deref(), rec.user_agent.as_deref()),
            part_path: rec.part_path(),
            total: rec.total_size.unwrap_or(0),
            max_connections: cfg.connections.clamp(1, 32),
            limiter: self.inner.limiter.clone(),
            cancel,
            progress,
        };
        let outcome = if rec.resumable && rec.total_size.is_some() {
            task::run_ranged(job).await
        } else {
            task::run_single(job).await
        };
        if matches!(outcome, Outcome::Completed) {
            let final_name = probe::free_target_name(&rec.save_dir, &rec.file_name);
            let target = rec.save_dir.join(&final_name);
            tokio::fs::rename(rec.part_path(), &target)
                .await
                .map_err(|e| format!("cannot rename the finished file: {e}"))?;
            if final_name != rec.file_name {
                if let Some(e) = self.inner.entries.lock().unwrap().iter_mut().find(|e| e.rec.id == rec.id) {
                    e.rec.file_name = final_name;
                }
            }
        }
        Ok(outcome)
    }

    async fn run_video(&self, rec: &DownloadRecord, cancel: CancellationToken, progress: Arc<Progress>) -> Result<Outcome, String> {
        let cfg = self.config();
        let ytdlp = cfg.tools_dir.join(video::ytdlp_file_name());
        if !ytdlp.exists() {
            return Err("YTDLP_MISSING".into());
        }
        tokio::fs::create_dir_all(&rec.save_dir).await.map_err(|e| e.to_string())?;
        let job = VideoJob {
            ytdlp,
            ffmpeg: video::find_ffmpeg(&cfg.tools_dir),
            page_url: rec.url.clone(),
            save_dir: rec.save_dir.clone(),
            format: rec.video_format.clone().unwrap_or_else(|| "best".into()),
            speed_limit: cfg.speed_limit,
            cancel,
            progress,
        };
        let id = rec.id.clone();
        let inner = self.inner.clone();
        let outcome = video::run_video(job, move |ev| {
            let mut entries = inner.entries.lock().unwrap();
            if let Some(e) = entries.iter_mut().find(|e| e.rec.id == id) {
                match ev {
                    VideoEvent::Title(t) => e.rec.file_name = t,
                    VideoEvent::Planned(p) => {
                        e.rec.planned_name = p.file_name().map(|n| n.to_string_lossy().to_string());
                    }
                    VideoEvent::File(p) => {
                        if let Some(n) = p.file_name() {
                            e.rec.file_name = n.to_string_lossy().to_string();
                            e.rec.category = Category::from_file_name(&e.rec.file_name);
                        }
                        if let Some(d) = p.parent() {
                            e.rec.save_dir = d.to_path_buf();
                        }
                    }
                }
            }
            inner.dirty.store(true, Ordering::Relaxed);
        })
        .await;
        if matches!(outcome, Outcome::Completed) {
            let path = self.get(&rec.id).map(|r| r.target_path());
            if let Some(Ok(m)) = path.map(std::fs::metadata) {
                progress_set(&self.inner, &rec.id, m.len());
            }
        }
        Ok(outcome)
    }
}

/// Deletes what a removed download left on disk.
fn delete_files(rec: &DownloadRecord, delete_file: bool) {
    let done = rec.status == Status::Completed;
    match rec.kind {
        Kind::File => {
            if !done || delete_file {
                let _ = std::fs::remove_file(rec.part_path());
            }
        }
        Kind::Video => {
            for p in rec.video_partials() {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    if delete_file && done {
        let _ = std::fs::remove_file(rec.target_path());
    }
}

fn progress_set(inner: &Inner, id: &str, size: u64) {
    if let Some(e) = inner.entries.lock().unwrap().iter_mut().find(|e| e.rec.id == id) {
        e.rec.total_size = Some(size);
        if let Some(rt) = &e.rt {
            rt.progress.downloaded.store(size, Ordering::Relaxed);
        }
    }
}
