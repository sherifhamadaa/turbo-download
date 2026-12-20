//! Adult-content filter. It cannot be switched off from the app.
//!
//! Three layers, any one of them blocks:
//! 1. Built-in rules: adult top-level domains, known adult site names and
//!    keywords in the host name, the URL path and the file name.
//! 2. Cloudflare "1.1.1.1 for Families" DNS (adult + malware categories),
//!    asked over HTTPS. A blocked host resolves to 0.0.0.0.
//! 3. The page the download started from is checked too, so a video served
//!    from a neutral CDN is still blocked when the page itself is adult.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const BLOCK_MESSAGE_AR: &str =
    "تم منع هذا التحميل: المصدر مصنّف كمحتوى إباحي أو ضار. البرنامج لا يسمح بتحميل هذا النوع من المحتوى.";
pub const BLOCK_MESSAGE_EN: &str =
    "Download blocked: the source is classified as adult or harmful content. This program does not allow downloading it.";

const BLOCKED_TLDS: &[&str] = &["xxx", "porn", "sex", "adult"];

/// Matched anywhere inside the host name.
const HOST_SUBSTRINGS: &[&str] = &[
    "porn", "xvideo", "xnxx", "xhamster", "redtube", "youporn", "brazzers", "onlyfans",
    "chaturbate", "spankbang", "eporner", "hentai", "xxx", "camsoda", "stripchat",
    "bongacams", "livejasmin", "fansly", "rule34", "motherless", "tnaflix", "drtuber",
    "tube8", "hclips", "txxx", "erome", "faphouse", "manyvids", "clips4sale",
    "naughtyamerica", "realitykings", "bangbros", "mofos", "playboy", "camgirl", "milf",
    "fapello", "thothub", "nudevista", "sexvid", "sextube", "hqporner", "beeg.",
    "javhd", "javlibrary", "missav", "supjav", "jable.tv", "hanime", "noodlemagazine",
];

/// Matched as a whole word in the host, the URL path or the file name.
const WORD_TOKENS: &[&str] = &[
    "porn", "porno", "pornhub", "xxx", "sex", "sexy", "nsfw", "hentai", "nude", "nudes",
    "naked", "milf", "xvideos", "xnxx", "onlyfans", "camgirl", "camgirls", "erotic",
    "erotica", "boobs", "pussy", "fuck", "fucking", "blowjob", "anal", "jav",
];

/// Arabic words, matched anywhere in the decoded URL or file name.
const ARABIC_SUBSTRINGS: &[&str] = &["سكس", "اباحي", "إباحي", "اباحيه", "إباحية", "اباحية", "افلام_جنس", "افلام جنس", "عاري"];

#[derive(Debug, Clone)]
pub struct Blocked {
    pub reason: String,
}

pub struct ContentFilter {
    client: reqwest::Client,
    cache: Mutex<HashMap<String, (bool, Instant)>>,
    use_dns: bool,
}

impl ContentFilter {
    pub fn new(client: reqwest::Client) -> Self {
        Self { client, cache: Mutex::new(HashMap::new()), use_dns: true }
    }

    /// For tests: rules only, no network.
    pub fn offline() -> Self {
        Self {
            client: reqwest::Client::new(),
            cache: Mutex::new(HashMap::new()),
            use_dns: false,
        }
    }

    /// Checks every URL given (download URL, final URL, page, referer) and
    /// the file name. Returns Err when any of them is adult content.
    pub async fn check(&self, urls: &[&str], file_name: Option<&str>) -> Result<(), Blocked> {
        for u in urls.iter().filter(|u| !u.is_empty()) {
            check_url_rules(u)?;
        }
        if let Some(name) = file_name {
            check_text_rules(name, "file name")?;
        }
        if self.use_dns {
            for u in urls.iter().filter(|u| !u.is_empty()) {
                if let Ok(parsed) = url::Url::parse(u) {
                    if let Some(host) = parsed.host_str() {
                        if self.dns_blocked(host).await {
                            return Err(Blocked { reason: format!("family DNS blocks {host}") });
                        }
                    }
                }
            }
        }
        Ok(())
    }

    async fn dns_blocked(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        if host == "localhost" || host.parse::<std::net::IpAddr>().is_ok() || !host.contains('.') {
            return false;
        }
        if let Some((blocked, until)) = self.cache.lock().unwrap().get(&host).copied() {
            if Instant::now() < until {
                return blocked;
            }
        }
        let (blocked, ttl) = match self.query_family_dns(&host).await {
            Some(b) => (b, Duration::from_secs(6 * 3600)),
            // Network trouble: the built-in rules have already run, so let it through
            // rather than breaking every download on networks that block DoH. Remember
            // the failure for a few minutes so a long playlist doesn't wait on each video.
            None => (false, Duration::from_secs(5 * 60)),
        };
        self.cache.lock().unwrap().insert(host, (blocked, Instant::now() + ttl));
        blocked
    }

    async fn query_family_dns(&self, host: &str) -> Option<bool> {
        let resp = self
            .client
            .get("https://family.cloudflare-dns.com/dns-query")
            .query(&[("name", host), ("type", "A")])
            .header("accept", "application/dns-json")
            .timeout(Duration::from_secs(4))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let v: serde_json::Value = resp.json().await.ok()?;
        let answers = v.get("Answer").and_then(|a| a.as_array())?;
        Some(answers.iter().any(|a| {
            matches!(a.get("data").and_then(|d| d.as_str()), Some("0.0.0.0") | Some("::"))
        }))
    }
}

fn blocked(what: &str, word: &str) -> Blocked {
    Blocked { reason: format!("{what} matches \"{word}\"") }
}

pub fn check_url_rules(raw: &str) -> Result<(), Blocked> {
    let Ok(u) = url::Url::parse(raw) else {
        return check_text_rules(raw, "address");
    };
    if let Some(host) = u.host_str() {
        let host = host.to_ascii_lowercase();
        if let Some(tld) = host.trim_end_matches('.').rsplit('.').next() {
            if BLOCKED_TLDS.contains(&tld) {
                return Err(blocked("domain", tld));
            }
        }
        for s in HOST_SUBSTRINGS {
            if host.contains(s) {
                return Err(blocked("site", s));
            }
        }
        for w in words(&host) {
            if WORD_TOKENS.contains(&w.as_str()) {
                return Err(blocked("site", &w));
            }
        }
    }
    let rest = format!("{}?{}", u.path(), u.query().unwrap_or(""));
    check_text_rules(&rest, "address")
}

pub fn check_text_rules(text: &str, what: &str) -> Result<(), Blocked> {
    let decoded = percent_encoding::percent_decode_str(text).decode_utf8_lossy().to_lowercase();
    for s in ARABIC_SUBSTRINGS {
        if decoded.contains(s) {
            return Err(blocked(what, s));
        }
    }
    for w in words(&decoded) {
        if WORD_TOKENS.contains(&w.as_str()) {
            return Err(blocked(what, &w));
        }
    }
    Ok(())
}

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_adult_sites() {
        for u in [
            "https://www.pornhub.com/view_video.php?x=1",
            "https://cdn.xvideos-cdn.com/v.mp4",
            "https://example.xxx/a.zip",
            "https://files.example.com/my-sex-tape.mp4",
            "https://example.com/%D8%B3%D9%83%D8%B3.mp4",
            "https://onlyfans.com/x",
        ] {
            assert!(check_url_rules(u).is_err(), "{u} should be blocked");
        }
        assert!(check_text_rules("Hot NSFW clip.mp4", "file name").is_err());
    }

    #[test]
    fn allows_normal_sites() {
        for u in [
            "https://www.essex.ac.uk/files/handbook.pdf",
            "https://download.visualstudio.microsoft.com/vs.exe",
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe",
            "https://www.youtube.com/watch?v=abc",
            "https://example.com/Middlesex-report.pdf",
            "https://example.com/ميكانيكا.pdf",
            "https://releases.ubuntu.com/24.04/ubuntu-24.04-desktop-amd64.iso",
        ] {
            assert!(check_url_rules(u).is_ok(), "{u} should be allowed");
        }
    }
}
