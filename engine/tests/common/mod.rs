//! Helpers shared by the end-to-end test files.
#![allow(dead_code)]

use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use turbo_engine::{EngineConfig, Manager, Status};


pub fn data(len: usize) -> Arc<Vec<u8>> {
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
pub async fn serve(body: Arc<Vec<u8>>, ranges: bool, delay_per_64k: Duration) -> String {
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

pub fn config(dir: &std::path::Path, conns: usize) -> EngineConfig {
    EngineConfig { max_concurrent: 3, connections: conns, speed_limit: 0, tools_dir: dir.join("tools") }
}

pub async fn wait_for(m: &Manager, id: &str, want: Status, secs: u64) {
    for _ in 0..secs * 10 {
        if m.get(id).unwrap().status == want { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("timed out waiting for {want:?}: {:?}", m.get(id));
}

pub fn tempdir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("td-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

