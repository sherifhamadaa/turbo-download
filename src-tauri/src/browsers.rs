//! Finds the installed browsers and prepares the extension for each, so the
//! user only has to press "Load unpacked" once.

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize)]
pub struct Browser {
    pub id: &'static str,
    pub name: &'static str,
    /// "chromium" or "firefox"
    pub kind: &'static str,
    #[serde(skip)]
    pub exe: PathBuf,
    #[serde(skip)]
    pub extensions_page: &'static str,
}

struct Known {
    id: &'static str,
    name: &'static str,
    kind: &'static str,
    page: &'static str,
    /// (environment variable, path under it) on Windows
    win: &'static [(&'static str, &'static str)],
    /// program names on Linux / macOS
    unix: &'static [&'static str],
}

const KNOWN: &[Known] = &[
    Known {
        id: "chrome", name: "Google Chrome", kind: "chromium", page: "chrome://extensions",
        win: &[("ProgramFiles", r"Google\Chrome\Application\chrome.exe"), ("ProgramFiles(x86)", r"Google\Chrome\Application\chrome.exe"), ("LOCALAPPDATA", r"Google\Chrome\Application\chrome.exe")],
        unix: &["google-chrome", "google-chrome-stable", "chromium", "chromium-browser"],
    },
    Known {
        id: "edge", name: "Microsoft Edge", kind: "chromium", page: "edge://extensions",
        win: &[("ProgramFiles(x86)", r"Microsoft\Edge\Application\msedge.exe"), ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe")],
        unix: &["microsoft-edge", "microsoft-edge-stable"],
    },
    Known {
        id: "brave", name: "Brave", kind: "chromium", page: "brave://extensions",
        win: &[("ProgramFiles", r"BraveSoftware\Brave-Browser\Application\brave.exe"), ("LOCALAPPDATA", r"BraveSoftware\Brave-Browser\Application\brave.exe")],
        unix: &["brave-browser", "brave"],
    },
    Known {
        id: "opera", name: "Opera", kind: "chromium", page: "opera://extensions",
        win: &[("LOCALAPPDATA", r"Programs\Opera\opera.exe"), ("LOCALAPPDATA", r"Programs\Opera GX\opera.exe")],
        unix: &["opera"],
    },
    Known {
        id: "vivaldi", name: "Vivaldi", kind: "chromium", page: "vivaldi://extensions",
        win: &[("LOCALAPPDATA", r"Vivaldi\Application\vivaldi.exe"), ("ProgramFiles", r"Vivaldi\Application\vivaldi.exe")],
        unix: &["vivaldi", "vivaldi-stable"],
    },
    Known {
        id: "firefox", name: "Mozilla Firefox", kind: "firefox", page: "about:debugging#/runtime/this-firefox",
        win: &[("ProgramFiles", r"Mozilla Firefox\firefox.exe"), ("ProgramFiles(x86)", r"Mozilla Firefox\firefox.exe")],
        unix: &["firefox"],
    },
];

fn find_exe(k: &Known) -> Option<PathBuf> {
    if cfg!(windows) {
        k.win.iter().find_map(|(var, rel)| {
            let base = std::env::var_os(var)?;
            let p = Path::new(&base).join(rel);
            p.exists().then_some(p)
        })
    } else {
        let path = std::env::var_os("PATH")?;
        k.unix
            .iter()
            .find_map(|n| std::env::split_paths(&path).map(|d| d.join(n)).find(|p| p.exists()))
    }
}

pub fn detect() -> Vec<Browser> {
    KNOWN
        .iter()
        .filter_map(|k| {
            find_exe(k).map(|exe| Browser { id: k.id, name: k.name, kind: k.kind, exe, extensions_page: k.page })
        })
        .collect()
}

fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let to = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &to)?;
        } else {
            std::fs::copy(e.path(), to)?;
        }
    }
    Ok(())
}

/// Writes the extension for `kind` into the app's data folder (a path that
/// stays the same across updates) and returns that folder.
pub fn prepare(bundled: &Path, data_dir: &Path, kind: &str) -> Result<PathBuf, String> {
    if !bundled.join("manifest.json").exists() {
        return Err("the extension files are missing from the installation".into());
    }
    let dst = data_dir.join("browser-extension").join(if kind == "firefox" { "firefox" } else { "chromium" });
    copy_dir(bundled, &dst).map_err(|e| e.to_string())?;
    if kind == "firefox" {
        let mpath = dst.join("manifest.json");
        let text = std::fs::read_to_string(&mpath).map_err(|e| e.to_string())?;
        let mut m: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        m["background"] = serde_json::json!({ "scripts": ["filter.js", "background.js"] });
        m["browser_specific_settings"] = serde_json::json!({
            "gecko": { "id": "turbo-download@sherifhamadaa", "strict_min_version": "115.0" }
        });
        std::fs::write(&mpath, serde_json::to_vec_pretty(&m).unwrap()).map_err(|e| e.to_string())?;
    }
    Ok(dst)
}

/// Keeps already-installed copies of the extension up to date after an app update.
pub fn refresh_installed(bundled: &Path, data_dir: &Path) {
    for kind in ["chromium", "firefox"] {
        if data_dir.join("browser-extension").join(kind).exists() {
            let _ = prepare(bundled, data_dir, kind);
        }
    }
}

pub fn open_extensions_page(b: &Browser) -> Result<(), String> {
    let mut cmd = std::process::Command::new(&b.exe);
    cmd.arg(b.extensions_page);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn firefox_manifest_is_rewritten() {
        let bundled = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../extension");
        let data = std::env::temp_dir().join(format!("td-ext-{}", std::process::id()));
        let dir = super::prepare(&bundled, &data, "firefox").unwrap();
        let m: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(m["background"]["scripts"][1], "background.js");
        assert!(m["background"].get("service_worker").is_none());
        assert_eq!(m["browser_specific_settings"]["gecko"]["id"], "turbo-download@sherifhamadaa");
        let c = super::prepare(&bundled, &data, "chromium").unwrap();
        assert!(c.join("icons/icon128.png").exists());
    }
}
