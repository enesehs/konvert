use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use super::job::global_job_control;
use super::lock::pause_file_path_for;

#[cfg(unix)]
const MAX_SIGNAL_CHILDREN: usize = 256;
#[cfg(unix)]
pub(super) static ACTIVE_SIGNAL_CHILDREN: [std::sync::atomic::AtomicI32; MAX_SIGNAL_CHILDREN] =
    [const { std::sync::atomic::AtomicI32::new(0) }; MAX_SIGNAL_CHILDREN];

#[cfg(unix)]
pub(super) fn register_signal_child(pid: i32) -> Option<usize> {
    use std::sync::atomic::Ordering;
    for (idx, slot) in ACTIVE_SIGNAL_CHILDREN.iter().enumerate() {
        if slot
            .compare_exchange(0, pid, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            return Some(idx);
        }
    }
    None
}

#[cfg(unix)]
unsafe fn signal_all_active_children_cont_term() {
    use std::sync::atomic::Ordering;
    for slot in &ACTIVE_SIGNAL_CHILDREN {
        let pid = slot.load(Ordering::Acquire);
        if pid > 0 {
            // SAFETY: `libc::kill` is async-signal-safe per POSIX.1-2008.
            unsafe {
                if libc::kill(-pid, libc::SIGCONT) != 0 {
                    let _ = libc::kill(pid, libc::SIGCONT);
                }
                if libc::kill(-pid, libc::SIGTERM) != 0 {
                    let _ = libc::kill(pid, libc::SIGTERM);
                }
            }
        }
    }
}

#[cfg(unix)]
static SIGNAL_PID_PATH: OnceLock<std::ffi::CString> = OnceLock::new();
#[cfg(unix)]
static SIGNAL_PAUSE_PATH: OnceLock<std::ffi::CString> = OnceLock::new();
#[cfg(unix)]
static SIGNAL_WRITE_FD: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
#[cfg(unix)]
static SIGNAL_WATCHER_ONCE: OnceLock<()> = OnceLock::new();
#[cfg(unix)]
pub(super) static PENDING_PAUSE_ACTION: std::sync::atomic::AtomicU8 =
    std::sync::atomic::AtomicU8::new(0);
#[cfg(unix)]
pub(super) static PENDING_SIG_CANCEL: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(unix)]
pub(super) static CANCEL_SIGNAL_ARMED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(unix)]
pub(crate) fn ensure_signal_watcher() {
    start_signal_watcher_once();
}

#[cfg(unix)]
pub(crate) fn notify_cancel_from_signal() {
    use std::sync::atomic::Ordering;
    PENDING_SIG_CANCEL.store(true, Ordering::Release);
    let write_fd = SIGNAL_WRITE_FD.load(Ordering::Acquire);
    if write_fd >= 0 {
        let byte: [u8; 1] = [1];
        // SAFETY: Non-blocking write of 1 byte to self-pipe is async-signal-safe per POSIX.
        unsafe {
            let _ = libc::write(write_fd, byte.as_ptr().cast::<libc::c_void>(), 1);
        }
    }
}

#[cfg(unix)]
extern "C" fn handle_job_signal(sig: libc::c_int) {
    use std::sync::atomic::Ordering;

    #[cfg(target_os = "linux")]
    // SAFETY: `__errno_location()` returns the thread-local errno pointer, safe to preserve across signal handlers.
    let saved_errno = unsafe { *libc::__errno_location() };

    let mut force_default = false;
    match sig {
        libc::SIGUSR1 => {
            PENDING_PAUSE_ACTION.store(1, Ordering::Release);
        }
        libc::SIGUSR2 => {
            PENDING_PAUSE_ACTION.store(2, Ordering::Release);
        }
        libc::SIGINT | libc::SIGTERM => {
            if !CANCEL_SIGNAL_ARMED.swap(true, Ordering::AcqRel) {
                PENDING_SIG_CANCEL.store(true, Ordering::Release);
            } else {
                force_default = true;
            }
        }
        _ => {}
    }

    if force_default {
        // Wake any SIGSTOPped children and ask them to exit before tearing down the parent.
        // SAFETY: Uses only atomic loads and `libc::kill`, which is async-signal-safe.
        unsafe {
            signal_all_active_children_cont_term();
        }
        if let Some(path) = SIGNAL_PID_PATH.get() {
            // SAFETY: `path` is an immutable valid CString initialized before handler registration.
            unsafe {
                libc::unlink(path.as_ptr());
            }
        }
        if let Some(pause_path) = SIGNAL_PAUSE_PATH.get() {
            // SAFETY: `pause_path` is an immutable valid CString initialized before handler registration.
            unsafe {
                libc::unlink(pause_path.as_ptr());
            }
        }
        // SAFETY: Restores default handler and re-raises on second Ctrl+C / SIGTERM.
        unsafe {
            libc::signal(sig, libc::SIG_DFL);
            libc::raise(sig);
        }
        #[cfg(target_os = "linux")]
        // SAFETY: Restores thread-local errno if re-raise returns.
        unsafe {
            *libc::__errno_location() = saved_errno;
        }
        return;
    }

    let write_fd = SIGNAL_WRITE_FD.load(Ordering::Acquire);
    if write_fd >= 0 {
        let byte: [u8; 1] = [1];
        // SAFETY: Non-blocking write of 1 byte to self-pipe is async-signal-safe per POSIX.
        unsafe {
            let _ = libc::write(write_fd, byte.as_ptr().cast::<libc::c_void>(), 1);
        }
    }

    #[cfg(target_os = "linux")]
    // SAFETY: Restores thread-local errno before leaving signal handler.
    unsafe {
        *libc::__errno_location() = saved_errno;
    }
}

#[cfg(unix)]
fn start_signal_watcher_once() {
    use std::sync::atomic::Ordering;

    SIGNAL_WATCHER_ONCE.get_or_init(|| {
        let mut fds = [0 as libc::c_int; 2];
        #[cfg(any(
            target_os = "linux",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd",
            target_os = "dragonfly"
        ))]
        let pipe_rc = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) };
        #[cfg(not(any(
            target_os = "linux",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd",
            target_os = "dragonfly"
        )))]
        let pipe_rc = unsafe {
            let rc = libc::pipe(fds.as_mut_ptr());
            if rc == 0 {
                libc::fcntl(fds[0], libc::F_SETFD, libc::FD_CLOEXEC);
                libc::fcntl(fds[1], libc::F_SETFD, libc::FD_CLOEXEC);
            }
            rc
        };
        if pipe_rc != 0 {
            return;
        }
        let read_fd = fds[0];
        let write_fd = fds[1];

        // SAFETY: `write_fd` is a newly opened valid pipe descriptor.
        unsafe {
            let flags = libc::fcntl(write_fd, libc::F_GETFL);
            if flags >= 0 {
                libc::fcntl(write_fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
            }
        }

        let spawn_res = std::thread::Builder::new()
            .name("konvert-signal-watcher".to_string())
            .spawn(move || {
                let mut buf = [0u8; 16];
                loop {
                    // SAFETY: `read_fd` stays open for process lifetime and reads into local buffer.
                    let n = unsafe {
                        libc::read(read_fd, buf.as_mut_ptr().cast::<libc::c_void>(), buf.len())
                    };
                    if n < 0 {
                        let err = std::io::Error::last_os_error();
                        if err.raw_os_error() == Some(libc::EINTR) {
                            continue;
                        }
                        break;
                    }
                    if n == 0 {
                        break;
                    }

                    if PENDING_SIG_CANCEL.swap(false, Ordering::AcqRel) {
                        global_job_control().request_cancel();
                    }
                    match PENDING_PAUSE_ACTION.swap(0, Ordering::AcqRel) {
                        1 => {
                            global_job_control().request_pause();
                        }
                        2 => {
                            global_job_control().request_resume();
                        }
                        _ => {}
                    }
                }
            });

        match spawn_res {
            Ok(_) => {
                SIGNAL_WRITE_FD.store(write_fd, Ordering::Release);
            }
            Err(_) => {
                // SAFETY: `read_fd` and `write_fd` were not shared because thread spawn failed.
                unsafe {
                    libc::close(read_fd);
                    libc::close(write_fd);
                }
            }
        }
    });
}

#[cfg(unix)]
pub(super) fn install_signal_handlers(pid_path: &Path) {
    use std::os::unix::ffi::OsStrExt;

    if let Ok(c_path) = std::ffi::CString::new(pid_path.as_os_str().as_bytes()) {
        let _ = SIGNAL_PID_PATH.set(c_path);
    }
    if let Some(pause_path) = pause_file_path_for(std::process::id() as i32)
        && let Ok(c_pause) = std::ffi::CString::new(pause_path.as_os_str().as_bytes())
    {
        let _ = SIGNAL_PAUSE_PATH.set(c_pause);
    }

    start_signal_watcher_once();

    // SAFETY: Standard sigaction registration with valid handler pointer and zeroed mask.
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = handle_job_signal as *const () as usize;
        sa.sa_flags = libc::SA_RESTART;
        libc::sigemptyset(&mut sa.sa_mask);
        libc::sigaction(libc::SIGINT, &sa, std::ptr::null_mut());
        libc::sigaction(libc::SIGTERM, &sa, std::ptr::null_mut());
        libc::sigaction(libc::SIGUSR1, &sa, std::ptr::null_mut());
        libc::sigaction(libc::SIGUSR2, &sa, std::ptr::null_mut());
    }
}

#[cfg(not(unix))]
pub(super) fn install_signal_handlers(_pid_path: &Path) {}

/// Becomes its own process group leader when not attached to a terminal (context menu,
/// `.desktop`, background service) so `--cancel` can cleanly terminate spawned child tools
/// such as `ffmpeg`, `gs`, or `magick` with a single signal.
#[cfg(unix)]
pub fn detach_process_group() {
    // SAFETY: libc::isatty checks whether standard descriptors are attached to a terminal.
    // libc::setsid creates a new session and process group only when detached from all TTYs.
    unsafe {
        let attached_to_tty = libc::isatty(libc::STDIN_FILENO) == 1
            || libc::isatty(libc::STDOUT_FILENO) == 1
            || libc::isatty(libc::STDERR_FILENO) == 1;
        if !attached_to_tty {
            let _ = libc::setsid();
        }
    }
}

#[cfg(not(unix))]
pub fn detach_process_group() {}

/// Sends SIGUSR1 to pause a running Konvert process (main process only).
pub fn pause_process(pid: i32) -> bool {
    if pid <= 0 || !process_alive(pid) || !process_is_konvert(pid) {
        return false;
    }
    #[cfg(unix)]
    // SAFETY: `pid` is validated positive, alive, and verified to be a konvert process.
    // Sending SIGUSR1 only to `pid` (not `-pid`) avoids killing child processes on USR1.
    unsafe {
        libc::kill(pid, libc::SIGUSR1) == 0
    }
    #[cfg(not(unix))]
    {
        false
    }
}

/// Sends SIGUSR2 to resume a paused Konvert process.
pub fn resume_process(pid: i32) -> bool {
    if pid <= 0 || !process_alive(pid) || !process_is_konvert(pid) {
        return false;
    }
    #[cfg(unix)]
    // SAFETY: `pid` is validated positive, alive, and verified to be a konvert process.
    unsafe {
        libc::kill(pid, libc::SIGUSR2) == 0
    }
    #[cfg(not(unix))]
    {
        false
    }
}

pub(super) fn parse_proc_stat_state(stat: &str) -> Option<char> {
    let rparen = stat.rfind(')')?;
    stat[rparen + 1..].trim_start().chars().next()
}

pub(super) fn process_is_zombie_or_dead(pid: i32) -> bool {
    if pid <= 0 {
        return true;
    }
    let Ok(stat) = fs::read_to_string(format!("/proc/{}/stat", pid)) else {
        return false;
    };
    matches!(parse_proc_stat_state(&stat), Some('Z' | 'X' | 'x'))
}

/// Verifies that the process in a PID file is actually Konvert to avoid killing unrelated
/// system processes in case of stale entries (PID reuse).
pub fn process_is_konvert(pid: i32) -> bool {
    if pid <= 0 || process_is_zombie_or_dead(pid) {
        return false;
    }
    let comm = fs::read_to_string(format!("/proc/{}/comm", pid)).unwrap_or_default();
    if comm.trim() == "konvert" {
        return true;
    }
    if let Ok(cmdline) = fs::read(format!("/proc/{}/cmdline", pid))
        && let Some(argv0) = cmdline.split(|&b| b == 0).next()
        && !argv0.is_empty()
    {
        let argv0_str = String::from_utf8_lossy(argv0);
        if Path::new(argv0_str.as_ref())
            .file_name()
            .and_then(|n| n.to_str())
            == Some("konvert")
        {
            return true;
        }
    }
    match fs::read_link(format!("/proc/{}/exe", pid)) {
        Ok(exe) => exe
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name == "konvert" || name == "konvert (deleted)"),
        Err(_) => false,
    }
}

/// Checks whether a process is alive via `kill(pid, 0)`.
pub fn process_alive(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    #[cfg(unix)]
    // SAFETY: libc::kill with signal 0 performs error checking only without sending
    // an actual signal. It safely verifies if the target pid (> 0) exists and is accessible.
    unsafe {
        libc::kill(pid, 0) == 0
    }

    #[cfg(not(unix))]
    {
        false
    }
}

/// Sends SIGCONT + SIGTERM (to the process group if applicable), followed by SIGKILL if still
/// alive after 2 seconds. Returns `true` if the process was terminated.
pub fn terminate_process(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    #[cfg(unix)]
    // SAFETY: getpgid and kill are standard POSIX syscalls with validated positive pid.
    // Negative target (-pid) targets the entire process group if the process is a group leader,
    // ensuring spawned child processes (e.g. ffmpeg, gs) are terminated as well.
    unsafe {
        if !process_alive(pid) || !process_is_konvert(pid) {
            return false;
        }

        if let Some(pause_path) = pause_file_path_for(pid) {
            let _ = fs::remove_file(pause_path);
        }

        // Target the process group if it is its own group leader; otherwise only the process itself.
        let is_group_leader = libc::getpgid(pid) == pid;
        let target = if is_group_leader { -pid } else { pid };

        // Paused child processes cannot handle SIGTERM without SIGCONT.
        let _ = libc::kill(target, libc::SIGCONT);
        let mut sent = libc::kill(target, libc::SIGTERM);
        if sent != 0 && is_group_leader {
            let _ = libc::kill(pid, libc::SIGCONT);
            sent = libc::kill(pid, libc::SIGTERM);
        }
        if sent != 0 {
            return false;
        }

        for _ in 0..20 {
            if !process_alive(pid) || process_is_zombie_or_dead(pid) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }

        if !process_alive(pid) || process_is_zombie_or_dead(pid) {
            return true;
        }
        if !process_is_konvert(pid) {
            return false;
        }

        let _ = libc::kill(target, libc::SIGKILL);
        std::thread::sleep(std::time::Duration::from_millis(100));
        true
    }

    #[cfg(not(unix))]
    {
        false
    }
}
