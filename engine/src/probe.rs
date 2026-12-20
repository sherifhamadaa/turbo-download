use crate::model::{AddRequest, Category, ProbeInfo};
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_DISPOSITION, CONTENT_RANGE, CONTENT_TYPE, COOKIE, RANGE, REFERER, USER_AGENT};
use std::path::Path;

pub const DEFAULT_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";

pub fn request_headers(referer: Option<&str>, cookies: Option<&str>, ua: Option<&str>) -> HeaderMap {
    let mut h = HeaderMap::new();
    let ua = ua.filter(|s| !s.is_empty()).unwrap_or(DEFAULT_UA);
    if let Ok(v) = HeaderValue::from_str(ua) {
        h.insert(USER_AGENT, v);
    }
    if let Some(r) = referer.filter(|s| !s.is_empty()) {
        if let Ok(v) = HeaderValue::from_str(r) {
            h.insert(REFERER, v);
        }
    }
    if let Some(c) = cookies.filter(|s| !s.is_empty()) {
        if let Ok(v) = HeaderValue::from_str(c) {
            h.insert(COOKIE, v);
        }
    }
    // Ask for the raw bytes so byte ranges line up with the file.
    h.insert("accept-encoding", HeaderValue::from_static("identity"));
    h
}

/// Asks the server for the first byte only: this tells us the final URL after
/// redirects, the size, the file name and whether byte ranges work.
pub async fn probe(client: &reqwest::Client, req: &AddRequest) -> Result<ProbeInfo, String> {
    let headers = request_headers(req.referer.as_deref(), req.cookies.as_deref(), req.user_agent.as_deref());
    let resp = client
        .get(&req.url)
        .headers(headers)
        .header(RANGE, "bytes=0-0")
        .send()
        .await
        .map_err(|e| format!("connection failed: {}", root_cause(&e)))?;

    let status = resp.status();
    if !status.is_success() {
        return Err(format!("server answered {status}"));
    }
    let final_url = resp.url().to_string();
    let content_type = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    let (total_size, resumable) = if status.as_u16() == 206 {
        let total = resp
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.rsplit('/').next())
            .and_then(|s| s.trim().parse::<u64>().ok());
        (total, total.is_some())
    } else {
        (resp.content_length().filter(|&l| l > 0), false)
    };

    let from_header = resp
        .headers()
        .get(CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .and_then(filename_from_disposition);
    drop(resp);

    let mut file_name = req
        .file_name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or(from_header)
        .or_else(|| filename_from_url(&final_url))
        .or_else(|| filename_from_url(&req.url))
        .unwrap_or_else(|| "download".to_string());
    file_name = sanitize_file_name(&file_name);
    if !file_name.contains('.') {
        if let Some(ext) = content_type.as_deref().and_then(ext_for_mime) {
            file_name = format!("{file_name}.{ext}");
        }
    }

    Ok(ProbeInfo {
        category: Category::from_file_name(&file_name),
        final_url,
        file_name,
        total_size,
        resumable,
        content_type,
    })
}

pub fn root_cause(e: &dyn std::error::Error) -> String {
    let mut cur: &dyn std::error::Error = e;
    while let Some(next) = cur.source() {
        cur = next;
    }
    cur.to_string()
}

pub fn filename_from_disposition(v: &str) -> Option<String> {
    // RFC 5987: filename*=UTF-8''name%20here.zip
    for part in v.split(';') {
        let part = part.trim();
        if let Some(rest) = part.strip_prefix("filename*=").or_else(|| part.strip_prefix("FILENAME*=")) {
            let rest = rest.trim_matches('"');
            let encoded = rest.splitn(3, '\'').nth(2).unwrap_or(rest);
            let name = percent_encoding::percent_decode_str(encoded).decode_utf8_lossy().to_string();
            if !name.is_empty() {
                return Some(name);
            }
        }
    }
    for part in v.split(';') {
        let part = part.trim();
        if let Some(rest) = part.strip_prefix("filename=").or_else(|| part.strip_prefix("FILENAME=")) {
            let name = rest.trim().trim_matches('"').to_string();
            let name = percent_encoding::percent_decode_str(&name).decode_utf8_lossy().to_string();
            if !name.is_empty() {
                return Some(name);
            }
        }
    }
    None
}

pub fn filename_from_url(u: &str) -> Option<String> {
    let parsed = url::Url::parse(u).ok()?;
    let last = parsed.path_segments()?.filter(|s| !s.is_empty()).last()?.to_string();
    let name = percent_encoding::percent_decode_str(&last).decode_utf8_lossy().to_string();
    if name.is_empty() { None } else { Some(name) }
}

/// Makes a name that Windows accepts.
pub fn sanitize_file_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let mut out: String = name
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .collect();
    out = out.trim().trim_end_matches(['.', ' ']).to_string();
    let stem = out.split('.').next().unwrap_or("").to_ascii_uppercase();
    const RESERVED: &[&str] = &["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "LPT1", "LPT2", "LPT3"];
    if RESERVED.contains(&stem.as_str()) {
        out = format!("_{out}");
    }
    if out.chars().count() > 180 {
        let (stem, ext) = match out.rsplit_once('.') {
            Some((s, e)) if e.len() <= 10 => (s.to_string(), format!(".{e}")),
            _ => (out.clone(), String::new()),
        };
        out = stem.chars().take(170).collect::<String>() + &ext;
    }
    if out.is_empty() { "download".into() } else { out }
}

fn ext_for_mime(m: &str) -> Option<&'static str> {
    let m = m.split(';').next()?.trim().to_ascii_lowercase();
    Some(match m.as_str() {
        "application/zip" => "zip",
        "application/pdf" => "pdf",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "audio/mpeg" => "mp3",
        "audio/mp4" => "m4a",
        "application/x-msdownload" => "exe",
        "application/vnd.android.package-archive" => "apk",
        "application/x-rar-compressed" | "application/vnd.rar" => "rar",
        "application/x-7z-compressed" => "7z",
        "image/jpeg" => "jpg",
        "image/png" => "png",
        _ => return None,
    })
}

/// "name.zip" -> "name (1).zip" until the name is free (also checks the .tdpart file).
pub fn unique_name(dir: &Path, name: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let free = |n: &str| !dir.join(n).exists() && !dir.join(format!("{n}.tdpart")).exists() && !taken(n);
    if free(name) {
        return name.to_string();
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    for i in 1.. {
        let n = format!("{stem} ({i}){ext}");
        if free(&n) {
            return n;
        }
    }
    unreachable!()
}

/// Like `unique_name` but only looks at finished files (used when renaming
/// our own .tdpart file at the end).
pub fn free_target_name(dir: &Path, name: &str) -> String {
    if !dir.join(name).exists() {
        return name.to_string();
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    (1..).map(|i| format!("{stem} ({i}){ext}")).find(|n| !dir.join(n).exists()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(filename_from_disposition("attachment; filename=\"a b.zip\"").unwrap(), "a b.zip");
        assert_eq!(
            filename_from_disposition("attachment; filename=x.zip; filename*=UTF-8''%D9%85%D9%84%D9%81.zip").unwrap(),
            "ملف.zip"
        );
        assert_eq!(filename_from_url("https://h.com/dir/my%20file.pdf?x=1").unwrap(), "my file.pdf");
        assert_eq!(sanitize_file_name("a:b?c*.zip"), "a_b_c_.zip");
        assert_eq!(sanitize_file_name("con.txt"), "_con.txt");
    }
}
