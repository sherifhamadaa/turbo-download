use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use turbo_engine::{Category, EngineConfig};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Scheduler {
    pub enabled: bool,
    /// "HH:MM", local time
    pub start_time: String,
    /// "HH:MM" or empty
    pub stop_time: String,
    /// "none" or "shutdown"
    pub after_done: String,
}

impl Default for Scheduler {
    fn default() -> Self {
        Self { enabled: false, start_time: "02:00".into(), stop_time: String::new(), after_done: "none".into() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub download_dir: PathBuf,
    pub category_folders: bool,
    pub max_concurrent: usize,
    pub connections: usize,
    /// KB/s, 0 = no limit
    pub speed_limit_kb: u64,
    pub accepted_terms: bool,
    pub language: String,
    pub video_format: String,
    pub close_to_tray: bool,
    pub ask_before_download: bool,
    pub scheduler: Scheduler,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            download_dir: PathBuf::new(),
            category_folders: true,
            max_concurrent: 3,
            connections: 8,
            speed_limit_kb: 0,
            accepted_terms: false,
            language: "ar".into(),
            video_format: "best".into(),
            close_to_tray: true,
            ask_before_download: true,
            scheduler: Scheduler::default(),
        }
    }
}

impl AppSettings {
    pub fn load(path: &Path, default_dir: PathBuf) -> Self {
        let mut s: AppSettings = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if s.download_dir.as_os_str().is_empty() {
            s.download_dir = default_dir;
        }
        s.sanitize();
        s
    }

    pub fn sanitize(&mut self) {
        self.max_concurrent = self.max_concurrent.clamp(1, 10);
        self.connections = self.connections.clamp(1, 32);
        if !matches!(self.video_format.as_str(), "best" | "audio") && self.video_format.parse::<u32>().is_err() {
            self.video_format = "best".into();
        }
        if !matches!(self.language.as_str(), "ar" | "en") {
            self.language = "ar".into();
        }
    }

    pub fn save(&self, path: &Path) {
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(j) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(path, j);
        }
    }

    pub fn engine_config(&self, tools_dir: &Path) -> EngineConfig {
        EngineConfig {
            max_concurrent: self.max_concurrent,
            connections: self.connections,
            speed_limit: self.speed_limit_kb * 1024,
            tools_dir: tools_dir.to_path_buf(),
        }
    }

    pub fn folder_for(&self, category: Category) -> PathBuf {
        if self.category_folders {
            self.download_dir.join(category.folder_name())
        } else {
            self.download_dir.clone()
        }
    }
}
