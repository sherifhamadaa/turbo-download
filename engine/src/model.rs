use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Queued,
    Downloading,
    Paused,
    Completed,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    File,
    Video,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Compressed,
    Documents,
    Music,
    Programs,
    Video,
    General,
}

impl Category {
    pub fn from_file_name(name: &str) -> Category {
        let ext = name
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "tgz" | "zst" | "cab" | "lz" => {
                Category::Compressed
            }
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "rtf" | "odt"
            | "ods" | "odp" | "epub" | "csv" => Category::Documents,
            "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" | "opus" | "wma" => Category::Music,
            "exe" | "msi" | "apk" | "dmg" | "pkg" | "deb" | "rpm" | "appimage" | "iso" | "img"
            | "bin" | "msix" | "appx" => Category::Programs,
            "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "3gp" | "mpg"
            | "mpeg" | "ts" => Category::Video,
            _ => Category::General,
        }
    }

    pub fn folder_name(self) -> &'static str {
        match self {
            Category::Compressed => "Compressed",
            Category::Documents => "Documents",
            Category::Music => "Music",
            Category::Programs => "Programs",
            Category::Video => "Video",
            Category::General => "General",
        }
    }
}

/// One byte range of a segmented download. `end` is inclusive; the segment is
/// finished when `pos > end`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SegmentState {
    pub start: u64,
    pub pos: u64,
    pub end: u64,
}

impl SegmentState {
    pub fn remaining(&self) -> u64 {
        (self.end + 1).saturating_sub(self.pos)
    }
    pub fn done(&self) -> bool {
        self.pos > self.end
    }
}

/// Everything the browser (or the user) knows about a download request.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AddRequest {
    pub url: String,
    #[serde(default)]
    pub page_url: Option<String>,
    #[serde(default)]
    pub referer: Option<String>,
    #[serde(default)]
    pub cookies: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub file_name: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DownloadRecord {
    pub id: String,
    pub kind: Kind,
    pub url: String,
    pub final_url: Option<String>,
    pub page_url: Option<String>,
    pub referer: Option<String>,
    pub cookies: Option<String>,
    pub user_agent: Option<String>,
    pub file_name: String,
    pub save_dir: PathBuf,
    pub category: Category,
    pub total_size: Option<u64>,
    pub downloaded: u64,
    pub resumable: bool,
    pub status: Status,
    pub error: Option<String>,
    pub segments: Vec<SegmentState>,
    #[serde(default)]
    pub video_format: Option<String>,
    /// Output file name yt-dlp reports before the download starts. Used to find partial files.
    #[serde(default)]
    pub planned_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

impl DownloadRecord {
    pub fn target_path(&self) -> PathBuf {
        self.save_dir.join(&self.file_name)
    }
    pub fn part_path(&self) -> PathBuf {
        self.save_dir.join(format!("{}.tdpart", self.file_name))
    }
    /// Files yt-dlp leaves behind for an unfinished video (`*.part`, `*.ytdl`, `*.temp`).
    pub fn video_partials(&self) -> Vec<PathBuf> {
        let Some(stem) = self
            .planned_name
            .as_deref()
            .and_then(|n| Path::new(n).file_stem())
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
        else {
            return Vec::new();
        };
        let prefix = format!("{stem}.");
        let Ok(dir) = std::fs::read_dir(&self.save_dir) else { return Vec::new() };
        dir.filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name().to_str().is_some_and(|n| {
                    n.starts_with(&prefix) && (n.contains(".part") || n.ends_with(".ytdl") || n.contains(".temp"))
                })
            })
            .map(|e| e.path())
            .collect()
    }
}

/// What the UI shows for one row.
#[derive(Clone, Debug, Serialize)]
pub struct DownloadView {
    #[serde(flatten)]
    pub record: DownloadRecord,
    pub speed: u64,
    pub eta_secs: Option<u64>,
    pub connections: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProbeInfo {
    pub final_url: String,
    pub file_name: String,
    pub total_size: Option<u64>,
    pub resumable: bool,
    pub content_type: Option<String>,
    pub category: Category,
}
