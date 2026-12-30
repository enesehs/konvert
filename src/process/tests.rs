use super::*;
use std::fs;
use std::process::Command;
use std::time::Duration;

#[test]
fn test_invalid_pids_are_rejected_safely() {
    for bad_pid in [0, -1, -100, i32::MIN] {
        assert!(!process_is_konvert(bad_pid));
        assert!(!process_alive(bad_pid));
        assert!(!pause_process(bad_pid));
        assert!(!resume_process(bad_pid));
        assert!(!terminate_process(bad_pid));
    }
}

#[test]
fn test_job_control_pause_resume_tracks_paused_duration() {
    let ctrl = JobControl::new();
    assert!(!ctrl.is_paused());
    assert!(!ctrl.is_cancelled());
    assert_eq!(ctrl.paused_duration(), Duration::ZERO);

    assert!(ctrl.request_pause());
    assert!(!ctrl.request_pause());
    assert!(ctrl.is_paused());

    std::thread::sleep(Duration::from_millis(35));
    assert!(ctrl.paused_duration() >= Duration::from_millis(20));

    assert!(ctrl.request_resume());
    assert!(!ctrl.request_resume());
    assert!(!ctrl.is_paused());
    let recorded = ctrl.paused_duration();
    assert!(recorded >= Duration::from_millis(20));

    std::thread::sleep(Duration::from_millis(15));
    assert_eq!(ctrl.paused_duration(), recorded);
}

#[test]
fn test_job_control_cancel_wakes_paused_waiter() {
    let ctrl = JobControl::new();
    assert!(ctrl.request_pause());

    let waiter_ctrl = ctrl.clone();
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        let _ = started_tx.send(());
        waiter_ctrl.wait_if_paused_or_cancelled()
    });

    started_rx.recv().unwrap();
    std::thread::sleep(Duration::from_millis(20));
    assert!(ctrl.request_cancel());
    assert!(!ctrl.request_pause());
    assert!(!ctrl.request_resume());

    let res = handle.join().unwrap();
    let err = res.expect_err("cancelled waiter must error");
    assert!(err.chain().any(|c| c.is::<JobCancelledError>()));
}

#[cfg(unix)]
#[test]
fn test_tracked_child_stops_resumes_and_cancels() {
    let ctrl = JobControl::new();
    let run_ctrl = ctrl.clone();
    let (done_tx, done_rx) = std::sync::mpsc::channel();

    let worker = std::thread::spawn(move || {
        let mut cmd = Command::new("sleep");
        cmd.arg("10");
        let res = run_tracked_status_with(&run_ctrl, &mut cmd);
        let _ = done_tx.send(res);
    });

    // Wait briefly for the child process to register.
    let mut child_pid = None;
    for _ in 0..40 {
        if let Some(&pid) = ctrl.lock_state().children.iter().next() {
            child_pid = Some(pid);
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let pid = child_pid.expect("tracked sleep child should register");

    assert!(ctrl.request_pause());
    let mut stopped = false;
    for _ in 0..30 {
        if let Ok(stat) = fs::read_to_string(format!("/proc/{}/stat", pid))
            && stat.contains(" T ")
        {
            stopped = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        stopped,
        "tracked child process should enter stopped state T"
    );

    assert!(ctrl.request_resume());
    std::thread::sleep(Duration::from_millis(20));
    assert!(ctrl.request_cancel());

    let result = done_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("cancelled tracked child should finish promptly");
    let err = result.expect_err("cancelled tracked child must return JobCancelledError");
    assert!(err.chain().any(|c| c.is::<JobCancelledError>()));
    worker.join().unwrap();
}

#[test]
fn test_file_lock_exclusive_contention_and_shared() {
    let dir = std::env::temp_dir().join(format!(
        "konvert_filelock_test_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    fs::create_dir_all(&dir).unwrap();
    let lock_path = dir.join("test.lock");

    let lock1 = FileLock::lock_exclusive(&lock_path).unwrap();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (acquired_tx, acquired_rx) = std::sync::mpsc::channel();
    let path_clone = lock_path.clone();

    let waiter = std::thread::spawn(move || {
        let _ = entered_tx.send(());
        let _lock2 = FileLock::lock_exclusive(&path_clone).unwrap();
        let _ = acquired_tx.send(());
    });

    entered_rx.recv().unwrap();
    assert!(
        acquired_rx.recv_timeout(Duration::from_millis(80)).is_err(),
        "second exclusive lock must block while first is held"
    );

    drop(lock1);
    acquired_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("second exclusive lock should acquire after drop");
    waiter.join().unwrap();

    let shared1 = FileLock::lock_shared(&lock_path).unwrap();
    let shared2 = FileLock::lock_shared(&lock_path).unwrap();
    drop((shared1, shared2));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_parse_proc_stat_state_and_non_konvert_rejection() {
    assert_eq!(
        parse_proc_stat_state("1234 (konvert) Z 1 1234 1234 0 -1"),
        Some('Z')
    );
    assert_eq!(
        parse_proc_stat_state("1234 (konvert (copy)) S 1 1234 1234 0 -1"),
        Some('S')
    );
    assert_eq!(parse_proc_stat_state("malformed"), None);

    #[cfg(unix)]
    {
        let mut child = Command::new("sleep").arg("5").spawn().unwrap();
        let pid = child.id() as i32;
        assert!(!process_is_konvert(pid));
        assert!(!terminate_process(pid));
        let _ = child.kill();
        let _ = child.wait();

        let mut short_child = Command::new("true").spawn().unwrap();
        let z_pid = short_child.id() as i32;
        for _ in 0..40 {
            if process_is_zombie_or_dead(z_pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!process_is_konvert(z_pid));
        let _ = short_child.wait();
    }
}

#[test]
fn test_pid_lock_guard_creates_and_cleans_up_on_drop_and_unwind() {
    let pid_path = pid_file_path().expect("pid_file_path should resolve");
    {
        let _guard = PidLockGuard::acquire();
        assert!(pid_path.exists(), "PidLockGuard must write pid file");
        let content = fs::read_to_string(&pid_path).unwrap();
        assert_eq!(content.trim(), std::process::id().to_string());
    }
    assert!(!pid_path.exists(), "PidLockGuard drop must remove pid file");

    let panicked = std::panic::catch_unwind(|| {
        let _guard = PidLockGuard::acquire();
        assert!(pid_path.exists());
        panic!("simulated panic while holding pid lock");
    });
    assert!(panicked.is_err());
    assert!(
        !pid_path.exists(),
        "PidLockGuard must remove pid file on unwind"
    );
}
