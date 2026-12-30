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
pub fn ffmpeg_cmd_with_pre_args<I, S>(input: &Path, pre_args: I) -> std::process::Command
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let mut cmd = std::process::Command::new("ffmpeg");
    cmd.args(["-nostdin", "-y"]);
    cmd.args(pre_args);
    cmd.args(["-protocol_whitelist", "file,pipe", "-i"])
        .arg(sanitize_cli_path(input));
    cmd
}

/// Builds a hardened `ffmpeg` command for `input` (`-nostdin`, `-y`, `-protocol_whitelist file,pipe`).
pub fn ffmpeg_cmd(input: &Path) -> std::process::Command {
    ffmpeg_cmd_with_pre_args(input, std::iter::empty::<&std::ffi::OsStr>())
}

/// Builds a hardened `ffprobe` command with `-v error`, `-protocol_whitelist file,pipe`,
/// and sanitized input path as `OsStr`/`OsString`.
pub fn ffprobe_cmd(input: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new("ffprobe");
    cmd.args(["-v", "error", "-protocol_whitelist", "file,pipe", "-i"])
        .arg(sanitize_cli_path(input));
    cmd
}

/// Builds a Ghostscript command with clean non-shell, sandboxed defaults.
pub fn gs_cmd() -> std::process::Command {
    let mut cmd = std::process::Command::new("gs");
    cmd.args([
        "-dSAFER",
        "-dBATCH",
        "-dNOPAUSE",
        "-dQUIET",
        "-sDEVICE=pdfwrite",
    ]);
    cmd
}

pub fn sanitize_cli_path(path: &Path) -> PathBuf {
    if path.as_os_str().is_empty() {
        return PathBuf::from(".");
    }
    if path.as_os_str() == "-" {
        return PathBuf::from("-");
    }
    if path.is_absolute()
        || matches!(
            path.components().next(),
            Some(std::path::Component::CurDir | std::path::Component::ParentDir)
        )
    {
        return path.to_path_buf();
    }
    Path::new(".").join(path)
}

fn sanitize_cli_dir(dir: &Path) -> PathBuf {
    if dir.as_os_str().is_empty() || dir.as_os_str() == "." {
        return PathBuf::from(".");
    }
    if dir.as_os_str() == "-" {
        return PathBuf::from("./-");
    }
    sanitize_cli_path(dir)
}

/// Escapes an input path argument for ImageMagick (`magick` / `convert`), neutralizing
/// leading `-` flags, relative `:` coder prefixes, and `[...]` / `*` / `?` globbing or
/// sub-image selection hazards.
pub fn im_input_arg(path: &Path) -> OsString {
    let sanitized = sanitize_cli_path(path);
    #[cfg(unix)]
    {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let bytes = sanitized.as_os_str().as_bytes();
        let mut out = Vec::with_capacity(bytes.len() + 4);
        for &b in bytes {
            if matches!(b, b'[' | b']' | b'*' | b'?') {
                out.push(b'\\');
            }
            out.push(b);
        }
        OsString::from_vec(out)
    }
    #[cfg(not(unix))]
    {
        let s = sanitized.to_string_lossy();
        let mut out = String::with_capacity(s.len() + 4);
        for ch in s.chars() {
            if matches!(ch, '[' | ']' | '*' | '?') {
                out.push('\\');
            }
            out.push(ch);
        }
        OsString::from(out)
    }
}

fn safe_temp_dir_no_percent() -> PathBuf {
    let tmp = std::env::temp_dir();
    if tmp.to_string_lossy().contains('%') {
        PathBuf::from("/tmp")
    } else {
        tmp
    }
}

/// Returns a directory path safe for pattern-based CLI tools (`ffmpeg`, `gs`, `pdfseparate`,
/// `pdftoppm`). When `dir` contains `%`, allocates a unique staging directory path under the
/// system temp directory; otherwise sanitizes `dir` against leading `-` and `:`.
pub fn safe_dir_for_pattern(dir: &Path) -> PathBuf {
    if dir.to_string_lossy().contains('%') {
        static STAGE_COUNTER: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let cnt = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
        return safe_temp_dir_no_percent().join(format!(
            "konvert-stage-{}-{}",
            std::process::id(),
            cnt
        ));
    }
    sanitize_cli_dir(dir)
}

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

fn normalize_logical_path(path: &Path) -> PathBuf {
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

fn claimed_outputs() -> &'static Mutex<HashSet<PathBuf>> {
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

fn temp_owner_pid(path: &Path) -> Option<u32> {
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

fn record_temp_file(temp: &Path) {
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

fn unrecord_temp_file(temp: &Path) {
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

fn percent_encode_trash_bytes(raw: &[u8]) -> String {
    let mut out = String::with_capacity(raw.len());
    for &byte in raw {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(byte as char);
            }
            b => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn trash_absolute_path_no_deref(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        normalize_logical_path(path)
    } else if let Ok(cwd) = std::env::current_dir() {
        normalize_logical_path(&cwd.join(path))
    } else {
        normalize_logical_path(path)
    };
    if let (Some(parent), Some(file_name)) = (abs.parent(), abs.file_name())
        && let Ok(canon_parent) = fs::canonicalize(parent)
    {
        return canon_parent.join(file_name);
    }
    abs
}

fn move_path_to_trash_dest(path: &Path, dest_path: &Path, info_path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    match fs::rename(path, dest_path) {
        Ok(()) => Ok(()),
        Err(rename_err) => {
            #[cfg(unix)]
            let is_exdev = rename_err.raw_os_error() == Some(libc::EXDEV);
            #[cfg(not(unix))]
            let is_exdev = true;

            if !is_exdev {
                let _ = fs::remove_file(info_path);
                return Err(rename_err.into());
            }

            if meta.file_type().is_symlink() {
                let target = fs::read_link(path).inspect_err(|_| {
                    let _ = fs::remove_file(info_path);
                })?;
                #[cfg(unix)]
                if let Err(e) = std::os::unix::fs::symlink(&target, dest_path) {
                    let _ = fs::remove_file(info_path);
                    let _ = fs::remove_file(dest_path);
                    return Err(e.into());
                }
                #[cfg(not(unix))]
                {
                    let _ = target;
                    let _ = fs::remove_file(info_path);
                    bail!("{}", crate::i18n::t("err_trash_symlink_cross_fs"));
                }
                if let Err(e) = fs::remove_file(path) {
                    let _ = fs::remove_file(info_path);
                    let _ = fs::remove_file(dest_path);
                    return Err(e.into());
                }
                return Ok(());
            }

            if meta.is_dir() {
                let _ = fs::remove_file(info_path);
                return Err(rename_err.into());
            }

            if let Err(e) = fs::copy(path, dest_path) {
                let _ = fs::remove_file(info_path);
                let _ = fs::remove_file(dest_path);
                return Err(e.into());
            }
            if let Err(e) = fs::remove_file(path) {
                let _ = fs::remove_file(info_path);
                let _ = fs::remove_file(dest_path);
                return Err(e.into());
            }
            Ok(())
        }
    }
}

/// Moves `path` into the specified FreeDesktop Trash directory (`files/` + `info/*.trashinfo`)
/// following the FreeDesktop Trash Spec v1.0. Never permanently deletes without a Trash copy.
pub fn move_to_trash_in_dir(path: &Path, trash_dir: &Path) -> Result<PathBuf> {
    if fs::symlink_metadata(path).is_err() {
        bail!(
            "{}: {}",
            crate::i18n::t("err_trash_missing_file"),
            path.display()
        );
    }
    let files_dir = trash_dir.join("files");
    let info_dir = trash_dir.join("info");
    fs::create_dir_all(&files_dir)?;
    fs::create_dir_all(&info_dir)?;

    let abs_path = trash_absolute_path_no_deref(path);

    let base_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "file".to_string());
    let base_stem = Path::new(&base_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&base_name);
    let base_ext = Path::new(&base_name).extension().and_then(|e| e.to_str());

    let deletion_date = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    #[cfg(unix)]
    let encoded_path = {
        use std::os::unix::ffi::OsStrExt;
        percent_encode_trash_bytes(abs_path.as_os_str().as_bytes())
    };
    #[cfg(not(unix))]
    let encoded_path = percent_encode_trash_bytes(abs_path.to_string_lossy().as_bytes());
    let trashinfo_body = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        encoded_path, deletion_date
    );

    // Atomically reserve a unique `.trashinfo` entry first (per FreeDesktop Trash Spec).
    let mut chosen_name: Option<(String, PathBuf, PathBuf)> = None;
    for idx in 0..=9999u32 {
        let candidate_name = if idx == 0 {
            base_name.clone()
        } else if let Some(ext) = base_ext {
            format!("{}_{}.{}", base_stem, idx + 1, ext)
        } else {
            format!("{}_{}", base_stem, idx + 1)
        };
        let info_path = info_dir.join(format!("{}.trashinfo", candidate_name));
        let dest_path = files_dir.join(&candidate_name);
        if fs::symlink_metadata(&dest_path).is_ok() {
            continue;
        }
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&info_path)
        {
            Ok(mut f) => {
                use std::io::Write;
                if let Err(e) = f.write_all(trashinfo_body.as_bytes()) {
                    let _ = fs::remove_file(&info_path);
                    return Err(e.into());
                }
                chosen_name = Some((candidate_name, info_path, dest_path));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }

    let (_, info_path, dest_path) = chosen_name
        .ok_or_else(|| anyhow::anyhow!("{}", crate::i18n::t("err_trash_unique_entry")))?;

    move_path_to_trash_dest(path, &dest_path, &info_path)?;

    Ok(dest_path)
}

/// Safely moves `path` to the desktop Trash (never permanently deletes).
/// Prefers `gio trash` / `kioclient` / `trash-put` and falls back to native XDG Trash Spec.
pub fn move_to_trash(path: &Path) -> Result<()> {
    if fs::symlink_metadata(path).is_err() {
        return Ok(());
    }

    if crate::deps::command_exists("gio")
        && let Ok(status) = std::process::Command::new("gio")
            .arg("trash")
            .arg("--")
            .arg(path)
            .status()
        && status.success()
    {
        return Ok(());
    }

    if crate::deps::command_exists("kioclient")
        && let Ok(status) = std::process::Command::new("kioclient")
            .arg("move")
            .arg("--")
            .arg(path)
            .arg("trash:/")
            .status()
        && status.success()
    {
        return Ok(());
    }

    if crate::deps::command_exists("trash-put")
        && let Ok(status) = std::process::Command::new("trash-put")
            .arg("--")
            .arg(path)
            .status()
        && status.success()
    {
        return Ok(());
    }

    let trash_dir = directories::BaseDirs::new()
        .map(|d| d.data_local_dir().join("Trash"))
        .ok_or_else(|| anyhow::anyhow!("{}", crate::i18n::t("err_trash_dir_resolve")))?;
    move_to_trash_in_dir(path, &trash_dir)?;
    Ok(())
}

/// Moves `input_path` to Trash only when `output_path` is distinct, exists, and is non-empty.
pub fn trash_original_after_success(input_path: &Path, output_path: &Path) -> Result<()> {
    if paths_refer_to_same_target(input_path, output_path) {
        return Ok(());
    }
    if !output_path.exists() {
        bail!("{}", crate::i18n::t("err_trash_output_missing"));
    }
    let output_non_empty = if output_path.is_dir() {
        fs::read_dir(output_path)
            .map(|mut it| it.next().is_some())
            .unwrap_or(false)
    } else {
        fs::metadata(output_path)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
    };
    if !output_non_empty {
        bail!("{}", crate::i18n::t("err_trash_output_empty"));
    }
    move_to_trash(input_path)
}

/// Restores `<orig_stem>.<out_ext>` (or `<file_name>.<out_ext>` in Append mode when extension changed)
/// after `trash_original_after_success` has moved `input_path` to Trash.
/// Only renames when `custom_output_dir` is `None`, `input_path` no longer exists, both share
/// the same parent directory, `output_path` is a file, and the clean target path does not exist.
pub fn restore_clean_name_after_trash(
    input_path: &Path,
    output_path: &Path,
    custom_output_dir: Option<&Path>,
    naming: NamingMode,
) -> PathBuf {
    if custom_output_dir.is_some()
        || fs::symlink_metadata(input_path).is_ok()
        || !output_path.exists()
        || output_path.is_dir()
    {
        return output_path.to_path_buf();
    }

    let in_parent = input_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let out_parent = output_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !paths_refer_to_same_target(in_parent, out_parent) {
        return output_path.to_path_buf();
    }

    let Some(orig_stem) = input_path.file_stem().and_then(|s| s.to_str()) else {
        return output_path.to_path_buf();
    };
    let orig_ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let Some(out_ext) = output_path.extension().and_then(|e| e.to_str()) else {
        return output_path.to_path_buf();
    };

    let clean_name = match naming {
        NamingMode::Append if !orig_ext.is_empty() && !orig_ext.eq_ignore_ascii_case(out_ext) => {
            let file_name = input_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(orig_stem);
            format!("{}.{}", file_name, out_ext)
        }
        _ => format!("{}.{}", orig_stem, out_ext),
    };

    let clean_path = out_parent.join(clean_name);
    if paths_refer_to_same_target(&clean_path, output_path) {
        return output_path.to_path_buf();
    }

    let mut claimed = match claimed_outputs().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if !claimed.contains(&clean_path)
        && fs::symlink_metadata(&clean_path).is_err()
        && fs::rename(output_path, &clean_path).is_ok()
    {
        claimed.remove(output_path);
        claimed.insert(clean_path.clone());
        return clean_path;
    }

    output_path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_paths_dir(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "konvert_paths_test_{}_{}_{}",
            tag,
            std::process::id(),
            CNT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_get_output_dir_sanitizes_dash_and_colon() {
        assert_eq!(
            get_output_dir(Path::new("a.jpg"), Some(Path::new("-out"))),
            PathBuf::from("./-out")
        );
        assert_eq!(
            get_output_dir(Path::new("a.jpg"), Some(Path::new("out:2026"))),
            PathBuf::from("./out:2026")
        );
        assert_eq!(
            get_output_dir(Path::new("-dir/a.jpg"), None),
            PathBuf::from("./-dir")
        );
        assert_eq!(
            get_output_dir(Path::new("dir:1/a.jpg"), None),
            PathBuf::from("./dir:1")
        );
        assert_eq!(
            get_output_dir(Path::new("a.jpg"), Some(Path::new("-"))),
            PathBuf::from("./-")
        );
    }

    #[test]
    fn test_im_input_arg_escapes_globs_dash_and_colon() {
        assert_eq!(
            im_input_arg(Path::new("photo [1].jpg")),
            OsString::from("./photo \\[1\\].jpg")
        );
        assert_eq!(
            im_input_arg(Path::new("scan?.png")),
            OsString::from("./scan\\?.png")
        );
        assert_eq!(
            im_input_arg(Path::new("star*.png")),
            OsString::from("./star\\*.png")
        );
        assert_eq!(im_input_arg(Path::new("-out")), OsString::from("./-out"));
        assert_eq!(
            im_input_arg(Path::new("out:2026")),
            OsString::from("./out:2026")
        );
        assert_eq!(im_input_arg(Path::new("-")), OsString::from("-"));
    }

    #[test]
    fn test_paths_refer_to_same_target_with_parent_dir_and_symlinks() {
        assert!(paths_refer_to_same_target(
            Path::new("sub/../photo.jpg"),
            Path::new("photo.jpg")
        ));
        assert!(paths_refer_to_same_target(
            Path::new("/tmp/sub/../photo.jpg"),
            Path::new("/tmp/photo.jpg")
        ));
        assert!(!paths_refer_to_same_target(
            Path::new("sub/../a.jpg"),
            Path::new("b.jpg")
        ));

        #[cfg(unix)]
        {
            let dir = unique_paths_dir("same_target_symlink");
            let real = dir.join("real.jpg");
            let link = dir.join("link.jpg");
            let other = dir.join("other.jpg");
            fs::write(&real, b"real").unwrap();
            fs::write(&other, b"other").unwrap();
            std::os::unix::fs::symlink(&real, &link).unwrap();

            assert!(paths_refer_to_same_target(&link, &real));
            assert!(!paths_refer_to_same_target(&link, &other));
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn test_pending_output_and_safe_dir_in_percent_dir() {
        let dir = unique_paths_dir("50% off");
        let target = dir.join("50% off.webp");
        let pending = PendingOutput::new(&target);
        assert!(
            !pending.path().to_string_lossy().contains('%'),
            "staging temp path must not contain '%' for CLI pattern tools"
        );
        assert_eq!(
            pending.path().extension().and_then(|e| e.to_str()),
            Some("webp")
        );
        fs::write(pending.path(), b"webp-payload").unwrap();
        let committed = pending.commit().unwrap();
        assert_eq!(committed, target);
        assert_eq!(fs::read(&target).unwrap(), b"webp-payload");

        let safe_pattern = safe_dir_for_pattern(&dir);
        assert!(!safe_pattern.to_string_lossy().contains('%'));
        assert_eq!(
            safe_dir_for_pattern(Path::new("-out")),
            PathBuf::from("./-out")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn test_move_to_trash_in_dir_preserves_symlinks_and_trashinfo() {
        let dir = unique_paths_dir("trash_symlink");
        let trash_dir = dir.join("Trash");
        let real = dir.join("real.png");
        let link = dir.join("my link.png");
        let dangling = dir.join("dangling.png");
        fs::write(&real, b"real-data").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        std::os::unix::fs::symlink(dir.join("missing.png"), &dangling).unwrap();

        let trashed_link = move_to_trash_in_dir(&link, &trash_dir).unwrap();
        assert!(real.exists(), "symlink target must remain intact");
        assert!(fs::symlink_metadata(&link).is_err());
        assert!(
            fs::symlink_metadata(&trashed_link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let info = fs::read_to_string(trash_dir.join("info/my link.png.trashinfo")).unwrap();
        assert!(info.contains("my%20link.png"));
        assert!(!info.contains("real.png"));

        let trashed_dangling = move_to_trash_in_dir(&dangling, &trash_dir).unwrap();
        assert!(
            fs::symlink_metadata(&trashed_dangling)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_restore_clean_name_respects_claimed_outputs_and_clear() {
        let dir = unique_paths_dir("restore_claimed");
        let input = dir.join("photo.png");
        let clean = dir.join("photo.webp");
        let output = dir.join("photo_2.webp");
        fs::write(&output, b"out").unwrap();

        // Pre-claim `clean` in claimed_outputs() -> restore must NOT rename `output` onto `clean`.
        let claimed_clean = claim_output_path_with_force(clean.clone(), false).unwrap();
        assert_eq!(claimed_clean, clean);
        let kept = restore_clean_name_after_trash(&input, &output, None, NamingMode::Replace);
        assert_eq!(kept, output);

        clear_claimed_outputs();
        let renamed = restore_clean_name_after_trash(&input, &output, None, NamingMode::Replace);
        assert_eq!(renamed, clean);
        assert!(clean.exists());

        clear_claimed_outputs();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_temp_file_guard_removes_on_drop_unless_disarmed() {
        let dir = unique_paths_dir("temp_file_guard");
        let doomed = dir.join("ephemeral.tmp");
        fs::write(&doomed, b"temp").unwrap();
        {
            let _guard = TempFileGuard::new(doomed.clone());
            assert!(doomed.exists());
        }
        assert!(!doomed.exists(), "TempFileGuard must delete file on drop");

        let kept = dir.join("disarmed.tmp");
        fs::write(&kept, b"keep").unwrap();
        {
            let guard = TempFileGuard::new(kept.clone());
            guard.disarm();
        }
        assert!(kept.exists(), "disarmed TempFileGuard must keep file");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_next_free_path_caps_at_9999_and_errors() {
        let candidate = Path::new("/tmp/photo.webp");
        let calls = std::cell::Cell::new(0u32);
        let err = next_free_path(candidate, |_| {
            calls.set(calls.get() + 1);
            true
        })
        .unwrap_err();
        assert_eq!(
            calls.get(),
            MAX_COLLISION_ATTEMPTS,
            "must check candidate + _2..=_9999 (9999 total checks)"
        );
        assert!(err.to_string().contains("9999"));

        let ok_9999 =
            next_free_path(candidate, |p| !p.to_string_lossy().ends_with("_9999.webp")).unwrap();
        assert_eq!(ok_9999, PathBuf::from("/tmp/photo_9999.webp"));
    }

    #[test]
    fn test_centralized_command_builders_use_osstr_and_hardened_defaults() {
        let ff = ffmpeg_cmd(Path::new("-dash:colon.mp4"));
        let ff_args: Vec<String> = ff
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(ff.get_program().to_string_lossy(), "ffmpeg");
        assert!(ff_args.contains(&"-nostdin".to_string()));
        assert!(ff_args.windows(4).any(|w| w
            == [
                "-protocol_whitelist",
                "file,pipe",
                "-i",
                "./-dash:colon.mp4"
            ]));

        let fp = ffprobe_cmd(Path::new("file:evil.mkv"));
        let fp_args: Vec<String> = fp
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(fp.get_program().to_string_lossy(), "ffprobe");
        assert!(
            fp_args
                .windows(4)
                .any(|w| w == ["-protocol_whitelist", "file,pipe", "-i", "./file:evil.mkv"])
        );

        let gs = gs_cmd();
        let gs_args: Vec<String> = gs
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(gs.get_program().to_string_lossy(), "gs");
        assert!(gs_args.contains(&"-dSAFER".to_string()));
        assert!(gs_args.contains(&"-dBATCH".to_string()));
        assert!(gs_args.contains(&"-dNOPAUSE".to_string()));
        assert!(gs_args.contains(&"-sDEVICE=pdfwrite".to_string()));
    }
}
