mod job;
mod lock;
mod signals;
#[cfg(test)]
mod tests;

pub use job::{
    JobCancelledError, JobControl, TrackedChildGuard, cancelled_error, configure_tracked_command,
    global_job_control, is_cancelled_error, is_job_cancelled, is_job_paused, job_paused_duration,
    register_running_child, request_cancel, request_pause, request_resume, run_tracked_output,
    run_tracked_output_with, run_tracked_status, run_tracked_status_with, set_ui_pause_callback,
    wait_if_paused_or_cancelled,
};
pub use lock::{
    FileLock, PidLockGuard, is_pid_paused, legacy_pid_file_path, list_active_konvert_pids,
    pause_file_path_for, pid_file_path, pids_dir_path, remove_pid_lock, write_pid_lock,
};
pub(crate) use signals::ensure_signal_watcher;
#[cfg(unix)]
pub(crate) use signals::notify_cancel_from_signal;
pub use signals::{
    detach_process_group, pause_process, process_alive, process_is_konvert, resume_process,
    terminate_process,
};

#[cfg(test)]
use signals::{parse_proc_stat_state, process_is_zombie_or_dead};
