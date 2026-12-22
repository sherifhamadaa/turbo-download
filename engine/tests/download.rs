//! End-to-end tests against a small local HTTP server.

mod common;

use common::*;
use std::time::Duration;
use turbo_engine::{AddRequest, Manager, Status};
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
