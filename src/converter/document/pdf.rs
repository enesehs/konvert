use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering;

use super::{TEMP_DOC_COUNTER, TempDirGuard, TempFileGuard};
use crate::converter::OutputPolicy;
use std::ffi::OsString;

pub(super) fn dir_has_files(dir: &Path) -> bool {
    fs::read_dir(dir)
        .ok()
        .is_some_and(|entries| entries.flatten().any(|e| e.path().is_file()))
}

fn allocate_pattern_safe_dir(staging_dir: &Path) -> Result<(PathBuf, Option<TempDirGuard>)> {
    let tool_dir = crate::converter::safe_dir_for_pattern(staging_dir);
    if tool_dir != staging_dir {
        fs::create_dir_all(&tool_dir)?;
        let guard = TempDirGuard::new(tool_dir.clone());
        Ok((tool_dir, Some(guard)))
    } else {
        Ok((staging_dir.to_path_buf(), None))
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn move_dir_contents(src_dir: &Path, dst_dir: &Path) -> Result<()> {
    for entry in fs::read_dir(src_dir)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst_dir.join(entry.file_name());
        if fs::rename(&src_path, &dst_path).is_err() {
            if src_path.is_dir() {
                copy_dir_recursive(&src_path, &dst_path)?;
                let _ = fs::remove_dir_all(&src_path);
            } else {
                fs::copy(&src_path, &dst_path)?;
                let _ = fs::remove_file(&src_path);
            }
        }
    }
    Ok(())
}

fn remove_path_any(path: &Path) {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.is_dir() {
            let _ = fs::remove_dir_all(path);
        } else {
            let _ = fs::remove_file(path);
        }
    }
}

/// Atomically swaps `staging_dir` into `target_dir`, honoring `--backup` and rolling back
/// any existing `target_dir` if the final rename fails.
pub(super) fn commit_staged_dir(
    staging_dir: &Path,
    staging_guard: TempDirGuard,
    target_dir: &Path,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    if fs::symlink_metadata(target_dir).is_err() {
        fs::rename(staging_dir, target_dir).with_context(|| {
            format!(
                "{}: {}",
                crate::i18n::t("err_move_pages_dir"),
                target_dir.display()
            )
        })?;
        staging_guard.disarm();
        return Ok(target_dir.to_path_buf());
    }

    let parent = target_dir
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let cnt = TEMP_DOC_COUNTER.fetch_add(1, Ordering::Relaxed);

    if policy.backup {
        let backup_dir = PathBuf::from(format!("{}.bak", target_dir.to_string_lossy()));
        let displaced_bak = if fs::symlink_metadata(&backup_dir).is_ok() {
            let tmp = parent.join(format!(".konvert_oldbak_{}_{}", std::process::id(), cnt));
            fs::rename(&backup_dir, &tmp).with_context(|| {
                format!(
                    "{}: {}",
                    crate::i18n::t("err_move_backup_dir"),
                    backup_dir.display()
                )
            })?;
            Some(tmp)
        } else {
            None
        };

        if let Err(err) = fs::rename(target_dir, &backup_dir) {
            if let Some(ref db) = displaced_bak {
                let _ = fs::rename(db, &backup_dir);
            }
            return Err(err).with_context(|| {
                format!(
                    "{}: {}",
                    crate::i18n::t("err_create_backup"),
                    backup_dir.display()
                )
            });
        }

        if let Err(err) = fs::rename(staging_dir, target_dir) {
            let _ = fs::rename(&backup_dir, target_dir);
            if let Some(ref db) = displaced_bak {
                let _ = fs::rename(db, &backup_dir);
            }
            return Err(err).with_context(|| {
                format!(
                    "{}: {}",
                    crate::i18n::t("err_move_pages_dir"),
                    target_dir.display()
                )
            });
        }

        staging_guard.disarm();
        if let Some(db) = displaced_bak {
            remove_path_any(&db);
        }
    } else {
        let displaced = parent.join(format!(".konvert_old_{}_{}", std::process::id(), cnt));
        fs::rename(target_dir, &displaced).with_context(|| {
            format!(
                "{}: {}",
                crate::i18n::t("err_move_pages_dir"),
                target_dir.display()
            )
        })?;

        if let Err(err) = fs::rename(staging_dir, target_dir) {
            let _ = fs::rename(&displaced, target_dir);
            return Err(err).with_context(|| {
                format!(
                    "{}: {}",
                    crate::i18n::t("err_move_pages_dir"),
                    target_dir.display()
                )
            });
        }

        staging_guard.disarm();
        remove_path_any(&displaced);
    }

    Ok(target_dir.to_path_buf())
}

pub(super) fn build_pdftoppm_command(
    input_path: &Path,
    output_prefix: &Path,
    img_format: &str,
    dpi: u32,
    max_pages: u32,
) -> Command {
    let mut cmd = Command::new("pdftoppm");
    if img_format.eq_ignore_ascii_case("png") {
        cmd.arg("-png");
    } else {
        cmd.arg("-jpeg");
    }
    cmd.arg("-r").arg(dpi.to_string());

    // Cap page count if requested: 0 = unlimited, otherwise first N pages.
    if max_pages > 0 {
        cmd.arg("-l").arg(max_pages.to_string());
    }

    let safe_input = crate::converter::sanitize_cli_path(input_path);
    cmd.arg(safe_input).arg(output_prefix);
    cmd
}

pub fn convert_pdf_to_images(
    input_path: &Path,
    img_format: &str,
    dpi: u32,
    max_pages: u32,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    convert_pdf_to_images_with_policy(
        input_path,
        img_format,
        dpi,
        max_pages,
        custom_output_dir,
        OutputPolicy::default(),
    )
}

pub fn convert_pdf_to_images_with_policy(
    input_path: &Path,
    img_format: &str,
    dpi: u32,
    max_pages: u32,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    let file_stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("pdf_pages");

    let base_dir = crate::converter::get_output_dir(input_path, custom_output_dir);
    fs::create_dir_all(&base_dir)?;
    let pages_dir = crate::converter::claim_output_path_with_policy(
        base_dir.join(format!("{}_pages", file_stem)),
        policy,
    )?;

    let count = TEMP_DOC_COUNTER.fetch_add(1, Ordering::Relaxed);
    let staging_dir = base_dir.join(format!(
        ".konvert_tmp_pages_{}_{}",
        std::process::id(),
        count
    ));
    fs::create_dir_all(&staging_dir)?;
    let staging_guard = TempDirGuard::new(staging_dir.clone());

    let (tool_dir, _tool_guard) = allocate_pattern_safe_dir(&staging_dir)?;
    let output_prefix = tool_dir.join("page");
    let mut cmd = build_pdftoppm_command(input_path, &output_prefix, img_format, dpi, max_pages);

    let status = crate::process::run_tracked_status(&mut cmd).map_err(|e| {
        if crate::process::is_cancelled_error(&e) {
            e
        } else {
            e.context(crate::i18n::t("err_pdftoppm_not_found"))
        }
    })?;
    if !status.success() || !dir_has_files(&tool_dir) {
        bail!("{}", crate::i18n::t("err_pdf_render_images"));
    }

    if _tool_guard.is_some() {
        move_dir_contents(&tool_dir, &staging_dir)?;
    }

    commit_staged_dir(&staging_dir, staging_guard, &pages_dir, policy)
}

fn gs_output_file_arg(path: &Path) -> OsString {
    let mut arg = OsString::from("-sOutputFile=");
    arg.push(path.as_os_str());
    arg
}

pub(super) fn build_ghostscript_pdf_command(
    input_path: &Path,
    output_path: &Path,
    setting: &str,
    downsample_dpi: Option<u32>,
) -> Command {
    let mut cmd = crate::converter::gs_cmd();
    cmd.args(["-dCompatibilityLevel=1.4", setting]);

    if let Some(dpi) = downsample_dpi {
        cmd.arg("-dDownsampleColorImages=true")
            .arg("-dColorImageDownsampleType=/Bicubic")
            .arg(format!("-dColorImageResolution={}", dpi))
            .arg("-dDownsampleGrayImages=true")
            .arg("-dGrayImageDownsampleType=/Bicubic")
            .arg(format!("-dGrayImageResolution={}", dpi))
            .arg("-dDownsampleMonoImages=true")
            .arg(format!("-dMonoImageResolution={}", dpi.max(150)));
    }

    let safe_input = crate::converter::sanitize_cli_path(input_path);
    cmd.arg(gs_output_file_arg(output_path))
        .arg("-f")
        .arg(safe_input);
    cmd
}

fn run_ghostscript_pdf(
    input_path: &Path,
    output_path: &Path,
    setting: &str,
    downsample_dpi: Option<u32>,
) -> Result<()> {
    if crate::converter::gs_cmd()
        .arg("--version")
        .output()
        .is_err()
    {
        bail!("{}", crate::i18n::t("err_gs_not_installed"));
    }
    // Ghostscript treats `%` in -sOutputFile as printf format specifiers.
    let (gs_out_guard, _gs_stage_guard) = if output_path.to_string_lossy().contains('%') {
        let stage_dir = crate::converter::safe_dir_for_pattern(Path::new("%"));
        fs::create_dir_all(&stage_dir)?;
        let dir_guard = TempDirGuard::new(stage_dir.clone());
        let file_guard = TempFileGuard::new(stage_dir.join("out.pdf"));
        (Some(file_guard), Some(dir_guard))
    } else {
        (None, None)
    };
    let effective_out = gs_out_guard
        .as_ref()
        .map(TempFileGuard::path)
        .unwrap_or(output_path);

    let mut cmd = build_ghostscript_pdf_command(input_path, effective_out, setting, downsample_dpi);
    let status = match crate::process::run_tracked_status(&mut cmd) {
        Ok(s) => s,
        Err(err) => {
            if crate::process::is_cancelled_error(&err) {
                return Err(err);
            }
            return Err(err.context(crate::i18n::t("err_gs_spawn")));
        }
    };
    if !status.success() {
        bail!("{}", crate::i18n::t("err_gs_compress_failed"));
    }

    if let Some(tmp_guard) = gs_out_guard {
        let tmp = tmp_guard.path();
        if fs::metadata(tmp).map(|m| m.len()).unwrap_or(0) == 0 {
            bail!("{}", crate::i18n::t("err_gs_compress_failed"));
        }
        if fs::rename(tmp, output_path).is_ok() {
            tmp_guard.disarm();
        } else {
            fs::copy(tmp, output_path)?;
        }
    }
    Ok(())
}

pub fn compress_pdf_to_size(
    input_path: &Path,
    target_bytes: u64,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    compress_pdf_to_size_with_policy(
        input_path,
        target_bytes,
        custom_output_dir,
        OutputPolicy::default(),
    )
}

pub fn compress_pdf_to_size_with_policy(
    input_path: &Path,
    target_bytes: u64,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    compress_pdf_to_size_with_runner(
        input_path,
        target_bytes,
        custom_output_dir,
        policy,
        run_ghostscript_pdf,
    )
}

pub(super) fn compress_pdf_to_size_with_runner<F>(
    input_path: &Path,
    target_bytes: u64,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
    mut run_gs: F,
) -> Result<PathBuf>
where
    F: FnMut(&Path, &Path, &str, Option<u32>) -> Result<()>,
{
    if target_bytes == 0 {
        bail!("{}", crate::i18n::t("err_target_size_zero"));
    }

    let current_bytes = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    if current_bytes == 0 {
        bail!(
            "{}: {}",
            crate::i18n::t("err_file_empty_or_unreadable"),
            input_path.display()
        );
    }

    if current_bytes <= target_bytes {
        bail!(
            "{} ({} <= {}).",
            crate::i18n::t("err_file_already_smaller"),
            crate::history::format_bytes(current_bytes),
            crate::history::format_bytes(target_bytes)
        );
    }

    let output_path = crate::converter::claim_output_path_with_policy(
        crate::converter::determine_suffixed_output_path(
            input_path,
            "compressed",
            "pdf",
            custom_output_dir,
        ),
        policy,
    )?;
    crate::converter::ensure_parent_dir(&output_path)?;

    // Start at higher quality (/ebook) and step down to (/screen) if needed.
    // Result is measured at each step and accepted only when <= target_bytes.
    let ladder: [(&str, Option<u32>); 5] = [
        ("-dPDFSETTINGS=/ebook", None),
        ("-dPDFSETTINGS=/ebook", Some(96)),
        ("-dPDFSETTINGS=/screen", None),
        ("-dPDFSETTINGS=/screen", Some(48)),
        ("-dPDFSETTINGS=/screen", Some(36)),
    ];

    let pending = crate::converter::PendingOutput::new(&output_path);
    let mut best_size: Option<u64> = None;

    for (setting, dpi) in ladder {
        let _ = fs::remove_file(pending.path());
        if let Err(err) = run_gs(input_path, pending.path(), setting, dpi) {
            if crate::process::is_cancelled_error(&err) {
                return Err(err);
            }
            eprintln!(
                "{} ({}): {:#}",
                crate::i18n::t("warn_pdf_compress_step"),
                setting,
                err
            );
            continue;
        }

        let Ok(meta) = fs::metadata(pending.path()) else {
            continue;
        };
        let size = meta.len();
        if size == 0 {
            let _ = fs::remove_file(pending.path());
            continue;
        }

        if size <= target_bytes {
            return pending.commit_with_policy(policy);
        }

        // Remember smallest achieved size even if target wasn't reached; leave target file untouched.
        if best_size.is_none_or(|best| size < best) {
            best_size = Some(size);
        }
    }

    drop(pending);

    if let Some(size) = best_size {
        bail!(
            "{}: {} -> {}",
            crate::i18n::t("err_target_size_not_reached"),
            crate::history::format_bytes(target_bytes),
            crate::history::format_bytes(size)
        );
    }

    bail!("{}", crate::i18n::t("err_gs_compress_failed"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LargerThanInputError {
    pub orig_bytes: u64,
    pub out_bytes: u64,
}

impl std::fmt::Display for LargerThanInputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Output ({} bytes) is not smaller than input ({} bytes)",
            self.out_bytes, self.orig_bytes
        )
    }
}

impl std::error::Error for LargerThanInputError {}

pub fn compress_pdf(input_path: &Path, custom_output_dir: Option<&Path>) -> Result<PathBuf> {
    compress_pdf_with_options_and_policy(
        input_path,
        custom_output_dir,
        false,
        OutputPolicy::default(),
    )
}

pub fn compress_pdf_with_options(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    skip_if_larger: bool,
) -> Result<PathBuf> {
    compress_pdf_with_options_and_policy(
        input_path,
        custom_output_dir,
        skip_if_larger,
        OutputPolicy::default(),
    )
}

pub fn compress_pdf_with_options_and_policy(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    skip_if_larger: bool,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    compress_pdf_with_runner(
        input_path,
        custom_output_dir,
        skip_if_larger,
        policy,
        |inp, out, setting| run_ghostscript_pdf(inp, out, setting, None),
    )
}

pub(super) fn compress_pdf_with_runner<F>(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    skip_if_larger: bool,
    policy: OutputPolicy,
    mut run_gs: F,
) -> Result<PathBuf>
where
    F: FnMut(&Path, &Path, &str) -> Result<()>,
{
    let orig_bytes = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let output_path = crate::converter::claim_output_path_with_policy(
        crate::converter::determine_suffixed_output_path(
            input_path,
            "compressed",
            "pdf",
            custom_output_dir,
        ),
        policy,
    )?;
    crate::converter::ensure_parent_dir(&output_path)?;

    let pending = crate::converter::PendingOutput::new(&output_path);
    run_gs(input_path, pending.path(), "-dPDFSETTINGS=/ebook")?;
    let out_bytes = fs::metadata(pending.path()).map(|m| m.len()).unwrap_or(0);
    if out_bytes == 0 {
        bail!("{}", crate::i18n::t("err_gs_compress_failed"));
    }

    if orig_bytes > 0 && out_bytes >= orig_bytes {
        // If /ebook inflated the PDF, try /screen in a separate temp file;
        // never commit partial output on error or cancellation.
        let retry_cnt = TEMP_DOC_COUNTER.fetch_add(1, Ordering::Relaxed);
        let retry_parent = pending
            .path()
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let retry_tmp = retry_parent.join(format!(
            ".konvert_gs_retry_{}_{}.pdf",
            std::process::id(),
            retry_cnt
        ));
        let _retry_guard = TempFileGuard::new(retry_tmp.clone());

        run_gs(input_path, &retry_tmp, "-dPDFSETTINGS=/screen")?;
        let retry_bytes = fs::metadata(&retry_tmp).map(|m| m.len()).unwrap_or(0);
        if retry_bytes == 0 {
            bail!("{}", crate::i18n::t("err_gs_compress_failed"));
        }

        if retry_bytes < orig_bytes {
            fs::rename(&retry_tmp, pending.path()).or_else(|_| {
                fs::copy(&retry_tmp, pending.path())?;
                Ok::<(), anyhow::Error>(())
            })?;
        } else if skip_if_larger {
            drop(pending);
            return Err(anyhow::Error::new(LargerThanInputError {
                orig_bytes,
                out_bytes: retry_bytes,
            }));
        } else {
            fs::copy(input_path, pending.path()).with_context(|| {
                format!(
                    "{}: {}",
                    crate::i18n::t("err_pdf_copy"),
                    pending.path().display()
                )
            })?;
        }
    }

    pending.commit_with_policy(policy)
}

fn dir_has_pdf_files(dir: &Path) -> bool {
    fs::read_dir(dir)
        .ok()
        .map(|entries| {
            entries.flatten().any(|e| {
                e.path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
            })
        })
        .unwrap_or(false)
}

fn clear_dir_contents(dir: &Path) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let _ = fs::remove_dir_all(p);
            } else {
                let _ = fs::remove_file(p);
            }
        }
    }
}

/// Splits a PDF into individual single-page PDF files inside `<stem>_pages/`.
/// Tries `qpdf --split-pages=1`, then `pdfseparate`, then Ghostscript.
pub fn split_pdf_pages(input_path: &Path, custom_output_dir: Option<&Path>) -> Result<PathBuf> {
    split_pdf_pages_with_policy(input_path, custom_output_dir, OutputPolicy::default())
}

pub fn split_pdf_pages_with_policy(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    split_pdf_pages_with_tools(
        input_path,
        custom_output_dir,
        crate::deps::command_exists("qpdf"),
        crate::deps::command_exists("pdfseparate"),
        crate::deps::command_exists("gs"),
        policy,
    )
}

pub(super) fn split_pdf_pages_with_tools(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    allow_qpdf: bool,
    allow_pdfseparate: bool,
    allow_gs: bool,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    if !input_path.exists() {
        bail!(
            "{}: {}",
            crate::i18n::t("err_input_not_found"),
            input_path.display()
        );
    }
    let file_stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("pdf_pages");

    let base_dir = crate::converter::get_output_dir(input_path, custom_output_dir);
    fs::create_dir_all(&base_dir)?;
    let pages_dir = crate::converter::claim_output_path_with_policy(
        base_dir.join(format!("{}_pages", file_stem)),
        policy,
    )?;

    let count = TEMP_DOC_COUNTER.fetch_add(1, Ordering::Relaxed);
    let staging_dir = base_dir.join(format!(
        ".konvert_tmp_split_{}_{}",
        std::process::id(),
        count
    ));
    fs::create_dir_all(&staging_dir)?;
    let staging_guard = TempDirGuard::new(staging_dir.clone());
    let (tool_dir, _tool_guard) = allocate_pattern_safe_dir(&staging_dir)?;
    let safe_input = crate::converter::sanitize_cli_path(input_path);

    let mut succeeded = false;

    if allow_qpdf {
        let pattern = tool_dir.join("page_%d.pdf");
        let mut cmd = Command::new("qpdf");
        cmd.arg("--split-pages=1").arg(&safe_input).arg(&pattern);
        match crate::process::run_tracked_status(&mut cmd) {
            Ok(st) if (st.success() || st.code() == Some(3)) && dir_has_pdf_files(&tool_dir) => {
                succeeded = true;
            }
            Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
            _ => clear_dir_contents(&tool_dir),
        }
    }

    if !succeeded && allow_pdfseparate {
        let pattern = tool_dir.join("page_%04d.pdf");
        let mut cmd = Command::new("pdfseparate");
        cmd.arg(&safe_input).arg(&pattern);
        match crate::process::run_tracked_status(&mut cmd) {
            Ok(st) if st.success() && dir_has_pdf_files(&tool_dir) => {
                succeeded = true;
            }
            Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
            _ => clear_dir_contents(&tool_dir),
        }
    }

    if !succeeded && allow_gs {
        let pattern = tool_dir.join("page_%04d.pdf");
        let mut cmd = crate::converter::gs_cmd();
        cmd.arg(gs_output_file_arg(&pattern))
            .arg("-f")
            .arg(&safe_input);
        match crate::process::run_tracked_status(&mut cmd) {
            Ok(st) if st.success() && dir_has_pdf_files(&tool_dir) => {
                succeeded = true;
            }
            Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
            _ => clear_dir_contents(&tool_dir),
        }
    }

    if !succeeded {
        bail!(
            "{}: {}",
            crate::i18n::t("err_pdf_split_failed"),
            input_path.display()
        );
    }

    if _tool_guard.is_some() {
        move_dir_contents(&tool_dir, &staging_dir)?;
    }

    commit_staged_dir(&staging_dir, staging_guard, &pages_dir, policy)
}

fn is_valid_page_endpoint(token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    if token == "z" {
        return true;
    }
    if let Some(rest) = token.strip_prefix('r') {
        return !rest.is_empty()
            && rest.chars().all(|c| c.is_ascii_digit())
            && rest.parse::<u32>().is_ok_and(|n| n >= 1);
    }
    token.chars().all(|c| c.is_ascii_digit()) && token.parse::<u32>().is_ok_and(|n| n >= 1)
}

/// Strictly validates a PDF page selection spec (only ASCII digits, `,`, `-`, `r`, `z`;
/// rejects leading `-` flag injection and malformed tokens).
pub fn validate_pdf_page_spec(spec: &str) -> Result<String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        bail!("{}", crate::i18n::t("err_pdf_pages_empty"));
    }
    if trimmed.starts_with('-') {
        bail!("{}", crate::i18n::t("err_pdf_pages_leading_dash"));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, ',' | '-' | 'r' | 'z'))
    {
        bail!(
            "{}: '{}'",
            crate::i18n::t("err_pdf_pages_invalid_chars"),
            trimmed
        );
    }
    for seg in trimmed.split(',') {
        if seg.is_empty() {
            bail!(
                "{}: '{}'",
                crate::i18n::t("err_pdf_pages_empty_segment"),
                trimmed
            );
        }
        if let Some((start, end)) = seg.split_once('-') {
            if end.contains('-') || !is_valid_page_endpoint(start) || !is_valid_page_endpoint(end) {
                bail!(
                    "{}: '{}' ('{}')",
                    crate::i18n::t("err_pdf_pages_invalid_range"),
                    seg,
                    trimmed
                );
            }
        } else if !is_valid_page_endpoint(seg) {
            bail!(
                "{}: '{}' ('{}')",
                crate::i18n::t("err_pdf_pages_invalid_token"),
                seg,
                trimmed
            );
        }
    }
    Ok(trimmed.to_string())
}

fn parse_simple_gs_page_range(spec: &str) -> Option<(u32, u32)> {
    if spec.contains(',') || spec.contains('r') || spec.contains('z') {
        return None;
    }
    if let Some((start, end)) = spec.split_once('-') {
        let s: u32 = start.parse().ok()?;
        let e: u32 = end.parse().ok()?;
        if s >= 1 && e >= s { Some((s, e)) } else { None }
    } else {
        let p: u32 = spec.parse().ok()?;
        if p >= 1 { Some((p, p)) } else { None }
    }
}

/// Extracts or reorders pages from a PDF into `<stem>_reordered.pdf`.
/// Uses `qpdf --empty --pages <in> <spec> -- <out>`, with Ghostscript fallback for contiguous numeric ranges.
pub fn reorder_pdf_pages(
    input_path: &Path,
    page_spec: &str,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    reorder_pdf_pages_with_policy(
        input_path,
        page_spec,
        custom_output_dir,
        OutputPolicy::default(),
    )
}

pub fn reorder_pdf_pages_with_policy(
    input_path: &Path,
    page_spec: &str,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    reorder_pdf_pages_with_runner(
        input_path,
        page_spec,
        custom_output_dir,
        crate::deps::command_exists("qpdf"),
        crate::deps::command_exists("gs"),
        policy,
        |cmd| crate::process::run_tracked_status(cmd).map(|st| st.success()),
    )
}

pub(super) fn reorder_pdf_pages_with_runner<F>(
    input_path: &Path,
    page_spec: &str,
    custom_output_dir: Option<&Path>,
    allow_qpdf: bool,
    allow_gs: bool,
    policy: OutputPolicy,
    mut run_cmd: F,
) -> Result<PathBuf>
where
    F: FnMut(&mut Command) -> Result<bool>,
{
    if !input_path.exists() {
        bail!(
            "{}: {}",
            crate::i18n::t("err_input_not_found"),
            input_path.display()
        );
    }
    let valid_spec = validate_pdf_page_spec(page_spec)?;

    let output_path = crate::converter::claim_output_path_with_policy(
        crate::converter::determine_suffixed_output_path(
            input_path,
            "reordered",
            "pdf",
            custom_output_dir,
        ),
        policy,
    )?;
    crate::converter::ensure_parent_dir(&output_path)?;
    let pending = crate::converter::PendingOutput::new(&output_path);
    let safe_input = crate::converter::sanitize_cli_path(input_path);

    if allow_qpdf {
        let mut cmd = Command::new("qpdf");
        cmd.arg("--empty")
            .arg("--pages")
            .arg(&safe_input)
            .arg(&valid_spec)
            .arg("--")
            .arg(pending.path());
        match crate::process::run_tracked_status(&mut cmd) {
            Ok(st)
                if (st.success() || st.code() == Some(3))
                    && fs::metadata(pending.path()).is_ok_and(|m| m.len() > 0) =>
            {
                return pending.commit_with_policy(policy);
            }
            Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
            _ => {
                let _ = fs::remove_file(pending.path());
            }
        }
    }

    if let Some((first_page, last_page)) = parse_simple_gs_page_range(&valid_spec)
        && allow_gs
    {
        let (gs_out_guard, _gs_stage_guard) = if pending.path().to_string_lossy().contains('%') {
            let stage_dir = crate::converter::safe_dir_for_pattern(Path::new("%"));
            fs::create_dir_all(&stage_dir)?;
            let dir_guard = TempDirGuard::new(stage_dir.clone());
            let file_guard = TempFileGuard::new(stage_dir.join("reordered.pdf"));
            (Some(file_guard), Some(dir_guard))
        } else {
            (None, None)
        };
        let effective_out = gs_out_guard
            .as_ref()
            .map(TempFileGuard::path)
            .unwrap_or(pending.path());
        let mut cmd = crate::converter::gs_cmd();
        cmd.arg(format!("-dFirstPage={}", first_page))
            .arg(format!("-dLastPage={}", last_page))
            .arg(gs_output_file_arg(effective_out))
            .arg("-f")
            .arg(&safe_input);
        match run_cmd(&mut cmd) {
            Ok(true) => {
                if let Some(tmp_guard) = gs_out_guard {
                    let tmp = tmp_guard.path();
                    if fs::rename(tmp, pending.path()).is_ok() {
                        tmp_guard.disarm();
                    } else {
                        fs::copy(tmp, pending.path())?;
                    }
                }
                if fs::metadata(pending.path()).is_ok_and(|m| m.len() > 0) {
                    return pending.commit_with_policy(policy);
                }
            }
            Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
            _ => {
                let _ = fs::remove_file(pending.path());
            }
        }
    }

    bail!(
        "Failed to extract/reorder PDF pages '{}': install qpdf for full page selection support",
        valid_spec
    )
}
