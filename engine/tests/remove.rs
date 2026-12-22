//! Removing downloads: running, paused, and video partial files.

mod common;

use common::*;
use std::time::Duration;
use turbo_engine::{AddRequest, DownloadRecord, Kind, Manager, Status};

/// Regression: a Tauri sync command runs outside the tokio runtime. Removing a download there used to panic
/// (`tokio::spawn` without a reactor), which closed the application.
#[test]
fn removing_outside_a_runtime_does_not_panic() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempdir("outside-runtime");
    let url = rt.block_on(serve(data(1024 * 1024), true, Duration::ZERO));
    let m = rt.block_on(async { Manager::new(&dir, config(&dir, 4)) });
    let req = AddRequest { url, ..Default::default() };
    let info = rt.block_on(m.inspect(&req)).unwrap();
    let id = m.add_file(req, info, dir.join("out"), None, false);
    m.remove(&id, true);
    assert!(m.get(&id).is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn removing_a_running_download_deletes_its_partial_file() {
    let body = data(8 * 1024 * 1024);
    let url = serve(body.clone(), true, Duration::from_millis(40)).await;
    let dir = tempdir("running-remove");
    let m = Manager::new(&dir, config(&dir, 4));
    let req = AddRequest { url, ..Default::default() };
    let info = m.inspect(&req).await.unwrap();
    let id = m.add_file(req, info, dir.join("out"), None, true);
    wait_for(&m, &id, Status::Downloading, 5).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let part = m.get(&id).unwrap().part_path();
    assert!(part.exists());

    m.remove(&id, true);
    for _ in 0..100 {
        if m.get(&id).is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(m.get(&id).is_none(), "entry must be gone once the worker stops");
    assert!(!part.exists(), "partial file must be deleted");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn removing_a_paused_download_deletes_its_partial_file() {
    let body = data(8 * 1024 * 1024);
    let url = serve(body, true, Duration::from_millis(40)).await;
    let dir = tempdir("paused-remove");
    let m = Manager::new(&dir, config(&dir, 4));
    let req = AddRequest { url, ..Default::default() };
    let info = m.inspect(&req).await.unwrap();
    let id = m.add_file(req, info, dir.join("out"), None, true);
    wait_for(&m, &id, Status::Downloading, 5).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    m.pause(&id);
    wait_for(&m, &id, Status::Paused, 5).await;
    let part = m.get(&id).unwrap().part_path();
    assert!(part.exists());

    m.remove(&id, true);
    assert!(m.get(&id).is_none());
    assert!(!part.exists());
}

fn video_record(dir: &std::path::Path, planned: Option<&str>) -> DownloadRecord {
    DownloadRecord {
        id: "v1".into(),
        kind: Kind::Video,
        url: "https://example.test/v".into(),
        final_url: None,
        page_url: None,
        referer: None,
        cookies: None,
        user_agent: None,
        file_name: "Clip".into(),
        save_dir: dir.to_path_buf(),
        category: turbo_engine::Category::Video,
        total_size: None,
        downloaded: 0,
        resumable: true,
        status: Status::Paused,
        error: None,
        segments: vec![],
        video_format: None,
        planned_name: planned.map(String::from),
        created_at: chrono::Utc::now(),
        finished_at: None,
    }
}

#[test]
fn video_partials_only_match_the_same_download() {
    let dir = tempdir("video-partials");
    for name in [
        "Clip [abc].mp4.part",
        "Clip [abc].f137.mp4.part",
        "Clip [abc].webm.ytdl",
        "Clip [abc].temp.mp4",
        "Clip [abc].mp4",
        "Clip [xyz].mp4.part",
        "Other [abc].mp4.part",
    ] {
        std::fs::write(dir.join(name), b"x").unwrap();
    }
    let rec = video_record(&dir, Some("Clip [abc].mp4"));
    let mut found: Vec<String> = rec
        .video_partials()
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
        .collect();
    found.sort();
    assert_eq!(found, vec!["Clip [abc].f137.mp4.part", "Clip [abc].mp4.part", "Clip [abc].temp.mp4", "Clip [abc].webm.ytdl"]);
    assert!(video_record(&dir, None).video_partials().is_empty());
}

/// Needs a real yt-dlp: `TD_TEST_YTDLP=/path/to/yt-dlp cargo test -p turbo-engine --test remove -- --ignored`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore]
async fn paused_video_removed_deletes_yt_dlp_partials() {
    let ytdlp = std::env::var("TD_TEST_YTDLP").expect("set TD_TEST_YTDLP to a yt-dlp binary");
    let body = data(8 * 1024 * 1024);
    let url = serve(body, true, Duration::from_millis(40)).await;
    let dir = tempdir("video-remove");
    let tools = dir.join("tools");
    std::fs::create_dir_all(&tools).unwrap();
    std::fs::copy(&ytdlp, tools.join(turbo_engine::video::ytdlp_file_name())).unwrap();
    let out = dir.join("out");
    let m = Manager::new(&dir, config(&dir, 4));
    let id = m.add_video(url, out.clone(), "best".into(), true).await.unwrap();
    wait_for(&m, &id, Status::Downloading, 20).await;
    for _ in 0..200 {
        let r = m.get(&id).unwrap();
        if r.planned_name.is_some() && !r.video_partials().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(!m.get(&id).unwrap().video_partials().is_empty(), "yt-dlp should have a partial file");

    m.pause(&id);
    wait_for(&m, &id, Status::Paused, 20).await;
    m.resume(&id);
    wait_for(&m, &id, Status::Downloading, 20).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    m.pause(&id);
    wait_for(&m, &id, Status::Paused, 20).await;

    m.remove(&id, true);
    assert!(m.get(&id).is_none());
    let leftovers: Vec<String> = std::fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|n| n.contains(".part") || n.ends_with(".ytdl") || n.contains(".temp"))
        .collect();
    assert!(leftovers.is_empty(), "partial files left behind: {leftovers:?}");
}
