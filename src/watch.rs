use anyhow::{Result, bail};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use crate::converter::{self, ConvertOptions, ConvertOutcome};
use crate::notification::Notifier;

static WATCH_STOP_REQUESTED: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn handle_watch_signal(_sig: libc::c_int) {
    WATCH_STOP_REQUESTED.store(true, Ordering::Release);
}

#[cfg(unix)]
fn install_watch_signal_handlers() {
    WATCH_STOP_REQUESTED.store(false, Ordering::Release);
    // SAFETY: Standard sigaction registration for SIGINT/SIGTERM setting an AtomicBool flag.
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = handle_watch_signal as *const () as usize;
        sa.sa_flags = 0;
        libc::sigemptyset(&mut sa.sa_mask);
        libc::sigaction(libc::SIGINT, &sa, std::ptr::null_mut());
        libc::sigaction(libc::SIGTERM, &sa, std::ptr::null_mut());
    }
}

#[cfg(not(unix))]
fn install_watch_signal_handlers() {
    WATCH_STOP_REQUESTED.store(false, Ordering::Release);
}

pub fn request_watch_stop() {
    WATCH_STOP_REQUESTED.store(true, Ordering::Release);
}

pub fn should_ignore_watch_path(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return true;
    };
    if name.starts_with('.') || name.starts_with(".konvert-tmp-") || name.ends_with('~') {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".part") || lower.ends_with(".tmp") || lower.ends_with(".bak")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    size: u64,
    mtime: Option<SystemTime>,
    stable_polls: u8,
}

fn normalize_watch_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Stateful watch-folder tracker implementing 2-poll size+mtime stability checks
/// and input/output deduplication to avoid re-triggering on converted outputs.
#[derive(Debug, Default)]
pub struct WatchTracker {
    pending: HashMap<PathBuf, FileStamp>,
    pub processed_inputs: HashSet<PathBuf>,
    pub produced_outputs: HashSet<PathBuf>,
}

impl WatchTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_output(&mut self, output: &Path) {
        self.produced_outputs.insert(normalize_watch_path(output));
    }

    pub fn record_processed_input(&mut self, input: &Path) {
        self.processed_inputs.insert(normalize_watch_path(input));
    }

    /// Scans `dir` (non-recursive regular files) and returns newly stabilized files
    /// ready for conversion after 2 consecutive identical `(size, mtime)` observations.
    pub fn poll_ready_files(&mut self, dir: &Path) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(dir) else {
            return Vec::new();
        };

        let mut seen_now = HashSet::new();
        let mut ready = Vec::new();

        for entry in entries.flatten() {
            let path = entry.path();
            if should_ignore_watch_path(&path) {
                continue;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() || !ft.is_file() {
                continue;
            }

            let norm = normalize_watch_path(&path);
            if self.processed_inputs.contains(&norm) || self.produced_outputs.contains(&norm) {
                continue;
            }

            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let size = meta.len();
            let mtime = meta.modified().ok();
            seen_now.insert(norm.clone());

            match self.pending.get_mut(&norm) {
                Some(stamp) if stamp.size == size && stamp.mtime == mtime => {
                    stamp.stable_polls = stamp.stable_polls.saturating_add(1);
                    if stamp.stable_polls >= 2 {
                        ready.push(path);
                    }
                }
                _ => {
                    self.pending.insert(
                        norm,
                        FileStamp {
                            size,
                            mtime,
                            stable_polls: 1,
                        },
                    );
                }
            }
        }

        self.pending.retain(|k, _| seen_now.contains(k));
        ready.sort();
        for p in &ready {
            let norm = normalize_watch_path(p);
            self.pending.remove(&norm);
            self.processed_inputs.insert(norm);
        }
        ready
    }
}

/// Runs foreground watch-folder mode until SIGINT or SIGTERM is received.
pub fn run_watch_loop(
    dir: &Path,
    interval_ms: u64,
    opts: &ConvertOptions,
    notifier: &Notifier,
) -> Result<()> {
    if !dir.exists() || !dir.is_dir() {
        bail!("Watch directory does not exist: {}", dir.display());
    }

    install_watch_signal_handlers();
    let poll_interval = Duration::from_millis(interval_ms.max(100));
    let mut tracker = WatchTracker::new();

    // Seed existing files? Or wait: let's watch newly added/existing files?
    // Wait: in watch-folder mode, files dropped into `dir` after start (or already present)
    // stabilize over 2 polls and convert once (never re-triggering on output).
    println!(
        "Watching '{}' every {} ms (target: {}). Press Ctrl+C to stop.",
        dir.display(),
        poll_interval.as_millis(),
        opts.target
    );

    while !WATCH_STOP_REQUESTED.load(Ordering::Acquire) {
        let ready_files = tracker.poll_ready_files(dir);
        for file in ready_files {
            if WATCH_STOP_REQUESTED.load(Ordering::Acquire) {
                break;
            }
            match converter::convert_single_outcome_with_progress(&file, opts, |_, _| {}) {
                Ok(ConvertOutcome::Converted(out)) => {
                    tracker.record_output(&out);
                    println!("[watch] {} -> {}", file.display(), out.display());
                    notifier.success(
                        "Konvert Watch",
                        &format!(
                            "{} -> {}",
                            file.file_name().and_then(|s| s.to_str()).unwrap_or("file"),
                            out.file_name().and_then(|s| s.to_str()).unwrap_or("output")
                        ),
                    );
                }
                Ok(ConvertOutcome::Skipped(p, reason)) => {
                    println!("[watch] skipped {} ({:?})", p.display(), reason);
                }
                Err(err) => {
                    eprintln!("[watch] failed {}: {:#}", file.display(), err);
                }
            }
        }

        let mut slept = Duration::ZERO;
        let step = Duration::from_millis(100);
        while slept < poll_interval && !WATCH_STOP_REQUESTED.load(Ordering::Acquire) {
            let chunk = step.min(poll_interval.saturating_sub(slept));
            std::thread::sleep(chunk);
            slept += chunk;
        }
    }

    println!("Watch mode stopped cleanly.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_watch_dir(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "konvert_watch_test_{}_{}_{}",
            tag,
            std::process::id(),
            CNT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_should_ignore_watch_path_hidden_and_temp_files() {
        assert!(should_ignore_watch_path(Path::new("/tmp/.hidden.png")));
        assert!(should_ignore_watch_path(Path::new(
            "/tmp/.konvert-tmp-1-0-out.webp"
        )));
        assert!(should_ignore_watch_path(Path::new("/tmp/upload.part")));
        assert!(should_ignore_watch_path(Path::new("/tmp/upload.TMP")));
        assert!(should_ignore_watch_path(Path::new("/tmp/photo.jpg.bak")));
        assert!(should_ignore_watch_path(Path::new("/tmp/notes.txt~")));
        assert!(!should_ignore_watch_path(Path::new("/tmp/photo.png")));
    }

    #[test]
    fn test_watch_tracker_stability_and_output_dedup() {
        let dir = unique_watch_dir("stability");
        let file = dir.join("drop.png");
        let hidden = dir.join(".secret.png");
        let part = dir.join("copying.part");
        let output = dir.join("drop.webp");

        fs::write(&file, b"initial").unwrap();
        fs::write(&hidden, b"h").unwrap();
        fs::write(&part, b"p").unwrap();

        let mut tracker = WatchTracker::new();

        // Poll 1: file is seen once -> not ready yet
        let r1 = tracker.poll_ready_files(&dir);
        assert!(r1.is_empty());

        // File grows between poll 1 and poll 2 -> resets stability counter
        fs::write(&file, b"initial-more-bytes").unwrap();
        let r2 = tracker.poll_ready_files(&dir);
        assert!(r2.is_empty());

        // Poll 3: unchanged since poll 2 -> becomes ready
        let r3 = tracker.poll_ready_files(&dir);
        assert_eq!(r3, vec![file.clone()]);

        // Record output in same directory -> must never trigger
        fs::write(&output, b"webp-bytes").unwrap();
        tracker.record_output(&output);

        assert!(tracker.poll_ready_files(&dir).is_empty());
        assert!(tracker.poll_ready_files(&dir).is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
