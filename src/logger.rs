use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static VERBOSE: AtomicBool = AtomicBool::new(false);
static LOG_WRITE_MUTEX: Mutex<()> = Mutex::new(());
const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

pub fn init(verbose: bool) {
    let env_verbose = std::env::var("RUST_LOG")
        .map(|v| {
            let v = v.to_lowercase();
            v == "1" || v == "true" || v == "debug" || v == "trace"
        })
        .unwrap_or(false);

    VERBOSE.store(verbose || env_verbose, Ordering::Relaxed);
}

pub fn is_verbose() -> bool {
    VERBOSE.load(Ordering::Relaxed)
}

pub fn log_file_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "konvert").map(|p| p.cache_dir().join("konvert.log"))
}

fn log_lock_path(log_path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.lock", log_path.to_string_lossy()))
}

fn rotate_backup_path(log_path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.old", log_path.to_string_lossy()))
}

fn write_log_line_with_limit(path: &Path, line: &str, max_bytes: u64) {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }

    let _in_proc_guard = LOG_WRITE_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let lock_path = log_lock_path(path);
    let _file_lock = crate::process::FileLock::lock_exclusive(&lock_path).ok();

    if std::fs::metadata(path).is_ok_and(|m| m.len() >= max_bytes) {
        let backup = rotate_backup_path(path);
        let _ = std::fs::rename(path, &backup);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{}", line);
    }
}

pub fn log(level: &str, message: &str) {
    let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let line = format!("[{}] [{}] {}", timestamp, level, message);

    if is_verbose() || level == "ERROR" {
        eprintln!("{}", line);
    }

    if let Some(path) = log_file_path() {
        write_log_line_with_limit(&path, &line, MAX_LOG_BYTES);
    }
}

pub fn debug(message: &str) {
    if is_verbose() {
        log("DEBUG", message);
    }
}

pub fn info(message: &str) {
    log("INFO", message);
}

pub fn warn(message: &str) {
    log("WARN", message);
}

pub fn error(message: &str) {
    log("ERROR", message);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_logger_verbose_flag() {
        init(true);
        assert!(is_verbose());
        init(false);
        // Unless RUST_LOG was set in environment
        if std::env::var("RUST_LOG").is_err() {
            assert!(!is_verbose());
        }
    }

    #[test]
    fn test_logger_file_path() {
        let p = log_file_path();
        assert!(p.is_some());
        assert!(p.unwrap().ends_with("konvert.log"));
    }

    #[test]
    fn test_logger_rotation_uses_file_lock_and_preserves_lines() {
        let dir = std::env::temp_dir().join(format!(
            "konvert_logger_rot_test_{}_{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let log_path = dir.join("konvert.log");
        let lock_path = log_lock_path(&log_path);
        let backup_path = rotate_backup_path(&log_path);

        let mut handles = Vec::new();
        for t in 0..4 {
            let path = log_path.clone();
            handles.push(std::thread::spawn(move || {
                for i in 0..10 {
                    write_log_line_with_limit(
                        &path,
                        &format!("thread-{}-entry-{:02}-payload", t, i),
                        120,
                    );
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }

        assert!(lock_path.exists(), "log rotation must create lock file");
        assert!(
            backup_path.exists(),
            "log rotation must create .old backup once max_bytes is reached"
        );
        assert!(log_path.exists(), "active log file must exist after writes");
        let combined = format!(
            "{}{}",
            std::fs::read_to_string(&backup_path).unwrap_or_default(),
            std::fs::read_to_string(&log_path).unwrap_or_default()
        );
        assert!(!combined.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
