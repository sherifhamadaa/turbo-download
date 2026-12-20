//! Starts and stops the queue at set times, and can shut the computer down
//! when everything has finished.

use crate::state::AppState;
use chrono::Timelike;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub fn start(app: AppHandle, st: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        let mut last_minute = String::new();
        let mut started_by_schedule = false;
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let sched = st.settings.read().unwrap().scheduler.clone();
            let now = chrono::Local::now();
            let hm = format!("{:02}:{:02}", now.hour(), now.minute());
            if sched.enabled && hm != last_minute {
                if hm == sched.start_time {
                    st.mgr.resume_all();
                    started_by_schedule = true;
                    let _ = app.emit("scheduler", "started");
                }
                if !sched.stop_time.is_empty() && hm == sched.stop_time {
                    st.mgr.pause_all();
                    started_by_schedule = false;
                    let _ = app.emit("scheduler", "stopped");
                }
            }
            last_minute = hm;

            if started_by_schedule {
                // give the queue a few seconds to start before calling it idle
                tokio::time::sleep(Duration::from_secs(5)).await;
                if st.mgr.is_idle() {
                    started_by_schedule = false;
                    if sched.after_done == "shutdown" {
                        st.mgr.save_now();
                        if schedule_shutdown() {
                            st.shutdown_scheduled.store(true, Ordering::Relaxed);
                            let _ = app.emit("scheduler", "shutdown");
                        }
                    }
                }
            }
        }
    });
}

fn schedule_shutdown() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        return std::process::Command::new("shutdown")
            .args(["/s", "/t", "120", "/c", "Turbo Download: downloads finished"])
            .creation_flags(0x0800_0000)
            .spawn()
            .is_ok();
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("shutdown").args(["-h", "+2"]).spawn().is_ok()
    }
}

pub fn cancel_shutdown(st: &AppState) {
    if !st.shutdown_scheduled.swap(false, Ordering::Relaxed) {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("shutdown").arg("/a").creation_flags(0x0800_0000).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("shutdown").arg("-c").spawn();
    }
}
