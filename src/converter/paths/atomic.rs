use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use super::commands::{safe_temp_dir_no_percent, sanitize_cli_dir};
use super::{OutputPolicy, TempFileGuard, ensure_parent_dir};

fn pending_temps_file() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "konvert")
        .map(|dirs| dirs.cache_dir().join("pending-temps"))
}

fn pending_temps_lock_file() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "konvert")
        .map(|dirs| dirs.cache_dir().join("pending-temps.lock"))
}

fn with_pending_temps_lock<F, R>(f: F) -> R
where
    F: FnOnce() -> R,
{
    let _lock = pending_temps_lock_file()
        .and_then(|lock_path| crate::process::FileLock::lock_exclusive(&lock_path).ok());
    f()
}

pub(super) fn temp_owner_pid(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    let rest = name.strip_prefix(".konvert-tmp-")?;
    rest.split('-').next()?.parse().ok()
}

fn write_pending_temps_atomic(file_path: &Path, content: &str) -> Result<()> {
    static WRITE_COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    if let Some(parent) = file_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let cnt = WRITE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = file_path.with_extension(format!("{}.{}.tmp", std::process::id(), cnt));
    let tmp_guard = TempFileGuard::new(tmp_path.clone());
    fs::write(&tmp_path, content)?;
    fs::rename(&tmp_path, file_path)?;
    tmp_guard.disarm();
    Ok(())
}

pub(super) fn record_temp_file(temp: &Path) {
    let Some(file_path) = pending_temps_file() else {
        return;
    };
    with_pending_temps_lock(|| {
        let mut content = fs::read_to_string(&file_path).unwrap_or_default();
        if !content.is_empty() && !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(&format!("{}\n", temp.display()));
        let _ = write_pending_temps_atomic(&file_path, &content);
    });
}

pub(super) fn unrecord_temp_file(temp: &Path) {
    let Some(file_path) = pending_temps_file() else {
        return;
    };
    with_pending_temps_lock(|| {
        let Ok(content) = fs::read_to_string(&file_path) else {
            return;
        };
        let target_str = temp.to_string_lossy();
        let mut keep = String::new();
        let mut changed = false;
        for line in content.lines() {
            if line == target_str.as_ref() || Path::new(line) == temp {
                changed = true;
            } else if !line.is_empty() {
                keep.push_str(line);
                keep.push('\n');
            }
        }
        if changed {
            let _ = write_pending_temps_atomic(&file_path, &keep);
        }
    });
}

/// Cleans up leftover temporary outputs from previous runs (crashes or cancellations).
///
/// Each line in the registry file follows `.konvert-tmp-<pid>-...`; only files whose
/// owning process is no longer alive or is no longer Konvert are removed.
/// Temporary files belonging to other running Konvert processes are untouched.
pub fn cleanup_recorded_temps() {
    let Some(file_path) = pending_temps_file() else {
        return;
    };
    with_pending_temps_lock(|| {
        let Ok(content) = fs::read_to_string(&file_path) else {
            return;
        };

        let self_pid = std::process::id();
        let mut keep = String::new();
        for line in content.lines() {
            let path = Path::new(line);
            let is_temp = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(".konvert-tmp-"));
            if !is_temp {
                continue;
            }

            match temp_owner_pid(path) {
                Some(pid)
                    if pid == self_pid
                        || (crate::process::process_alive(pid as i32)
                            && crate::process::process_is_konvert(pid as i32)) =>
                {
                    keep.push_str(line);
                    keep.push('\n');
                }
                Some(_) => {
                    let _ = fs::remove_file(path);
                }
                None => {}
            }
        }

        let _ = write_pending_temps_atomic(&file_path, &keep);
    });
}

/// Helper that writes to a temporary file rather than opening the target directly,
/// moving it into place with `rename` upon success.
///
/// The temporary filename preserves the extension (`.konvert-tmp-<pid>-<counter>-<name>.<ext>`)
/// so tools like ffmpeg/ImageMagick can infer the output format from the extension.
/// On error or `drop`, the temporary file is removed without corrupting any existing target.
pub struct PendingOutput {
    temp: PathBuf,
    final_path: PathBuf,
    committed: bool,
}

impl PendingOutput {
    pub fn new(final_path: &Path) -> Self {
        static TEMP_COUNTER: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let raw_parent = match final_path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        let parent_lossy = raw_parent.to_string_lossy();
        let parent = if parent_lossy.contains('%') {
            safe_temp_dir_no_percent()
        } else {
            sanitize_cli_dir(raw_parent)
        };
        let file_name = final_path
            .file_name()
            .map(|name| name.to_string_lossy().replace(['%', ':'], "_"))
            .unwrap_or_else(|| "output".to_string());
        let temp = parent.join(format!(
            ".konvert-tmp-{}-{}-{}",
            std::process::id(),
            counter,
            file_name
        ));
        record_temp_file(&temp);
        Self {
            temp,
            final_path: final_path.to_path_buf(),
            committed: false,
        }
    }

    pub fn path(&self) -> &Path {
        &self.temp
    }

    pub fn commit(self) -> Result<PathBuf> {
        self.commit_with_policy(OutputPolicy::default())
    }

    pub fn commit_with_policy(mut self, policy: OutputPolicy) -> Result<PathBuf> {
        if self.final_path.exists() && policy.backup {
            let backup_path = PathBuf::from(format!("{}.bak", self.final_path.to_string_lossy()));
            fs::copy(&self.final_path, &backup_path).with_context(|| {
                format!(
                    "{}: {}",
                    crate::i18n::t("err_create_backup"),
                    backup_path.display()
                )
            })?;
        }
        if let Err(rename_err) = fs::rename(&self.temp, &self.final_path) {
            #[cfg(unix)]
            let is_exdev = rename_err.raw_os_error() == Some(libc::EXDEV);
            #[cfg(not(unix))]
            let is_exdev = true;
            if is_exdev {
                ensure_parent_dir(&self.final_path)?;
                let dest_parent = match self.final_path.parent() {
                    Some(p) if !p.as_os_str().is_empty() => p,
                    _ => Path::new("."),
                };
                let dest_stage = dest_parent.join(format!(
                    ".konvert-commit-{}-{}",
                    std::process::id(),
                    self.temp
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("tmp")
                ));
                if let Err(e) = fs::copy(&self.temp, &dest_stage) {
                    let _ = fs::remove_file(&dest_stage);
                    return Err(e).with_context(|| {
                        format!(
                            "{}: {} -> {}",
                            crate::i18n::t("err_temp_copy"),
                            self.temp.display(),
                            self.final_path.display()
                        )
                    });
                }
                if let Err(e) = fs::rename(&dest_stage, &self.final_path) {
                    let _ = fs::remove_file(&dest_stage);
                    return Err(e).with_context(|| {
                        format!(
                            "{}: {} -> {}",
                            crate::i18n::t("err_temp_move"),
                            dest_stage.display(),
                            self.final_path.display()
                        )
                    });
                }
                let _ = fs::remove_file(&self.temp);
            } else {
                return Err(rename_err).with_context(|| {
                    format!(
                        "{}: {} -> {}",
                        crate::i18n::t("err_temp_move"),
                        self.temp.display(),
                        self.final_path.display()
                    )
                });
            }
        }
        self.committed = true;
        unrecord_temp_file(&self.temp);
        Ok(self.final_path.clone())
    }
}

impl Drop for PendingOutput {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_file(&self.temp);
            unrecord_temp_file(&self.temp);
        }
    }
}

/// Writes atomically using `PendingOutput`, passing a buffered writer to the closure.
pub fn write_file_atomic<F>(output_path: &Path, write: F) -> Result<PathBuf>
where
    F: FnOnce(&mut std::io::BufWriter<std::fs::File>) -> Result<()>,
{
    write_file_atomic_with_policy(output_path, OutputPolicy::default(), write)
}

/// Writes atomically using `PendingOutput` with an explicit `OutputPolicy`.
pub fn write_file_atomic_with_policy<F>(
    output_path: &Path,
    policy: OutputPolicy,
    write: F,
) -> Result<PathBuf>
where
    F: FnOnce(&mut std::io::BufWriter<std::fs::File>) -> Result<()>,
{
    use std::io::Write;

    let pending = PendingOutput::new(output_path);
    let file = std::fs::File::create(pending.path()).with_context(|| {
        format!(
            "{}: {}",
            crate::i18n::t("err_file_create"),
            pending.path().display()
        )
    })?;
    let mut writer = std::io::BufWriter::with_capacity(64 * 1024, file);
    write(&mut writer)?;
    writer.flush().context(crate::i18n::t("err_flush_buffer"))?;
    pending.commit_with_policy(policy)
}
