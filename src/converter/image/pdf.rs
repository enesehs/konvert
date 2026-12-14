use anyhow::{Context, Result, bail};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{
    OutputPolicy, TempDirGuard, claim_output_path_with_policy, determine_output_path_with_policy,
    ensure_parent_dir, get_output_dir,
};

fn gs_escaped_output_file_arg(output_path: &Path) -> OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let bytes = output_path.as_os_str().as_bytes();
        let mut out = Vec::with_capacity(bytes.len() + 16);
        out.extend_from_slice(b"-sOutputFile=");
        for &b in bytes {
            if b == b'%' {
                out.push(b'%');
            }
            out.push(b);
        }
        OsString::from_vec(out)
    }
    #[cfg(not(unix))]
    {
        let escaped = output_path.to_string_lossy().replace('%', "%%");
        OsString::from(format!("-sOutputFile={}", escaped))
    }
}

pub(super) fn build_gs_merge_command(inputs: &[PathBuf], output_path: &Path) -> Command {
    let safe_out = crate::converter::sanitize_cli_path(output_path);
    let mut cmd = crate::converter::gs_cmd();
    cmd.arg(gs_escaped_output_file_arg(&safe_out));
    cmd.arg("-f");
    for pdf in inputs {
        cmd.arg(crate::converter::sanitize_cli_path(pdf));
    }
    cmd
}

pub fn merge_images_to_pdf(
    images: &[PathBuf],
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    merge_images_to_pdf_with_policy(images, custom_output_dir, OutputPolicy::default())
}

pub fn merge_images_to_pdf_with_policy(
    images: &[PathBuf],
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    if images.is_empty() {
        bail!("{}", crate::i18n::t("err_no_images_to_merge"));
    }

    let safe_images: Vec<PathBuf> = images
        .iter()
        .map(|p| crate::converter::sanitize_cli_path(p))
        .collect();

    let first_stem = images[0]
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("images");

    let target_dir = get_output_dir(&images[0], custom_output_dir);
    let output_path = claim_output_path_with_policy(
        target_dir.join(format!("{}_merged.pdf", first_stem)),
        policy,
    )?;
    ensure_parent_dir(&output_path)?;

    let pending = crate::converter::PendingOutput::new(&output_path);

    // If all inputs are PDFs, use Ghostscript directly instead of ImageMagick (avoids policy.xml restrictions).
    let all_pdf = safe_images.iter().all(|f| {
        f.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("pdf"))
            .unwrap_or(false)
    });

    if all_pdf && crate::deps::command_exists("gs") {
        let mut cmd = build_gs_merge_command(&safe_images, pending.path());
        let status = crate::process::run_tracked_status(&mut cmd).map_err(|e| {
            if crate::process::is_cancelled_error(&e) {
                e
            } else {
                e.context(crate::i18n::t("err_gs_run"))
            }
        })?;
        if !status.success() {
            bail!("{}", crate::i18n::t("err_gs_merge_pdf"));
        }
        return pending.commit_with_policy(policy);
    }

    // For large batches (>50 files), merge in chunks of 50 to avoid exceeding ARG_MAX and ImageMagick memory limits.
    if safe_images.len() > 50 {
        eprintln!(
            "Konvert ({}): {}",
            safe_images.len(),
            crate::i18n::t("msg_merge_chunking")
        );
        static CHUNK_DIR_COUNTER: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let chunk_id = CHUNK_DIR_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temp_path = std::env::temp_dir().join(format!(
            "konvert_merge_chunks_{}_{}",
            std::process::id(),
            chunk_id
        ));
        std::fs::create_dir_all(&temp_path)
            .with_context(|| crate::i18n::t("err_temp_dir_create"))?;
        let _guard = TempDirGuard::new(temp_path.clone());

        let mut chunk_pdfs = Vec::new();
        for (i, chunk) in images.chunks(50).enumerate() {
            crate::process::wait_if_paused_or_cancelled()?;
            let chunk_pdf = temp_path.join(format!("chunk_{:04}.pdf", i));
            let mut chunk_args: Vec<std::ffi::OsString> = chunk
                .iter()
                .map(|img| crate::converter::im_input_arg(img))
                .collect();
            chunk_args.push(std::ffi::OsStr::new("-auto-orient").to_os_string());
            chunk_args.push(chunk_pdf.as_os_str().to_os_string());
            crate::converter::run_imagemagick(&chunk_args).map_err(|e| {
                if crate::process::is_cancelled_error(&e) {
                    e
                } else {
                    e.context(format!(
                        "{} (#{})",
                        crate::i18n::t("err_merge_part_pdf"),
                        i + 1
                    ))
                }
            })?;
            chunk_pdfs.push(chunk_pdf);
        }

        if crate::deps::command_exists("gs") {
            let mut cmd = build_gs_merge_command(&chunk_pdfs, pending.path());
            let status = crate::process::run_tracked_status(&mut cmd).map_err(|e| {
                if crate::process::is_cancelled_error(&e) {
                    e
                } else {
                    e.context(crate::i18n::t("err_gs_run"))
                }
            })?;
            if !status.success() {
                bail!("{}", crate::i18n::t("err_gs_merge_parts"));
            }
        } else {
            let mut final_args: Vec<std::ffi::OsString> = chunk_pdfs
                .iter()
                .map(|p| crate::converter::im_input_arg(p))
                .collect();
            final_args.push(pending.path().as_os_str().to_os_string());
            crate::converter::run_imagemagick(&final_args).map_err(|e| {
                if crate::process::is_cancelled_error(&e) {
                    e
                } else {
                    e.context(crate::i18n::t("err_gs_merge_parts"))
                }
            })?;
        }
        return pending.commit_with_policy(policy);
    }

    let mut args: Vec<std::ffi::OsString> = images
        .iter()
        .map(|img| crate::converter::im_input_arg(img))
        .collect();
    args.push(std::ffi::OsStr::new("-auto-orient").to_os_string());
    args.push(pending.path().as_os_str().to_os_string());

    crate::converter::run_imagemagick(&args).map_err(|e| {
        if crate::process::is_cancelled_error(&e) {
            e
        } else {
            e.context(crate::i18n::t("err_gs_merge_pdf"))
        }
    })?;

    pending.commit_with_policy(policy)
}

pub fn image_to_pdf(input_path: &Path, custom_output_dir: Option<&Path>) -> Result<PathBuf> {
    image_to_pdf_with_policy(input_path, custom_output_dir, OutputPolicy::default())
}

pub fn image_to_pdf_with_policy(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    image_to_pdf_with_policy_and_strip(input_path, custom_output_dir, policy, false)
}

pub fn image_to_pdf_with_policy_and_strip(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
    strip_metadata: bool,
) -> Result<PathBuf> {
    let output_path = claim_output_path_with_policy(
        determine_output_path_with_policy(input_path, "pdf", custom_output_dir, policy),
        policy,
    )?;
    ensure_parent_dir(&output_path)?;

    let pending = crate::converter::PendingOutput::new(&output_path);
    let im_input = crate::converter::im_input_arg(input_path);
    let mut args = vec![
        im_input,
        std::ffi::OsStr::new("-auto-orient").to_os_string(),
    ];
    if strip_metadata {
        args.push(std::ffi::OsStr::new("-strip").to_os_string());
    }
    args.push(pending.path().as_os_str().to_os_string());

    crate::converter::run_imagemagick(&args).map_err(|e| {
        if crate::process::is_cancelled_error(&e) {
            e
        } else {
            e.context(crate::i18n::t("err_gs_merge_pdf"))
        }
    })?;

    pending.commit_with_policy(policy)
}
