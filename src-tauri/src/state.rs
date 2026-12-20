use crate::settings::AppSettings;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, RwLock};
use turbo_engine::{AddError, AddRequest, Manager};

#[derive(Clone, Debug, Serialize)]
pub struct Pending {
    pub id: u64,
    /// "file" or "video"
    pub kind: String,
    pub request: AddRequest,
}

static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Pending {
    pub fn file(request: AddRequest) -> Self {
        Self { id: NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed), kind: "file".into(), request }
    }
    pub fn video(page_url: String) -> Self {
        Self {
            id: NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            kind: "video".into(),
            request: AddRequest { url: page_url.clone(), page_url: Some(page_url), ..Default::default() },
        }
    }
}

pub struct AppState {
    pub mgr: Manager,
    pub settings: RwLock<AppSettings>,
    pub settings_path: PathBuf,
    pub tools_dir: PathBuf,
    pub data_dir: PathBuf,
    pub bundled_extension: PathBuf,
    pub pending: Mutex<Vec<Pending>>,
    pub shutdown_scheduled: AtomicBool,
}

impl AppState {
    pub fn push_pending(&self, p: Pending) {
        let mut q = self.pending.lock().unwrap();
        if !q.iter().any(|x| x.request.url == p.request.url) {
            q.push(p);
        }
    }

    pub fn update_settings(&self, mut s: AppSettings) {
        s.sanitize();
        s.save(&self.settings_path);
        self.mgr.set_config(s.engine_config(&self.tools_dir));
        *self.settings.write().unwrap() = s;
    }

    pub async fn add_without_dialog(&self, req: AddRequest) -> Result<String, AddError> {
        let info = self.mgr.inspect(&req).await?;
        let dir = self.settings.read().unwrap().folder_for(info.category);
        Ok(self.mgr.add_file(req, info, dir, None, true))
    }
}
