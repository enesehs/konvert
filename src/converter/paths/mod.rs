mod atomic;
mod commands;
#[cfg(test)]
mod tests;
mod trash;

pub use atomic::{
    PendingOutput, cleanup_recorded_temps, write_file_atomic, write_file_atomic_with_policy,
};
pub use commands::{
    ffmpeg_cmd, ffmpeg_cmd_with_pre_args, ffprobe_cmd, gs_cmd, im_input_arg, safe_dir_for_pattern,
    sanitize_cli_path,
};
pub use trash::{
    move_to_trash, move_to_trash_in_dir, restore_clean_name_after_trash,
    trash_original_after_success,
};

use commands::sanitize_cli_dir;

use anyhow::{Context, Result, bail};
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NamingMode {
    /// Replace original extension: `image.png` -> `image.jxl`.
    #[default]
    Replace,
    /// Append target extension to original name: `image.png` -> `image.png.jxl`.
    Append,
}

impl NamingMode {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "replace" => Ok(Self::Replace),
            "append" => Ok(Self::Append),
            other => bail!(
                "Invalid naming mode '{}'. Use 'replace' or 'append'.",
                other
            ),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Replace => "replace",
            Self::Append => "append",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OutputPolicy {
    pub force: bool,
    pub backup: bool,
    pub naming: NamingMode,
}

/// RAII guard that removes a temporary file when dropped unless disarmed.
#[must_use]
pub struct TempFileGuard {
    path: PathBuf,
    active: bool,
}

impl TempFileGuard {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            active: true,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn disarm(mut self) {
        self.active = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// RAII guard that removes a temporary directory recursively when dropped unless disarmed.
#[must_use]
pub struct TempDirGuard {
    path: PathBuf,
    active: bool,
}

impl TempDirGuard {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            active: true,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn disarm(mut self) {
        self.active = false;
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

/// Builds a hardened `ffmpeg` command with `-nostdin`, `-y`, optional pre-input args,
/// `-protocol_whitelist file,pipe`, and sanitized input path as `OsStr`/`OsString`.
/// Determines the output directory for an input file and sanitizes relative `-` / `:` prefixes.
pub fn get_output_dir(input_path: &Path, custom_output_dir: Option<&Path>) -> PathBuf {
    if let Some(dir) = custom_output_dir {
        return sanitize_cli_dir(dir);
    }
    match input_path.parent() {
        Some(p) if !p.as_os_str().is_empty() => sanitize_cli_dir(p),
        _ => PathBuf::from("."),
    }
}

pub fn ensure_parent_dir(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).with_context(|| {
            format!(
                "{}: {}",
                crate::i18n::t("err_create_output_dir"),
                parent.display()
            )
        })?;
    }
    Ok(())
}

pub(super) fn normalize_logical_path(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut stack: Vec<Component<'_>> = Vec::new();
    let mut has_root = false;

    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::Prefix(_) | Component::RootDir => {
                if matches!(comp, Component::RootDir) {
                    has_root = true;
                }
                stack.push(comp);
            }
            Component::ParentDir => match stack.last() {
                Some(Component::Normal(_)) => {
                    stack.pop();
                }
                Some(Component::RootDir) | Some(Component::Prefix(_)) if has_root => {}
                _ => stack.push(Component::ParentDir),
            },
            Component::Normal(_) => stack.push(comp),
        }
    }

    let mut normalized = PathBuf::new();
    for comp in stack {
        normalized.push(comp.as_os_str());
    }
    if normalized.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        normalized
    }
}

pub(crate) fn paths_refer_to_same_target(a: &Path, b: &Path) -> bool {
    let na = normalize_logical_path(a);
    let nb = normalize_logical_path(b);
    if na == nb {
        return true;
    }
    if (!na.is_absolute() || !nb.is_absolute())
        && let Ok(cwd) = std::env::current_dir()
    {
        let abs_a = if na.is_absolute() {
            na
        } else {
            normalize_logical_path(&cwd.join(&na))
        };
        let abs_b = if nb.is_absolute() {
            nb
        } else {
            normalize_logical_path(&cwd.join(&nb))
        };
        if abs_a == abs_b {
            return true;
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(ma), Ok(mb)) = (fs::metadata(a), fs::metadata(b))
            && (ma.dev(), ma.ino()) == (mb.dev(), mb.ino())
        {
            return true;
        }
        if let (Ok(la), Ok(lb)) = (fs::symlink_metadata(a), fs::symlink_metadata(b))
            && (la.dev(), la.ino()) == (lb.dev(), lb.ino())
        {
            return true;
        }
    }

    #[cfg(not(unix))]
    {
        if let (Ok(ca), Ok(cb)) = (fs::canonicalize(a), fs::canonicalize(b))
            && ca == cb
        {
            return true;
        }
    }

    false
}

pub fn determine_output_path(
    input_path: &Path,
    target_ext: &str,
    custom_output_dir: Option<&Path>,
) -> PathBuf {
    determine_output_path_with_policy(
        input_path,
        target_ext,
        custom_output_dir,
        OutputPolicy::default(),
    )
}

pub fn determine_output_path_with_policy(
    input_path: &Path,
    target_ext: &str,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> PathBuf {
    determine_output_path_with_naming(input_path, target_ext, custom_output_dir, policy.naming)
}

pub fn determine_output_path_with_naming(
    input_path: &Path,
    target_ext: &str,
    custom_output_dir: Option<&Path>,
    naming: NamingMode,
) -> PathBuf {
    let file_stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("converted");
    let orig_ext = input_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");

    let target_dir = get_output_dir(input_path, custom_output_dir);
    let candidate = match naming {
        NamingMode::Append
            if !orig_ext.is_empty() && !orig_ext.eq_ignore_ascii_case(target_ext) =>
        {
            let file_name = input_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(file_stem);
            target_dir.join(format!("{}.{}", file_name, target_ext))
        }
        _ => target_dir.join(format!("{}.{}", file_stem, target_ext)),
    };
    if paths_refer_to_same_target(&candidate, input_path) {
        target_dir.join(format!("{}_konvert.{}", file_stem, target_ext))
    } else {
        candidate
    }
}

pub fn determine_suffixed_output_path(
    input_path: &Path,
    suffix: &str,
    target_ext: &str,
    custom_output_dir: Option<&Path>,
) -> PathBuf {
    let file_stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");

    let target_dir = get_output_dir(input_path, custom_output_dir);
    let candidate_name = if file_stem.ends_with(&format!("_{}", suffix)) {
        format!("{}_new.{}", file_stem, target_ext)
    } else {
        format!("{}_{}.{}", file_stem, suffix, target_ext)
    };
    let candidate = target_dir.join(candidate_name);
    if paths_refer_to_same_target(&candidate, input_path) {
        target_dir.join(format!("{}_{}_konvert.{}", file_stem, suffix, target_ext))
    } else {
        candidate
    }
}

static JOB_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

/// Sets the concurrent conversion job count (for the ffmpeg thread budget).
pub fn set_job_count(jobs: usize) {
    JOB_COUNT.store(jobs.max(1), Ordering::Relaxed);
}

/// Cached logical CPU core count so hot paths avoid repeated OS queries.
fn available_cores() -> usize {
    static CORES: OnceLock<usize> = OnceLock::new();
    *CORES.get_or_init(|| {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
    })
}

/// Number of worker threads allocated to a single external tool process
/// (`ffmpeg`, `magick`, `cjxl`, `oxipng`, `avifenc`).
/// Higher parallel job counts use fewer cores per process so N concurrent
/// conversions do not oversubscribe the CPU.
pub fn per_job_threads() -> usize {
    let jobs = JOB_COUNT.load(Ordering::Relaxed).max(1);
    ffmpeg_threads_for(available_cores(), jobs)
}

/// Number of threads allocated to a single ffmpeg process.
pub fn ffmpeg_threads() -> usize {
    per_job_threads()
}

/// Pure testable helper for computing the per-process thread budget.
pub fn ffmpeg_threads_for(cores: usize, jobs: usize) -> usize {
    (cores / jobs.max(1)).max(1)
}

pub(super) fn claimed_outputs() -> &'static Mutex<HashSet<PathBuf>> {
    static CLAIMED: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();
    CLAIMED.get_or_init(|| Mutex::new(HashSet::new()))
}

pub fn reset_claimed_outputs() {
    let mut claimed = match claimed_outputs().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    claimed.clear();
}

pub fn clear_claimed_outputs() {
    reset_claimed_outputs();
}

/// Prevents two jobs in the same process from writing to the same output path.
///
/// In batch mode, files with identical stems (e.g. `a/photo.png` and `b/photo.jpg`)
/// resolve to the same destination; this returns a unique `_2`, `_3`, ... suffixed
/// path for subsequent items so parallel encoders do not clobber each other.
pub fn claim_output_path(candidate: PathBuf) -> Result<PathBuf> {
    claim_output_path_with_policy(candidate, OutputPolicy::default())
}

pub fn claim_output_path_with_policy(candidate: PathBuf, policy: OutputPolicy) -> Result<PathBuf> {
    claim_output_path_with_force(candidate, policy.force)
}

pub fn claim_output_path_with_force(candidate: PathBuf, force: bool) -> Result<PathBuf> {
    let mut claimed = match claimed_outputs().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let path = next_free_path(&candidate, |p| {
        claimed.contains(p) || (!force && p.exists())
    })?;
    claimed.insert(path.clone());
    Ok(path)
}

pub const MAX_COLLISION_ATTEMPTS: u32 = 9999;

/// If `candidate` is already taken, appends `_2`, `_3`, ... (up to `9999`) to find the first free path.
pub fn next_free_path(candidate: &Path, taken: impl Fn(&Path) -> bool) -> Result<PathBuf> {
    if !taken(candidate) {
        return Ok(candidate.to_path_buf());
    }

    let stem = candidate
        .file_stem()
        .map(|s| s.to_os_string())
        .unwrap_or_else(|| OsString::from("output"));
    let ext = candidate.extension().map(|e| e.to_os_string());
    let parent = candidate.parent().unwrap_or_else(|| Path::new(""));

    for i in 2..=MAX_COLLISION_ATTEMPTS {
        let mut name = stem.clone();
        name.push(format!("_{}", i));
        if let Some(ext) = &ext {
            name.push(".");
            name.push(ext);
        }
        let path = parent.join(name);
        if !taken(&path) {
            return Ok(path);
        }
    }

    bail!(
        "Could not allocate unique output path after {} collisions for '{}'",
        MAX_COLLISION_ATTEMPTS,
        candidate.display()
    )
}
