use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::Instant;

/// One shared limit for all downloads, in bytes per second. 0 = no limit.
pub struct RateLimiter {
    rate: AtomicU64,
    next: Mutex<Instant>,
}

impl RateLimiter {
    pub fn new(bytes_per_sec: u64) -> Self {
        Self { rate: AtomicU64::new(bytes_per_sec), next: Mutex::new(Instant::now()) }
    }

    pub fn set_rate(&self, bytes_per_sec: u64) {
        self.rate.store(bytes_per_sec, Ordering::Relaxed);
    }

    pub fn rate(&self) -> u64 {
        self.rate.load(Ordering::Relaxed)
    }

    pub async fn acquire(&self, bytes: usize) {
        let rate = self.rate();
        if rate == 0 || bytes == 0 {
            return;
        }
        let cost = Duration::from_secs_f64(bytes as f64 / rate as f64);
        let wait_until = {
            let mut next = self.next.lock().await;
            let now = Instant::now();
            // Don't let unused time pile up into a burst longer than 1 second.
            if *next + Duration::from_secs(1) < now {
                *next = now;
            }
            let start = (*next).max(now);
            *next = start + cost;
            start
        };
        tokio::time::sleep_until(wait_until).await;
    }
}
