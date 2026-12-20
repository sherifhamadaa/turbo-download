//! End-to-end tests against a small local HTTP server.

use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use turbo_engine::{AddRequest, EngineConfig, Manager, Status};

fn data(len: usize) -> Arc<Vec<u8>> {
    let mut x: u32 = 12345;
    Arc::new(
        (0..len)
            .map(|_| {
                x = x.wrapping_mul(1103515245).wrapping_add(12345);
                (x >> 16) as u8
            })
            .collect(),
    )
}

/// Serves `body` at any path. `ranges` turns byte-range support on or off.
async fn serve(body: Arc<Vec<u8>>, ranges: bool, delay_per_64k: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let (mut sock, _) = listener.accept().await.unwrap();
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let mut req = Vec::new();
                loop {
                    let n = match sock.read(&mut buf).await { Ok(0) | Err(_) => return, Ok(n) => n };
                    req.extend_from_slice(&buf[..n]);
                    if req.windows(4).any(|w| w == b"\r\n\r\n") { break; }
                }
                let text = String::from_utf8_lossy(&req).to_lowercase();
                let total = body.len();
                let range = text.lines().find_map(|l| l.strip_prefix("range: bytes=").map(|r| r.trim().to_string()));
                let (status, start, end) = match (ranges, range) {
                    (true, Some(r)) => {
                        let (a, b) = r.split_once('-').unwrap();
                        let a: usize = a.parse().unwrap();
                        let b: usize = if b.is_empty() { total - 1 } else { b.parse::<usize>().unwrap().min(total - 1) };
                        (206, a, b)
                    }
                    _ => (200, 0, total - 1),
                };
                let mut head = format!(
                    "HTTP/1.1 {} OK\r\nContent-Length: {}\r\nContent-Type: application/zip\r\nConnection: close\r\nContent-Disposition: attachment; filename=\"test file.zip\"\r\n",
                    status, end - start + 1
                );
                if status == 206 {
                    head += &format!("Content-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\n");
                }
                head += "\r\n";
                if sock.write_all(head.as_bytes()).await.is_err() { return; }
                for chunk in body[start..=end].chunks(64 * 1024) {
                    if sock.write_all(chunk).await.is_err() { return; }
                    if !delay_per_64k.is_zero() { tokio::time::sleep(delay_per_64k).await; }
                }
            });
        }
    });
    format!("http://{addr}/files/test.zip")
}

fn config(dir: &std::path::Path, conns: usize) -> EngineConfig {
    EngineConfig { max_concurrent: 3, connections: conns, speed_limit: 0, tools_dir: dir.join("tools") }
}

async fn wait_for(m: &Manager, id: &str, want: Status, secs: u64) {
    for _ in 0..secs * 10 {
        if m.get(id).unwrap().status == want { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("timed out waiting for {want:?}: {:?}", m.get(id));
}

fn tempdir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("td-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn segmented_download_with_pause_and_resume() {
    let body = data(12 * 1024 * 1024 + 777);
    let url = serve(body.clone(), true, Duration::from_millis(60)).await;
    let dir = tempdir("seg");
    let m = Manager::new(&dir, config(&dir, 8));
    let req = AddRequest { url: url.clone(), ..Default::default() };
    let info = m.inspect(&req).await.unwrap();
    assert!(info.resumable);
    assert_eq!(info.total_size, Some(body.len() as u64));
    assert_eq!(info.file_name, "test file.zip");
    let id = m.add_file(req, info, dir.join("out"), None, true);

    wait_for(&m, &id, Status::Downloading, 5).await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    let view = m.list().into_iter().find(|v| v.record.id == id).unwrap();
    assert!(view.record.segments.len() > 1, "should use several connections");
    m.pause(&id);
    wait_for(&m, &id, Status::Paused, 5).await;
    let paused_at = m.get(&id).unwrap().downloaded;
    assert!(paused_at > 0 && paused_at < body.len() as u64);

    m.resume(&id);
    wait_for(&m, &id, Status::Completed, 60).await;
    let rec = m.get(&id).unwrap();
    let got = std::fs::read(rec.target_path()).unwrap();
    assert_eq!(got.len(), body.len());
    if let Some(i) = (0..got.len()).find(|&i| got[i] != body[i]) {
        panic!("file content differs at byte {i}; segments: {:?}", rec.segments);
    }
    assert!(!rec.part_path().exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn server_without_ranges() {
    let body = data(3 * 1024 * 1024);
    let url = serve(body.clone(), false, Duration::ZERO).await;
    let dir = tempdir("single");
    let m = Manager::new(&dir, config(&dir, 8));
    let req = AddRequest { url, ..Default::default() };
    let info = m.inspect(&req).await.unwrap();
    assert!(!info.resumable);
    let id = m.add_file(req, info, dir.join("out"), Some("renamed.zip".into()), true);
    wait_for(&m, &id, Status::Completed, 30).await;
    let rec = m.get(&id).unwrap();
    assert_eq!(rec.file_name, "renamed.zip");
    assert!(std::fs::read(rec.target_path()).unwrap() == *body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn speed_limit_is_respected() {
    let body = data(1024 * 1024);
    let url = serve(body.clone(), true, Duration::ZERO).await;
    let dir = tempdir("limit");
    let mut cfg = config(&dir, 4);
    cfg.speed_limit = 512 * 1024;
    let m = Manager::new(&dir, cfg);
    let req = AddRequest { url, ..Default::default() };
    let info = m.inspect(&req).await.unwrap();
    let t = std::time::Instant::now();
    let id = m.add_file(req, info, dir.join("out"), None, true);
    wait_for(&m, &id, Status::Completed, 30).await;
    assert!(t.elapsed() >= Duration::from_millis(1400), "took {:?}", t.elapsed());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adult_urls_are_refused() {
    let dir = tempdir("filter");
    let m = Manager::new(&dir, config(&dir, 4));
    for (url, page) in [
        ("https://www.pornhub.com/video.mp4", None),
        ("https://cdn.example.com/v.mp4", Some("https://xhamster.com/videos/x")),
    ] {
        let req = AddRequest { url: url.into(), page_url: page.map(String::from), ..Default::default() };
        let err = m.inspect(&req).await.unwrap_err();
        assert!(matches!(err, turbo_engine::AddError::Blocked(_)), "{url}: {err:?}");
    }
    assert!(m.add_video("https://www.xvideos.com/video123".into(), dir.clone(), "best".into(), true).await.is_err());
}
