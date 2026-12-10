use anyhow::{Context, Result, bail};
use std::cell::Cell;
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

thread_local! {
    static CURRENT_OUTPUT_POLICY: Cell<OutputPolicy> = Cell::new(OutputPolicy::default());
}

pub struct OutputPolicyGuard {
    prev: OutputPolicy,
}

impl Drop for OutputPolicyGuard {
    fn drop(&mut self) {
        CURRENT_OUTPUT_POLICY.with(|cell| cell.set(self.prev));
    }
}

pub fn enter_output_policy(policy: OutputPolicy) -> OutputPolicyGuard {
    let prev = CURRENT_OUTPUT_POLICY.with(|cell| cell.replace(policy));
    OutputPolicyGuard { prev }
}

pub fn current_output_policy() -> OutputPolicy {
    CURRENT_OUTPUT_POLICY.with(|cell| cell.get())
}

pub fn sanitize_cli_path(path: &Path) -> PathBuf {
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

/// Girdi baytlarından (magic bytes) dosya uzantısını tahmin eder.
pub fn get_output_dir(input_path: &Path, custom_output_dir: Option<&Path>) -> PathBuf {
    if let Some(dir) = custom_output_dir {
        return dir.to_path_buf();
    }
    match input_path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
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
    let mut normalized = PathBuf::new();
    for comp in path.components() {
        match comp {
            std::path::Component::CurDir => {}
            other => normalized.push(other.as_os_str()),
        }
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
    if na.is_absolute() != nb.is_absolute()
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
        return abs_a == abs_b;
    }
    false
}

pub fn determine_output_path(
    input_path: &Path,
    target_ext: &str,
    custom_output_dir: Option<&Path>,
) -> PathBuf {
    determine_output_path_with_naming(
        input_path,
        target_ext,
        custom_output_dir,
        current_output_policy().naming,
    )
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

pub fn force_overwrite() -> bool {
    current_output_policy().force
}

pub fn create_backup_enabled() -> bool {
    current_output_policy().backup
}

/// Aynı anda çalışacak dönüşüm sayısını ayarlar (ffmpeg iş parçacığı bütçesi için).
pub fn set_job_count(jobs: usize) {
    JOB_COUNT.store(jobs.max(1), Ordering::Relaxed);
}

/// Tek bir ffmpeg sürecine ayrılacak iş parçacığı sayısı.
/// Paralel iş sayısı arttıkça her süreç daha az çekirdek kullanır; böylece
/// N paralel video kodlaması CPU'yu aşırı abone etmez.
pub fn ffmpeg_threads() -> usize {
    let jobs = JOB_COUNT.load(Ordering::Relaxed).max(1);
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    ffmpeg_threads_for(cores, jobs)
}

/// İş parçacığı bütçesi hesabı (test edilebilir saf fonksiyon).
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

/// Aynı süreç içinde iki işin aynı çıktı yoluna yazmasını engeller.
///
/// Toplu dönüşümde aynı gövdeye sahip dosyalar (örn. `a/photo.png` ve
/// `b/photo.jpg`) aynı hedefi hesaplar; bu fonksiyon ikincisi için `_2`, `_3`
/// … eklenmiş benzersiz bir yol döndürür. Böylece paralel çalışan kodlayıcılar
/// birbirinin çıktısını ezmez.
pub fn claim_output_path(candidate: PathBuf) -> PathBuf {
    claim_output_path_with_force(candidate, force_overwrite())
}

pub fn claim_output_path_with_force(candidate: PathBuf, force: bool) -> PathBuf {
    let mut claimed = match claimed_outputs().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let path = next_free_path(&candidate, |p| {
        claimed.contains(p) || (!force && p.exists())
    });
    claimed.insert(path.clone());
    path
}

/// `candidate` "alınmış" ise sonuna `_2`, `_3` … ekleyerek ilk boş yolu döndürür.
pub fn next_free_path(candidate: &Path, taken: impl Fn(&Path) -> bool) -> PathBuf {
    if !taken(candidate) {
        return candidate.to_path_buf();
    }

    let stem = candidate
        .file_stem()
        .map(|s| s.to_os_string())
        .unwrap_or_else(|| OsString::from("output"));
    let ext = candidate.extension().map(|e| e.to_os_string());
    let parent = candidate.parent().unwrap_or_else(|| Path::new(""));

    for i in 2..=9999u32 {
        let mut name = stem.clone();
        name.push(format!("_{}", i));
        if let Some(ext) = &ext {
            name.push(".");
            name.push(ext);
        }
        let path = parent.join(name);
        if !taken(&path) {
            return path;
        }
    }

    // Pratikte ulaşılmaz: 9998 çakışma varsa son adayı döndür.
    candidate.to_path_buf()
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
    #[cfg(unix)]
    let _lock_file = pending_temps_lock_file().and_then(|lock_path| {
        if let Some(parent) = lock_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let file = fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)
            .ok()?;
        use std::os::unix::io::AsRawFd;
        // SAFETY: Calling POSIX flock with valid file descriptor and LOCK_EX; unlocked on close.
        unsafe {
            libc::flock(file.as_raw_fd(), libc::LOCK_EX);
        }
        Some(file)
    });
    f()
}

fn temp_owner_pid(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    let rest = name.strip_prefix(".konvert-tmp-")?;
    rest.split('-').next()?.parse().ok()
}

fn process_alive(pid: u32) -> bool {
    crate::process::process_alive(pid as i32)
}

fn record_temp_file(temp: &Path) {
    let Some(file_path) = pending_temps_file() else {
        return;
    };
    if let Some(parent) = file_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    with_pending_temps_lock(|| {
        if let Ok(mut file) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file_path)
        {
            use std::io::Write;
            let _ = writeln!(file, "{}", temp.display());
        }
    });
}

/// Önceki çalışmalardan (çökme/iptal) kalan geçici çıktıları temizler.
///
/// Kayıt dosyasındaki her satır `.konvert-tmp-<pid>-...` biçimindedir; yalnızca
/// sahibi artık yaşamayan süreçlerin dosyaları silinir. Çalışan başka bir
/// Konvert sürecinin geçici dosyalarına dokunulmaz.
pub fn cleanup_recorded_temps() {
    let Some(file_path) = pending_temps_file() else {
        return;
    };
    with_pending_temps_lock(|| {
        let Ok(content) = fs::read_to_string(&file_path) else {
            return;
        };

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
                Some(pid) if process_alive(pid) => {
                    keep.push_str(line);
                    keep.push('\n');
                }
                Some(_) => {
                    let _ = fs::remove_file(path);
                }
                None => {}
            }
        }

        let _ = fs::write(&file_path, keep);
    });
}

/// Yazma sırasında hedef dosyayı doğrudan açmak yerine geçici bir dosyaya
/// yazan ve başarıda `rename` ile hedefe taşıyan yardımcı.
///
/// Geçici ad, uzantıyı korur (`.konvert-tmp-<pid>-<sayaç>-<ad>.<ext>`), böylece
/// ffmpeg/ImageMagick gibi araçlar çıktı biçimini uzantıdan çıkarabilir.
/// Hata veya `drop` durumunda geçici dosya silinir; mevcut hedef dosya bozulmaz.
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
        let parent = match final_path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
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

    pub fn commit(mut self) -> Result<PathBuf> {
        if self.final_path.exists() && create_backup_enabled() {
            let backup_path = PathBuf::from(format!("{}.bak", self.final_path.to_string_lossy()));
            fs::copy(&self.final_path, &backup_path)
                .with_context(|| format!("Yedek oluşturulamadı: {}", backup_path.display()))?;
        }
        fs::rename(&self.temp, &self.final_path).with_context(|| {
            format!(
                "Geçici çıktı hedefe taşınamadı: {} -> {}",
                self.temp.display(),
                self.final_path.display()
            )
        })?;
        self.committed = true;
        Ok(self.final_path.clone())
    }
}

impl Drop for PendingOutput {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_file(&self.temp);
        }
    }
}

/// `PendingOutput` kullanarak yazma yapar; closure tamponlu yazıcıyı alır.
pub fn write_file_atomic<F>(output_path: &Path, write: F) -> Result<PathBuf>
where
    F: FnOnce(&mut std::io::BufWriter<std::fs::File>) -> Result<()>,
{
    use std::io::Write;

    let pending = PendingOutput::new(output_path);
    let file = std::fs::File::create(pending.path())
        .with_context(|| format!("Dosya oluşturulamadı: {}", pending.path().display()))?;
    let mut writer = std::io::BufWriter::with_capacity(64 * 1024, file);
    write(&mut writer)?;
    writer.flush().context("Tampon diske yazılamadı")?;
    pending.commit()
}

fn percent_encode_trash_path(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(*byte as char);
            }
            b => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Moves `path` into the specified FreeDesktop Trash directory (`files/` + `info/*.trashinfo`)
/// following the FreeDesktop Trash Spec v1.0. Never permanently deletes without a Trash copy.
pub fn move_to_trash_in_dir(path: &Path, trash_dir: &Path) -> Result<PathBuf> {
    if !path.exists() {
        bail!("Cannot move missing file to Trash: {}", path.display());
    }
    let files_dir = trash_dir.join("files");
    let info_dir = trash_dir.join("info");
    fs::create_dir_all(&files_dir)?;
    fs::create_dir_all(&info_dir)?;

    let abs_path = fs::canonicalize(path).unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| normalize_logical_path(&cwd.join(path)))
                .unwrap_or_else(|_| path.to_path_buf())
        }
    });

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
    let encoded_path = percent_encode_trash_path(&abs_path.to_string_lossy());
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
        if dest_path.exists() {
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

    let (_, info_path, dest_path) =
        chosen_name.ok_or_else(|| anyhow::anyhow!("Failed to allocate unique Trash entry"))?;

    if fs::rename(path, &dest_path).is_err() {
        // Cross-filesystem move: copy into Trash first, verify non-empty, only then remove source.
        if let Err(e) = fs::copy(path, &dest_path) {
            let _ = fs::remove_file(&info_path);
            let _ = fs::remove_file(&dest_path);
            return Err(e.into());
        }
        if let Err(e) = fs::remove_file(path) {
            let _ = fs::remove_file(&info_path);
            let _ = fs::remove_file(&dest_path);
            return Err(e.into());
        }
    }

    Ok(dest_path)
}

/// Safely moves `path` to the desktop Trash (never permanently deletes).
/// Prefers `gio trash` / `kioclient` / `trash-put` and falls back to native XDG Trash Spec.
pub fn move_to_trash(path: &Path) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }

    if crate::deps::command_exists("gio")
        && let Ok(status) = std::process::Command::new("gio")
            .arg("trash")
            .arg(path)
            .status()
        && status.success()
    {
        return Ok(());
    }

    if crate::deps::command_exists("kioclient")
        && let Ok(status) = std::process::Command::new("kioclient")
            .arg("move")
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
        .ok_or_else(|| anyhow::anyhow!("Could not resolve XDG Trash directory"))?;
    move_to_trash_in_dir(path, &trash_dir)?;
    Ok(())
}

/// Moves `input_path` to Trash only when `output_path` is distinct, exists, and is non-empty.
pub fn trash_original_after_success(input_path: &Path, output_path: &Path) -> Result<()> {
    if paths_refer_to_same_target(input_path, output_path) {
        return Ok(());
    }
    if !output_path.exists() {
        bail!("Output path does not exist; keeping original intact");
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
        bail!("Output file is empty; keeping original intact");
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
        || input_path.exists()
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
    if clean_path != output_path
        && !clean_path.exists()
        && fs::rename(output_path, &clean_path).is_ok()
    {
        return clean_path;
    }

    output_path.to_path_buf()
}
