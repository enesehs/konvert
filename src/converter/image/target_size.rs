use anyhow::{Result, bail};
use std::fs;
use std::path::{Path, PathBuf};

use super::{
    OutputPolicy, claim_output_path_with_policy, determine_suffixed_output_path, ensure_parent_dir,
    imagemagick_first_frame_arg,
};

pub fn compress_image_to_size(
    input_path: &Path,
    target_bytes: u64,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    compress_image_to_size_with_policy(
        input_path,
        target_bytes,
        custom_output_dir,
        OutputPolicy::default(),
    )
}

pub fn compress_image_to_size_with_policy(
    input_path: &Path,
    target_bytes: u64,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    compress_image_to_size_with_suffix_and_policy(
        input_path,
        target_bytes,
        custom_output_dir,
        None,
        policy,
    )
}

pub fn compress_image_to_size_with_suffix_and_policy(
    input_path: &Path,
    target_bytes: u64,
    custom_output_dir: Option<&Path>,
    suffix_override: Option<&str>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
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

    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("jpg")
        .to_lowercase();

    // Lossless/vector/palette formats do not shrink with quality tuning; switch to WebP when target is small.
    let target_ext = if matches!(
        ext.as_str(),
        "png" | "bmp" | "tiff" | "tif" | "qoi" | "svg" | "ico" | "gif"
    ) && current_bytes > target_bytes
    {
        "webp"
    } else {
        &ext
    };

    let suffix = suffix_override.unwrap_or(match target_bytes {
        bytes if bytes == 20 * 1024 * 1024 => "20mb",
        bytes if bytes == 8 * 1024 * 1024 => "8mb",
        bytes if bytes == 25 * 1024 * 1024 => "25mb",
        _ => "target",
    });
    let output_path = claim_output_path_with_policy(
        determine_suffixed_output_path(input_path, suffix, target_ext, custom_output_dir),
        policy,
    )?;
    ensure_parent_dir(&output_path)?;

    let pending = crate::converter::PendingOutput::new(&output_path);
    let mut first_error: Option<anyhow::Error> = None;
    let mut min_reached_size: Option<u64> = None;

    let mut try_encode =
        |scale: Option<&str>, quality: Option<u8>, define: Option<&str>| -> Option<u64> {
            let mut args: Vec<std::ffi::OsString> = Vec::new();
            if ext == "svg" {
                args.push(std::ffi::OsStr::new("-background").to_os_string());
                args.push(std::ffi::OsStr::new("none").to_os_string());
                args.push(std::ffi::OsStr::new("-density").to_os_string());
                args.push(std::ffi::OsStr::new("300").to_os_string());
            }
            args.push(imagemagick_first_frame_arg(input_path));
            args.push(std::ffi::OsStr::new("-auto-orient").to_os_string());
            args.push(std::ffi::OsStr::new("-strip").to_os_string());
            if let Some(sc) = scale {
                args.push(std::ffi::OsStr::new("-resize").to_os_string());
                args.push(std::ffi::OsStr::new(sc).to_os_string());
            }
            if let Some(def) = define {
                args.push(std::ffi::OsStr::new("-define").to_os_string());
                args.push(std::ffi::OsStr::new(def).to_os_string());
            }
            if let Some(q) = quality {
                args.push(std::ffi::OsStr::new("-quality").to_os_string());
                args.push(std::ffi::OsStr::new(&q.to_string()).to_os_string());
            }
            args.push(pending.path().as_os_str().to_os_string());

            match crate::converter::run_imagemagick(&args) {
                Ok(()) => match fs::metadata(pending.path()) {
                    Ok(meta) if meta.len() > 0 => {
                        let len = meta.len();
                        min_reached_size = Some(min_reached_size.map_or(len, |prev| prev.min(len)));
                        Some(len)
                    }
                    _ => None,
                },
                Err(err) => {
                    if first_error.is_none() {
                        first_error = Some(err);
                    }
                    None
                }
            }
        };

    // Single-pass target sizing (-define jpeg:extent / webp:target-size)
    let single_pass_define = if matches!(target_ext, "jpg" | "jpeg") {
        Some(format!("jpeg:extent={}B", target_bytes))
    } else if target_ext == "webp" {
        Some(format!("webp:target-size={}", target_bytes))
    } else {
        None
    };
    if let Some(ref def) = single_pass_define {
        let len_opt = try_encode(None, None, Some(def));
        if crate::process::is_job_cancelled() {
            return Err(crate::process::cancelled_error());
        }
        if let Some(len) = len_opt
            && len <= target_bytes
        {
            return pending.commit_with_policy(policy);
        }
    }

    // Fallback: binary search over scale steps to find the highest-quality result that fits.
    let scales = [None, Some("75%"), Some("50%"), Some("35%")];
    for scale in scales {
        let high_opt = try_encode(scale, Some(82), None);
        if crate::process::is_job_cancelled() {
            return Err(crate::process::cancelled_error());
        }
        if let Some(len) = high_opt
            && len <= target_bytes
        {
            return pending.commit_with_policy(policy);
        }
        let low_opt = try_encode(scale, Some(35), None);
        if crate::process::is_job_cancelled() {
            return Err(crate::process::cancelled_error());
        }
        if let Some(len) = low_opt
            && len <= target_bytes
        {
            let mut low = 36u8;
            let mut high = 81u8;
            let mut best_q = 35u8;
            let mut last_q = 35u8;
            while low <= high {
                let mid = low + (high - low) / 2;
                last_q = mid;
                let mid_opt = try_encode(scale, Some(mid), None);
                if crate::process::is_job_cancelled() {
                    return Err(crate::process::cancelled_error());
                }
                if matches!(mid_opt, Some(l) if l <= target_bytes) {
                    best_q = mid;
                    low = mid + 1;
                } else {
                    high = mid - 1;
                }
            }
            if last_q != best_q {
                let _ = try_encode(scale, Some(best_q), None);
                if crate::process::is_job_cancelled() {
                    return Err(crate::process::cancelled_error());
                }
            }
            if fs::metadata(pending.path()).is_ok_and(|m| m.len() <= target_bytes) {
                return pending.commit_with_policy(policy);
            }
        }
    }

    // Target not reached: temp file is deleted on drop, preserving any existing output.
    if crate::process::is_job_cancelled() {
        return Err(crate::process::cancelled_error());
    }
    let reached_size = min_reached_size.unwrap_or(0);
    drop(pending);
    if reached_size == 0
        && let Some(err) = first_error
    {
        bail!(
            "{}: {:#}",
            crate::i18n::t("err_target_size_not_reached"),
            err
        );
    }
    bail!(
        "{}: {} -> {}",
        crate::i18n::t("err_target_size_not_reached"),
        crate::history::format_bytes(target_bytes),
        crate::history::format_bytes(reached_size)
    );
}
