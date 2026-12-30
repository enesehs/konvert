use anyhow::Context;
use std::fs;
use std::path::{Path, PathBuf};

use super::job::{global_job_control, signal_child_group};
#[cfg(unix)]
use super::signals::{CANCEL_SIGNAL_ARMED, PENDING_PAUSE_ACTION, PENDING_SIG_CANCEL};
use super::signals::{detach_process_group, install_signal_handlers, process_is_konvert};

/// Cross-process advisory file lock backed by `flock` on Unix with `EINTR` retry
/// and automatic RAII unlock on drop.
pub struct FileLock {
    #[cfg(unix)]
    file: fs::File,
    #[cfg(not(unix))]
    _file: fs::File,
}

impl FileLock {
    pub fn lock_exclusive(path: &Path) -> anyhow::Result<Self> {
        Self::open_and_lock(path, true)
    }

    pub fn lock_shared(path: &Path) -> anyhow::Result<Self> {
        Self::open_and_lock(path, false)
    }

    fn open_and_lock(path: &Path, exclusive: bool) -> anyhow::Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).with_context(|| {
                format!("Failed to create lock directory: {}", parent.display())
            })?;
        }
        let file = fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(path)
            .with_context(|| format!("Failed to open lock file: {}", path.display()))?;

        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            let op = if exclusive {
                libc::LOCK_EX
            } else {
                libc::LOCK_SH
            };
            loop {
                // SAFETY: `file.as_raw_fd()` is a valid open descriptor owned by `file`.
                let rc = unsafe { libc::flock(file.as_raw_fd(), op) };
                if rc == 0 {
                    break;
                }
                let err = std::io::Error::last_os_error();
                if err.raw_os_error() == Some(libc::EINTR) {
                    continue;
                }
                return Err(anyhow::Error::new(err))
                    .with_context(|| format!("Failed to acquire file lock: {}", path.display()));
            }
            Ok(Self { file })
        }

        #[cfg(not(unix))]
        {
            let _ = exclusive;
            Ok(Self { _file: file })
        }
    }
}

#[cfg(unix)]
impl Drop for FileLock {
    fn drop(&mut self) {
        use std::os::unix::io::AsRawFd;
        // SAFETY: `self.file` is still open until after this `Drop` body completes.
        unsafe {
            let _ = libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

/// Legacy single-process PID lock file path (~/.cache/konvert/running.pid).
pub fn legacy_pid_file_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "konvert").map(|p| p.cache_dir().join("running.pid"))
}

/// Directory containing per-process PID lock files (~/.cache/konvert/pids).
pub fn pids_dir_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "konvert").map(|p| p.cache_dir().join("pids"))
}

/// Returns the PID lock file path for this process (~/.cache/konvert/pids/<pid>.pid).
pub fn pid_file_path() -> Option<PathBuf> {
    pids_dir_path().map(|dir| dir.join(format!("{}.pid", std::process::id())))
}

/// Returns the pause marker file path for the given PID (~/.cache/konvert/pids/<pid>.paused).
pub fn pause_file_path_for(pid: i32) -> Option<PathBuf> {
    if pid <= 0 {
        return None;
    }
    pids_dir_path().map(|dir| dir.join(format!("{}.paused", pid)))
}

/// Returns whether the target PID is currently paused.
pub fn is_pid_paused(pid: i32) -> bool {
    pause_file_path_for(pid).is_some_and(|p| p.exists())
}

pub(super) fn write_current_pause_marker() {
    if let Some(p) = pause_file_path_for(std::process::id() as i32) {
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&p, "paused");
    }
}

pub(super) fn remove_current_pause_marker() {
    if let Some(p) = pause_file_path_for(std::process::id() as i32) {
        let _ = fs::remove_file(p);
    }
}

pub fn write_pid_lock() {
    global_job_control().reset();
    #[cfg(unix)]
    {
        use std::sync::atomic::Ordering;
        PENDING_PAUSE_ACTION.store(0, Ordering::Release);
        PENDING_SIG_CANCEL.store(false, Ordering::Release);
        CANCEL_SIGNAL_ARMED.store(false, Ordering::Release);
    }
    detach_process_group();
    crate::converter::cleanup_recorded_temps();
    if let Some(p) = pid_file_path() {
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&p, std::process::id().to_string());
        install_signal_handlers(&p);
    }
}

/// RAII guard for the process PID lock file; calls `remove_pid_lock()` on drop.
#[must_use]
pub struct PidLockGuard {
    _private: (),
}

impl PidLockGuard {
    pub fn acquire() -> Self {
        write_pid_lock();
        Self { _private: () }
    }
}

impl Drop for PidLockGuard {
    fn drop(&mut self) {
        remove_pid_lock();
    }
}

/// Cleans up the current process's PID lock file when work completes or is cancelled.
pub fn remove_pid_lock() {
    let paused_children: Vec<u32> = {
        let state = global_job_control().lock_state();
        if state.paused {
            state.children.iter().copied().collect()
        } else {
            Vec::new()
        }
    };
    for pid in paused_children {
        signal_child_group(pid, libc::SIGCONT);
        signal_child_group(pid, libc::SIGTERM);
    }
    if let Some(p) = pid_file_path() {
        let _ = fs::remove_file(p);
    }
    remove_current_pause_marker();
    if let Some(legacy) = legacy_pid_file_path()
        && let Ok(content) = fs::read_to_string(&legacy)
        && content.trim().parse::<u32>().ok() == Some(std::process::id())
    {
        let _ = fs::remove_file(legacy);
    }
}

/// Scans all active Konvert background processes and removes stale lock files.
pub fn list_active_konvert_pids() -> Vec<(i32, PathBuf)> {
    let self_pid = std::process::id() as i32;
    let mut active = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let mut candidates = Vec::new();
    if let Some(pids_dir) = pids_dir_path()
        && let Ok(entries) = fs::read_dir(pids_dir)
    {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("pid") {
                candidates.push(path);
            }
        }
    }
    if let Some(legacy) = legacy_pid_file_path()
        && legacy.exists()
    {
        candidates.push(legacy);
    }

    for path in candidates {
        let Ok(content) = fs::read_to_string(&path) else {
            let _ = fs::remove_file(&path);
            continue;
        };
        let Ok(pid) = content.trim().parse::<i32>() else {
            let _ = fs::remove_file(&path);
            continue;
        };
        if pid == self_pid {
            continue;
        }
        if pid <= 0 || !process_is_konvert(pid) {
            let _ = fs::remove_file(&path);
            if let Some(pause_path) = pause_file_path_for(pid) {
                let _ = fs::remove_file(pause_path);
            }
            continue;
        }
        if seen.insert(pid) {
            active.push((pid, path));
        }
    }
    active
}
