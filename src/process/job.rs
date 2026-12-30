use anyhow::Context;
use std::collections::HashSet;
use std::fmt;
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::lock::{remove_current_pause_marker, write_current_pause_marker};
use super::signals::process_alive;
#[cfg(unix)]
use super::signals::{ACTIVE_SIGNAL_CHILDREN, register_signal_child};

#[derive(Debug, Clone, Copy)]
pub struct JobCancelledError;

impl fmt::Display for JobCancelledError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", crate::i18n::t("err_job_cancelled"))
    }
}

impl std::error::Error for JobCancelledError {}

pub fn cancelled_error() -> anyhow::Error {
    anyhow::Error::new(JobCancelledError)
}

pub fn is_cancelled_error(err: &anyhow::Error) -> bool {
    err.chain().any(|c| c.is::<JobCancelledError>()) || is_job_cancelled()
}

type PauseUiCallback = Arc<dyn Fn(bool) + Send + Sync>;

#[derive(Default)]
pub(super) struct JobState {
    pub(super) paused: bool,
    pub(super) cancelled: bool,
    pub(super) paused_at: Option<Instant>,
    pub(super) paused_duration: Duration,
    pub(super) children: HashSet<u32>,
    pub(super) ui_pause_callback: Option<PauseUiCallback>,
}

struct JobControlInner {
    state: Mutex<JobState>,
    condvar: Condvar,
    write_pause_marker: bool,
}

#[derive(Clone)]
pub struct JobControl(Arc<JobControlInner>);

impl Default for JobControl {
    fn default() -> Self {
        Self::new()
    }
}

pub struct TrackedChildGuard<'a> {
    ctrl: &'a JobControl,
    pid: u32,
    #[cfg(unix)]
    signal_slot: Option<usize>,
}

impl Drop for TrackedChildGuard<'_> {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(slot) = self.signal_slot
            && let Ok(pid_i32) = i32::try_from(self.pid)
        {
            let _ = ACTIVE_SIGNAL_CHILDREN[slot].compare_exchange(
                pid_i32,
                0,
                std::sync::atomic::Ordering::Release,
                std::sync::atomic::Ordering::Relaxed,
            );
        }
        if self.pid > 0 {
            let mut state = self.ctrl.lock_state();
            state.children.remove(&self.pid);
        }
    }
}

impl JobControl {
    /// Creates an isolated job control instance without disk marker side effects for unit tests.
    pub fn new() -> Self {
        Self::with_marker(false)
    }

    fn with_marker(write_pause_marker: bool) -> Self {
        Self(Arc::new(JobControlInner {
            state: Mutex::new(JobState::default()),
            condvar: Condvar::new(),
            write_pause_marker,
        }))
    }

    pub(super) fn lock_state(&self) -> std::sync::MutexGuard<'_, JobState> {
        self.0.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn reset(&self) {
        let mut state = self.lock_state();
        state.paused = false;
        state.cancelled = false;
        state.paused_at = None;
        state.paused_duration = Duration::ZERO;
        state.children.clear();
        drop(state);
        if self.0.write_pause_marker {
            remove_current_pause_marker();
        }
    }

    pub fn is_paused(&self) -> bool {
        let state = self.lock_state();
        state.paused && !state.cancelled
    }

    pub fn is_cancelled(&self) -> bool {
        self.lock_state().cancelled
    }

    pub fn paused_duration(&self) -> Duration {
        let state = self.lock_state();
        state.paused_duration
            + state
                .paused_at
                .map(|started| started.elapsed())
                .unwrap_or_default()
    }

    pub fn set_ui_pause_callback(&self, cb: Option<PauseUiCallback>) {
        self.lock_state().ui_pause_callback = cb;
    }

    pub fn wait_if_paused_or_cancelled(&self) -> anyhow::Result<()> {
        let mut state = self.lock_state();
        while state.paused && !state.cancelled {
            state = self
                .0
                .condvar
                .wait(state)
                .unwrap_or_else(|e| e.into_inner());
        }
        if state.cancelled {
            return Err(cancelled_error());
        }
        Ok(())
    }

    pub fn register_child(&self, pid: u32) -> TrackedChildGuard<'_> {
        #[cfg(unix)]
        let signal_slot = if self.0.write_pause_marker
            && let Ok(pid_i32) = i32::try_from(pid)
            && pid_i32 > 0
        {
            register_signal_child(pid_i32)
        } else {
            None
        };
        let (paused, cancelled) = {
            let mut state = self.lock_state();
            if pid > 0 {
                state.children.insert(pid);
            }
            (state.paused, state.cancelled)
        };
        if pid > 0 {
            if cancelled {
                signal_child_group(pid, libc::SIGCONT);
                signal_child_group(pid, libc::SIGTERM);
            } else if paused {
                signal_child_group(pid, libc::SIGSTOP);
            }
        }
        TrackedChildGuard {
            ctrl: self,
            pid,
            #[cfg(unix)]
            signal_slot,
        }
    }

    pub fn request_pause(&self) -> bool {
        let (children, cb) = {
            let mut state = self.lock_state();
            if state.cancelled || state.paused {
                return false;
            }
            state.paused = true;
            state.paused_at = Some(Instant::now());
            (
                state.children.iter().copied().collect::<Vec<_>>(),
                state.ui_pause_callback.clone(),
            )
        };

        if self.0.write_pause_marker {
            write_current_pause_marker();
        }
        for pid in children {
            signal_child_group(pid, libc::SIGSTOP);
        }
        if let Some(callback) = cb {
            callback(true);
        }
        true
    }

    pub fn request_resume(&self) -> bool {
        let (children, cb) = {
            let mut state = self.lock_state();
            if !state.paused {
                return false;
            }
            state.paused = false;
            if let Some(started) = state.paused_at.take() {
                state.paused_duration += started.elapsed();
            }
            self.0.condvar.notify_all();
            (
                state.children.iter().copied().collect::<Vec<_>>(),
                state.ui_pause_callback.clone(),
            )
        };

        if self.0.write_pause_marker {
            remove_current_pause_marker();
        }
        for pid in children {
            signal_child_group(pid, libc::SIGCONT);
        }
        if let Some(callback) = cb {
            callback(false);
        }
        true
    }

    pub fn request_cancel(&self) -> bool {
        let (children, cb) = {
            let mut state = self.lock_state();
            if state.cancelled {
                return false;
            }
            state.cancelled = true;
            state.paused = false;
            if let Some(started) = state.paused_at.take() {
                state.paused_duration += started.elapsed();
            }
            self.0.condvar.notify_all();
            (
                state.children.iter().copied().collect::<Vec<_>>(),
                state.ui_pause_callback.clone(),
            )
        };

        if self.0.write_pause_marker {
            remove_current_pause_marker();
        }
        if let Some(callback) = cb {
            callback(false);
        }

        for &pid in &children {
            // A child stopped with SIGSTOP cannot handle SIGTERM immediately; wake it first.
            signal_child_group(pid, libc::SIGCONT);
            signal_child_group(pid, libc::SIGTERM);
        }

        if !children.is_empty() {
            let inner = Arc::clone(&self.0);
            std::thread::spawn(move || {
                for _ in 0..15 {
                    std::thread::sleep(Duration::from_millis(100));
                    let still_running = {
                        let state = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                        children
                            .iter()
                            .copied()
                            .any(|pid| state.children.contains(&pid) && process_alive(pid as i32))
                    };
                    if !still_running {
                        return;
                    }
                }
                let survivors: Vec<u32> = {
                    let state = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    children
                        .iter()
                        .copied()
                        .filter(|pid| state.children.contains(pid) && process_alive(*pid as i32))
                        .collect()
                };
                for pid in survivors {
                    signal_child_group(pid, libc::SIGKILL);
                }
            });
        }

        true
    }
}

pub fn global_job_control() -> &'static JobControl {
    static GLOBAL: OnceLock<JobControl> = OnceLock::new();
    GLOBAL.get_or_init(|| JobControl::with_marker(true))
}

pub fn is_job_paused() -> bool {
    global_job_control().is_paused()
}

pub fn is_job_cancelled() -> bool {
    global_job_control().is_cancelled()
}

pub fn job_paused_duration() -> Duration {
    global_job_control().paused_duration()
}

pub fn wait_if_paused_or_cancelled() -> anyhow::Result<()> {
    global_job_control().wait_if_paused_or_cancelled()
}

pub fn request_pause() -> bool {
    global_job_control().request_pause()
}

pub fn request_resume() -> bool {
    global_job_control().request_resume()
}

pub fn request_cancel() -> bool {
    global_job_control().request_cancel()
}

pub fn register_running_child<'a>(pid: u32) -> TrackedChildGuard<'a> {
    global_job_control().register_child(pid)
}

pub fn set_ui_pause_callback(cb: Option<PauseUiCallback>) {
    global_job_control().set_ui_pause_callback(cb);
}

/// Detaches the child into its own process group and ensures termination if the parent crashes.
#[cfg(unix)]
pub fn configure_tracked_command(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    #[cfg(target_os = "linux")]
    // SAFETY: `getpid()` is always safe and captures the parent PID before `fork()`.
    let parent_pid = unsafe { libc::getpid() };
    // SAFETY: pre_exec runs inside the forked child before execve. `setpgid(0, 0)` places the
    // child into its own process group so pause/cancel signals target only that child tree.
    // On Linux, `prctl(PR_SET_PDEATHSIG, SIGTERM)` asks the kernel to clean up if parent dies,
    // and checking `getppid() != parent_pid` closes the fork-to-prctl race window.
    unsafe {
        cmd.pre_exec(move || {
            let _ = libc::setpgid(0, 0);
            #[cfg(target_os = "linux")]
            {
                let _ = libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                if libc::getppid() != parent_pid {
                    libc::signal(libc::SIGTERM, libc::SIG_DFL);
                    libc::raise(libc::SIGTERM);
                    libc::_exit(128 + libc::SIGTERM);
                }
            }
            Ok(())
        });
    }
}

#[cfg(not(unix))]
pub fn configure_tracked_command(_cmd: &mut Command) {}

pub fn run_tracked_status_with(ctrl: &JobControl, cmd: &mut Command) -> anyhow::Result<ExitStatus> {
    ctrl.wait_if_paused_or_cancelled()?;
    configure_tracked_command(cmd);
    let mut child = cmd
        .spawn()
        .with_context(|| crate::i18n::t("err_spawn_child"))?;
    let guard = ctrl.register_child(child.id());
    let status = child
        .wait()
        .with_context(|| crate::i18n::t("err_wait_child"))?;
    drop(guard);
    if ctrl.is_cancelled() {
        return Err(cancelled_error());
    }
    Ok(status)
}

pub fn run_tracked_status(cmd: &mut Command) -> anyhow::Result<ExitStatus> {
    run_tracked_status_with(global_job_control(), cmd)
}

pub fn run_tracked_output_with(ctrl: &JobControl, cmd: &mut Command) -> anyhow::Result<Output> {
    ctrl.wait_if_paused_or_cancelled()?;
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    configure_tracked_command(cmd);
    let child = cmd
        .spawn()
        .with_context(|| crate::i18n::t("err_spawn_child"))?;
    let guard = ctrl.register_child(child.id());
    let output = child
        .wait_with_output()
        .with_context(|| crate::i18n::t("err_read_child_output"))?;
    drop(guard);
    if ctrl.is_cancelled() {
        return Err(cancelled_error());
    }
    Ok(output)
}

pub fn run_tracked_output(cmd: &mut Command) -> anyhow::Result<Output> {
    run_tracked_output_with(global_job_control(), cmd)
}

#[cfg(unix)]
pub(super) fn signal_child_group(pid: u32, sig: libc::c_int) {
    let Ok(pid_i32) = i32::try_from(pid) else {
        return;
    };
    if pid_i32 <= 0 {
        return;
    }
    // SAFETY: `pid_i32` is a validated positive PID for a tracked child process group.
    unsafe {
        if libc::kill(-pid_i32, sig) != 0 {
            let _ = libc::kill(pid_i32, sig);
        }
    }
}

#[cfg(not(unix))]
pub(super) fn signal_child_group(_pid: u32, _sig: i32) {}
