//! The download itself: many connections, each owning a byte range. When a
//! connection finishes its range it takes half of the biggest range still
//! being downloaded (dynamic segmentation), so all connections stay busy
//! until the end.

use crate::limiter::RateLimiter;
use crate::model::SegmentState;
use crate::probe::root_cause;
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, CONTENT_RANGE, RANGE};
use std::io::SeekFrom;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncSeekExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

const MIN_SEGMENT: u64 = 1024 * 1024;
const MIN_SPLIT: u64 = 512 * 1024;
const MAX_RETRIES: u32 = 8;

pub struct Slot {
    pub state: Mutex<SegmentState>,
    pub active: AtomicBool,
}

#[derive(Default)]
pub struct Progress {
    pub slots: Mutex<Vec<Arc<Slot>>>,
    pub downloaded: AtomicU64,
    /// Total size when it is only known while downloading (videos). 0 = unknown.
    pub total: AtomicU64,
    pub connections: AtomicUsize,
}

impl Progress {
    pub fn from_segments(segs: &[SegmentState], downloaded: u64) -> Self {
        let p = Progress::default();
        *p.slots.lock().unwrap() = segs
            .iter()
            .map(|s| Arc::new(Slot { state: Mutex::new(*s), active: AtomicBool::new(false) }))
            .collect();
        p.downloaded.store(downloaded, Ordering::Relaxed);
        p
    }

    pub fn segments(&self) -> Vec<SegmentState> {
        self.slots.lock().unwrap().iter().map(|s| *s.state.lock().unwrap()).collect()
    }

    fn all_done(&self) -> bool {
        self.slots.lock().unwrap().iter().all(|s| s.state.lock().unwrap().done())
    }
}

pub struct Job {
    pub client: reqwest::Client,
    pub url: String,
    pub headers: HeaderMap,
    pub part_path: PathBuf,
    pub total: u64,
    pub max_connections: usize,
    pub limiter: Arc<RateLimiter>,
    pub cancel: CancellationToken,
    pub progress: Arc<Progress>,
}

#[derive(Debug)]
pub enum Outcome {
    Completed,
    Cancelled,
    Failed(String),
}

pub fn initial_segments(total: u64, connections: usize) -> Vec<SegmentState> {
    if total == 0 {
        return vec![];
    }
    let n = ((total / MIN_SEGMENT).max(1) as usize).min(connections.max(1)) as u64;
    let size = total / n;
    (0..n)
        .map(|i| {
            let start = i * size;
            let end = if i == n - 1 { total - 1 } else { start + size - 1 };
            SegmentState { start, pos: start, end }
        })
        .collect()
}

pub async fn run_ranged(job: Job) -> Outcome {
    let job = Arc::new(job);
    {
        let mut slots = job.progress.slots.lock().unwrap();
        if slots.is_empty() {
            *slots = initial_segments(job.total, job.max_connections)
                .into_iter()
                .map(|s| Arc::new(Slot { state: Mutex::new(s), active: AtomicBool::new(false) }))
                .collect();
            job.progress.downloaded.store(0, Ordering::Relaxed);
        }
        for s in slots.iter() {
            s.active.store(false, Ordering::Relaxed);
        }
    }
    if job.total == 0 || job.progress.all_done() {
        return match prepare_file(&job.part_path, job.total).await {
            Ok(()) => Outcome::Completed,
            Err(e) => Outcome::Failed(e),
        };
    }
    if let Err(e) = prepare_file(&job.part_path, job.total).await {
        return Outcome::Failed(e);
    }

    let mut set = tokio::task::JoinSet::new();
    for _ in 0..job.max_connections.max(1) {
        let job = job.clone();
        set.spawn(async move { worker(job).await });
    }
    let mut last_err = None;
    while let Some(r) = set.join_next().await {
        match r {
            Ok(Err(e)) => last_err = Some(e),
            Err(e) => last_err = Some(e.to_string()),
            Ok(Ok(())) => {}
        }
    }
    if job.cancel.is_cancelled() {
        Outcome::Cancelled
    } else if job.progress.all_done() {
        Outcome::Completed
    } else {
        Outcome::Failed(last_err.unwrap_or_else(|| "download stopped before the end".into()))
    }
}

async fn prepare_file(path: &PathBuf, total: u64) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(|e| format!("cannot create folder: {e}"))?;
    }
    let f = tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
        .await
        .map_err(|e| format!("cannot create file: {e}"))?;
    let len = f.metadata().await.map(|m| m.len()).unwrap_or(0);
    if len != total {
        f.set_len(total).await.map_err(|e| format!("not enough disk space: {e}"))?;
    }
    Ok(())
}

fn claim(progress: &Progress) -> Option<Arc<Slot>> {
    let slots = progress.slots.lock().unwrap();
    for s in slots.iter() {
        if !s.state.lock().unwrap().done()
            && s.active.compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed).is_ok()
        {
            return Some(s.clone());
        }
    }
    None
}

/// Splits the biggest range that another connection is working on.
fn steal(progress: &Progress) -> Option<Arc<Slot>> {
    let mut slots = progress.slots.lock().unwrap();
    let victim = slots
        .iter()
        .filter(|s| s.active.load(Ordering::Acquire))
        .max_by_key(|s| s.state.lock().unwrap().remaining())?
        .clone();
    let mut st = victim.state.lock().unwrap();
    let remaining = st.remaining();
    if remaining < 2 * MIN_SPLIT {
        return None;
    }
    let mid = st.pos + remaining / 2;
    let new = SegmentState { start: mid, pos: mid, end: st.end };
    st.end = mid - 1;
    drop(st);
    let slot = Arc::new(Slot { state: Mutex::new(new), active: AtomicBool::new(true) });
    slots.push(slot.clone());
    Some(slot)
}

async fn worker(job: Arc<Job>) -> Result<(), String> {
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .open(&job.part_path)
        .await
        .map_err(|e| format!("cannot open file: {e}"))?;
    let result = loop {
        if job.cancel.is_cancelled() {
            break Ok(());
        }
        let slot = match claim(&job.progress).or_else(|| steal(&job.progress)) {
            Some(s) => s,
            None => break Ok(()),
        };
        let res = download_slot(&job, &slot, &mut file).await;
        slot.active.store(false, Ordering::Release);
        if res.is_err() {
            break res;
        }
    };
    // tokio writes in the background: wait for every byte to reach the disk.
    let flushed = file.flush().await.and(file.sync_data().await);
    result?;
    flushed.map_err(|e| format!("cannot write to disk: {e}"))
}

async fn download_slot(job: &Job, slot: &Slot, file: &mut tokio::fs::File) -> Result<(), String> {
    let mut failures = 0u32;
    loop {
        let (pos, end) = {
            let s = slot.state.lock().unwrap();
            if s.done() {
                return Ok(());
            }
            (s.pos, s.end)
        };
        if job.cancel.is_cancelled() {
            return Ok(());
        }
        job.progress.connections.fetch_add(1, Ordering::Relaxed);
        let res = fetch_range(job, slot, file, pos, end).await;
        job.progress.connections.fetch_sub(1, Ordering::Relaxed);
        let moved = slot.state.lock().unwrap().pos > pos;
        match res {
            Ok(()) if moved => failures = 0,
            Ok(()) => failures += 1,
            Err(e) => {
                failures += 1;
                if failures > MAX_RETRIES {
                    return Err(e);
                }
            }
        }
        if failures > MAX_RETRIES {
            return Err("the server keeps closing the connection".into());
        }
        if failures > 0 {
            let wait = Duration::from_secs((1u64 << failures.min(5)).min(30));
            tokio::select! {
                _ = job.cancel.cancelled() => return Ok(()),
                _ = tokio::time::sleep(wait) => {}
            }
        }
    }
}

async fn fetch_range(job: &Job, slot: &Slot, file: &mut tokio::fs::File, pos: u64, end: u64) -> Result<(), String> {
    let send = job
        .client
        .get(&job.url)
        .headers(job.headers.clone())
        .header(RANGE, format!("bytes={pos}-{end}"))
        .send();
    let resp = tokio::select! {
        _ = job.cancel.cancelled() => return Ok(()),
        r = send => r.map_err(|e| format!("connection failed: {}", root_cause(&e)))?,
    };
    let status = resp.status();
    if status.as_u16() == 206 {
        let start = resp
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().strip_prefix("bytes "))
            .and_then(|s| s.split('-').next())
            .and_then(|s| s.parse::<u64>().ok());
        if start.is_some_and(|s| s != pos) {
            return Err("server sent the wrong part of the file".into());
        }
    } else if !(status.as_u16() == 200 && pos == 0) {
        return Err(if status.is_success() {
            "the server no longer supports resuming; the link may have expired".into()
        } else {
            format!("server answered {status} (the link may have expired)")
        });
    }

    let mut stream = resp.bytes_stream();
    loop {
        let next = tokio::select! {
            _ = job.cancel.cancelled() => return Ok(()),
            n = stream.next() => n,
        };
        let chunk = match next {
            None => return Ok(()),
            Some(Err(e)) => return Err(format!("connection lost: {}", root_cause(&e))),
            Some(Ok(c)) => c,
        };
        job.limiter.acquire(chunk.len()).await;
        let (offset, n) = {
            let mut s = slot.state.lock().unwrap();
            let n = s.remaining().min(chunk.len() as u64);
            let off = s.pos;
            s.pos += n;
            (off, n)
        };
        if n > 0 {
            let written = async {
                file.seek(SeekFrom::Start(offset)).await?;
                file.write_all(&chunk[..n as usize]).await
            }
            .await;
            if let Err(e) = written {
                let mut s = slot.state.lock().unwrap();
                if s.pos == offset + n {
                    s.pos = offset;
                }
                return Err(format!("cannot write to disk: {e}"));
            }
            job.progress.downloaded.fetch_add(n, Ordering::Relaxed);
        }
        if n < chunk.len() as u64 {
            // Reached the end of this range (it may have been shortened by a split).
            return Ok(());
        }
    }
}

/// For servers without byte ranges: one connection from the start.
pub async fn run_single(job: Job) -> Outcome {
    job.progress.downloaded.store(0, Ordering::Relaxed);
    if let Some(dir) = job.part_path.parent() {
        if let Err(e) = tokio::fs::create_dir_all(dir).await {
            return Outcome::Failed(format!("cannot create folder: {e}"));
        }
    }
    let mut file = match tokio::fs::File::create(&job.part_path).await {
        Ok(f) => f,
        Err(e) => return Outcome::Failed(format!("cannot create file: {e}")),
    };
    let send = job.client.get(&job.url).headers(job.headers.clone()).send();
    let resp = tokio::select! {
        _ = job.cancel.cancelled() => return Outcome::Cancelled,
        r = send => match r {
            Ok(r) => r,
            Err(e) => return Outcome::Failed(format!("connection failed: {}", root_cause(&e))),
        },
    };
    if !resp.status().is_success() {
        return Outcome::Failed(format!("server answered {}", resp.status()));
    }
    job.progress.connections.store(1, Ordering::Relaxed);
    let mut stream = resp.bytes_stream();
    let out = loop {
        let next = tokio::select! {
            _ = job.cancel.cancelled() => break Outcome::Cancelled,
            n = stream.next() => n,
        };
        match next {
            None => break Outcome::Completed,
            Some(Err(e)) => break Outcome::Failed(format!("connection lost: {}", root_cause(&e))),
            Some(Ok(chunk)) => {
                job.limiter.acquire(chunk.len()).await;
                if let Err(e) = file.write_all(&chunk).await {
                    break Outcome::Failed(format!("cannot write to disk: {e}"));
                }
                job.progress.downloaded.fetch_add(chunk.len() as u64, Ordering::Relaxed);
            }
        }
    };
    job.progress.connections.store(0, Ordering::Relaxed);
    if let Err(e) = file.flush().await.and(file.sync_data().await) {
        return Outcome::Failed(format!("cannot write to disk: {e}"));
    }
    drop(file);
    if matches!(out, Outcome::Completed) && job.total > 0 && job.progress.downloaded.load(Ordering::Relaxed) != job.total {
        return Outcome::Failed("the file arrived incomplete".into());
    }
    out
}
