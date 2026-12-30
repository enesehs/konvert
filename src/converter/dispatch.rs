use anyhow::{Context, Result, bail};
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use super::{
    BatchResult, ConvertOptions, ConvertOutcome, DispatchBatchResult, DispatchConvertOutcome,
    LargerConvertCandidate, OutputPolicy, SkipReason, TargetAction, audio,
    determine_output_path_with_naming, determine_suffixed_output_path, document, get_output_dir,
    image, is_audio_ext, is_image_ext, is_subtitle_ext, is_supported_subtitle_target, is_video_ext,
    next_free_path, paths_refer_to_same_target, reset_claimed_outputs,
    resolve_discord_target_bytes, restore_clean_name_after_trash, sanitize_cli_path, set_job_count,
    should_skip_same_ext, trash_original_after_success, video,
};

fn parse_action_and_jxl_lossless(target: &str) -> Result<(TargetAction, bool)> {
    let action = TargetAction::parse(target)?;
    match action {
        TargetAction::Convert(ref fmt) if fmt == "jxl_lossless" => {
            Ok((TargetAction::Convert("jxl".to_string()), true))
        }
        other => Ok((other, false)),
    }
}

/// Computes the target path and collision status for an input file before conversion.
/// Returns `(predicted_path, has_collision)`.
pub fn plan_output_path(
    input_path: &Path,
    opts: &ConvertOptions,
    force: bool,
) -> Result<(PathBuf, bool)> {
    let (action, _) = parse_action_and_jxl_lossless(&opts.target)?;
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let out_dir = opts.custom_output_dir.as_deref();

    let candidate = match action {
        TargetAction::StripMetadata => {
            determine_suffixed_output_path(input_path, "clean", &ext, out_dir)
        }
        TargetAction::Resize(_) => {
            let resize_ext = if ext == "svg" { "png" } else { &ext };
            determine_suffixed_output_path(input_path, "resized", resize_ext, out_dir)
        }
        TargetAction::Rotate(angle) => {
            let rot_ext = if ext == "svg" { "png" } else { &ext };
            determine_suffixed_output_path(
                input_path,
                &format!("rotated_{}", angle.degrees()),
                rot_ext,
                out_dir,
            )
        }
        TargetAction::Flip(axis) => {
            let flip_ext = if ext == "svg" { "png" } else { &ext };
            determine_suffixed_output_path(input_path, axis.suffix(), flip_ext, out_dir)
        }
        TargetAction::SplitPdf => {
            let stem = input_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("pdf_pages");
            get_output_dir(input_path, out_dir).join(format!("{}_pages", stem))
        }
        TargetAction::PdfPages(_) => {
            determine_suffixed_output_path(input_path, "reordered", "pdf", out_dir)
        }
        TargetAction::DecodeQr => {
            return Ok((input_path.to_path_buf(), false));
        }
        TargetAction::NormalizeAudio => {
            determine_suffixed_output_path(input_path, "normalized", &ext, out_dir)
        }
        TargetAction::RemoveAudio => {
            determine_suffixed_output_path(input_path, "muted", &ext, out_dir)
        }
        TargetAction::Compress => {
            if is_image_ext(&ext) {
                determine_suffixed_output_path(input_path, "compressed", "webp", out_dir)
            } else if ext == "pdf" {
                determine_suffixed_output_path(input_path, "compressed", "pdf", out_dir)
            } else if is_video_ext(&ext) {
                determine_suffixed_output_path(input_path, "compressed", "mp4", out_dir)
            } else {
                determine_suffixed_output_path(input_path, "compressed", &ext, out_dir)
            }
        }
        TargetAction::Discord => {
            if is_video_ext(&ext) {
                determine_suffixed_output_path(input_path, "discord", "mp4", out_dir)
            } else if ext == "pdf" {
                determine_suffixed_output_path(input_path, "compressed", "pdf", out_dir)
            } else {
                let target_ext = if is_image_ext(&ext)
                    && matches!(ext.as_str(), "png" | "bmp" | "tiff" | "tif" | "qoi")
                {
                    "webp"
                } else {
                    &ext
                };
                determine_suffixed_output_path(input_path, "discord", target_ext, out_dir)
            }
        }
        TargetAction::TargetSize(bytes) => {
            if is_video_ext(&ext) {
                let suffix = if bytes == 20 * 1024 * 1024 {
                    "discord_20mb"
                } else if bytes == 8 * 1024 * 1024 {
                    "discord_8mb"
                } else if bytes == 25 * 1024 * 1024 {
                    "email_25mb"
                } else {
                    "target_size"
                };
                determine_suffixed_output_path(input_path, suffix, "mp4", out_dir)
            } else if ext == "pdf" {
                determine_suffixed_output_path(input_path, "compressed", "pdf", out_dir)
            } else {
                let suffix = if bytes == 20 * 1024 * 1024 {
                    "20mb"
                } else if bytes == 8 * 1024 * 1024 {
                    "8mb"
                } else if bytes == 25 * 1024 * 1024 {
                    "25mb"
                } else {
                    "target"
                };
                let target_ext = if is_image_ext(&ext)
                    && matches!(ext.as_str(), "png" | "bmp" | "tiff" | "tif" | "qoi")
                {
                    "webp"
                } else {
                    &ext
                };
                determine_suffixed_output_path(input_path, suffix, target_ext, out_dir)
            }
        }
        TargetAction::WebOpt => {
            if is_image_ext(&ext) {
                determine_suffixed_output_path(input_path, "web", "webp", out_dir)
            } else if is_video_ext(&ext) {
                determine_suffixed_output_path(input_path, "web", "mp4", out_dir)
            } else {
                determine_suffixed_output_path(input_path, "web", &ext, out_dir)
            }
        }
        TargetAction::ExtractAudio => {
            determine_output_path_with_naming(input_path, "mp3", out_dir, opts.naming)
        }
        TargetAction::Frames => {
            let stem = input_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("video");
            get_output_dir(input_path, out_dir).join(format!("{}_frames", stem))
        }
        TargetAction::Gif => {
            determine_output_path_with_naming(input_path, "gif", out_dir, opts.naming)
        }
        TargetAction::AudioToVideo => {
            determine_output_path_with_naming(input_path, "mp4", out_dir, opts.naming)
        }
        TargetAction::Convert(target_fmt) => {
            if ext == "pdf" && (target_fmt == "png" || target_fmt == "jpg" || target_fmt == "jpeg")
            {
                let stem = input_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("document");
                get_output_dir(input_path, out_dir).join(format!("{}_pages", stem))
            } else if target_fmt == "av1" {
                determine_suffixed_output_path(input_path, "av1", "mp4", out_dir)
            } else {
                determine_output_path_with_naming(input_path, &target_fmt, out_dir, opts.naming)
            }
        }
    };

    let exists = candidate.exists();
    let final_path = if !force && exists {
        next_free_path(&candidate, |p| p.exists())?
    } else {
        candidate
    };

    Ok((final_path, exists))
}

/// Recursively walks directories to collect files compatible with the target action.
pub fn expand_files_recursive(
    files: &[PathBuf],
    target_action: Option<&TargetAction>,
) -> Vec<PathBuf> {
    let mut collected = Vec::new();
    for path in files {
        if path.is_file() {
            collected.push(path.clone());
        } else if path.is_dir() {
            collect_dir_recursive(path, target_action, &mut collected, 0);
        }
    }
    collected.sort();
    collected.dedup();
    collected
}

const MAX_EXPAND_DEPTH: usize = 64;

fn collect_dir_recursive(
    dir: &Path,
    target_action: Option<&TargetAction>,
    out: &mut Vec<PathBuf>,
    depth: usize,
) {
    if depth >= MAX_EXPAND_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if let Some(name) = p.file_name().and_then(|s| s.to_str())
            && name.starts_with('.')
        {
            continue;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            collect_dir_recursive(&p, target_action, out, depth + 1);
        } else if ft.is_file() {
            let is_match = match target_action {
                Some(action) => is_input_supported_for_action(&p, action),
                None => {
                    let ext = p
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    is_image_ext(&ext)
                        || is_video_ext(&ext)
                        || is_audio_ext(&ext)
                        || matches!(ext.as_str(), "pdf" | "docx" | "udf")
                        || is_subtitle_ext(&ext)
                }
            };
            if is_match {
                out.push(p);
            }
        }
    }
}

pub fn run_imagemagick<I, S>(args: I) -> Result<()>
where
    I: IntoIterator<Item = S> + Clone,
    S: AsRef<std::ffi::OsStr>,
{
    let threads = crate::converter::ffmpeg_threads().to_string();
    let preferred_bin = if crate::deps::command_exists("magick") {
        "magick"
    } else if crate::deps::command_exists("convert") {
        "convert"
    } else {
        "magick"
    };

    let mut primary_cmd = Command::new(preferred_bin);
    primary_cmd
        .env("MAGICK_THREAD_LIMIT", &threads)
        .env("OMP_NUM_THREADS", &threads)
        .args(args.clone());
    let output = match crate::process::run_tracked_output(&mut primary_cmd) {
        Ok(out) => out,
        Err(err) => {
            if crate::process::is_cancelled_error(&err) {
                return Err(err);
            }
            if preferred_bin == "convert" {
                return Err(err).with_context(|| crate::i18n::t("err_magick_spawn"));
            }
            let mut convert_cmd = Command::new("convert");
            convert_cmd
                .env("MAGICK_THREAD_LIMIT", &threads)
                .env("OMP_NUM_THREADS", &threads)
                .args(args);
            crate::process::run_tracked_output(&mut convert_cmd)
                .with_context(|| crate::i18n::t("err_magick_spawn"))?
        }
    };

    if crate::process::is_job_cancelled() {
        return Err(crate::process::cancelled_error());
    }

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let trimmed_err = stderr.trim();
        if trimmed_err.contains("not authorized") || trimmed_err.contains("policy") {
            bail!(
                "{}\n{}",
                crate::i18n::t("err_magick_policy_pdf"),
                trimmed_err
            );
        }
        if !trimmed_err.is_empty() {
            bail!(
                "{}: {}",
                crate::i18n::t("err_imagemagick_failed"),
                trimmed_err
            );
        }
        bail!("{}", crate::i18n::t("err_imagemagick_failed"));
    }
    Ok(())
}

pub fn is_input_supported_for_action(input_path: &Path, action: &TargetAction) -> bool {
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match action {
        TargetAction::StripMetadata => {
            is_image_ext(&ext) || is_video_ext(&ext) || is_audio_ext(&ext)
        }
        TargetAction::Resize(_)
        | TargetAction::Rotate(_)
        | TargetAction::Flip(_)
        | TargetAction::DecodeQr => is_image_ext(&ext),
        TargetAction::Compress | TargetAction::Discord | TargetAction::TargetSize(_) => {
            is_image_ext(&ext) || is_video_ext(&ext) || ext == "pdf"
        }
        TargetAction::WebOpt => is_image_ext(&ext) || is_video_ext(&ext),
        TargetAction::ExtractAudio
        | TargetAction::Frames
        | TargetAction::Gif
        | TargetAction::RemoveAudio => is_video_ext(&ext),
        TargetAction::AudioToVideo | TargetAction::NormalizeAudio => is_audio_ext(&ext),
        TargetAction::SplitPdf | TargetAction::PdfPages(_) => ext == "pdf",
        TargetAction::Convert(target_fmt) => {
            let effective_fmt = if target_fmt == "jxl_lossless" {
                "jxl"
            } else {
                target_fmt.as_str()
            };
            (ext == "pdf" && matches!(effective_fmt, "png" | "jpg" | "jpeg"))
                || (ext == "udf" && matches!(effective_fmt, "html" | "txt" | "text" | "pdf"))
                || (ext == "docx" && matches!(effective_fmt, "html" | "txt" | "text" | "pdf"))
                || (is_image_ext(&ext)
                    && (effective_fmt == "pdf" || image::is_supported_image_target(effective_fmt)))
                || ((is_video_ext(&ext) || ext == "gif")
                    && video::is_supported_video_target(effective_fmt))
                || ((is_video_ext(&ext) || is_audio_ext(&ext))
                    && audio::is_supported_audio_target(effective_fmt))
                || (is_subtitle_ext(&ext) && is_supported_subtitle_target(effective_fmt))
        }
    }
}

pub fn convert_single(input_path: &Path, opts: &ConvertOptions) -> Result<PathBuf> {
    convert_single_with_progress(input_path, opts, |_, _| {})
}

pub fn convert_single_with_progress<F>(
    input_path: &Path,
    opts: &ConvertOptions,
    on_progress: F,
) -> Result<PathBuf>
where
    F: FnMut(i32, &str),
{
    match convert_single_outcome_with_progress(input_path, opts, on_progress)? {
        ConvertOutcome::Converted(path) => Ok(path),
        ConvertOutcome::Skipped(path, _) => Ok(path),
    }
}

fn is_comparable_action(action: &TargetAction) -> bool {
    matches!(
        action,
        TargetAction::Compress
            | TargetAction::WebOpt
            | TargetAction::Discord
            | TargetAction::TargetSize(_)
    )
}

#[derive(Debug)]
pub(crate) struct PreExistingSnapshotGuard {
    pub(crate) planned: PathBuf,
    pub(super) snap: PathBuf,
}

impl PreExistingSnapshotGuard {
    pub(super) fn capture(planned: PathBuf) -> Option<Self> {
        static SNAP_COUNTER: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let seq = SNAP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let snap = std::env::temp_dir().join(format!(
            ".konvert_preskip_{}_{}_{}.bak",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap_or(0),
            seq
        ));
        if std::fs::copy(&planned, &snap).is_ok() {
            Some(Self { planned, snap })
        } else {
            None
        }
    }

    fn restore(self) {
        if std::fs::rename(&self.snap, &self.planned).is_err() {
            let _ = std::fs::copy(&self.snap, &self.planned);
        }
    }
}

impl Drop for PreExistingSnapshotGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.snap);
    }
}

fn is_restorable_in_place_action(
    action: &TargetAction,
    input_path: &Path,
    output_path: &Path,
) -> bool {
    if matches!(
        action,
        TargetAction::Compress
            | TargetAction::WebOpt
            | TargetAction::Discord
            | TargetAction::TargetSize(_)
            | TargetAction::StripMetadata
            | TargetAction::Resize(_)
            | TargetAction::Rotate(_)
            | TargetAction::Flip(_)
            | TargetAction::NormalizeAudio
            | TargetAction::RemoveAudio
    ) {
        return true;
    }
    if matches!(action, TargetAction::Convert(_)) {
        let same_ext = input_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|in_e| {
                output_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|out_e| in_e.eq_ignore_ascii_case(out_e))
            });
        let has_konvert_suffix = output_path
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|stem| stem.ends_with("_konvert"));
        return same_ext && has_konvert_suffix;
    }
    false
}

pub fn finalize_larger_convert_keep(mut candidate: LargerConvertCandidate) -> PathBuf {
    drop(candidate.pre_existing_snapshot.take());
    let mut output_path = candidate.output_path;
    if candidate.delete_original && !paths_refer_to_same_target(&candidate.input_path, &output_path)
    {
        match trash_original_after_success(&candidate.input_path, &output_path) {
            Ok(()) => {
                if !candidate.input_path.exists() && candidate.is_restorable_in_place {
                    output_path = restore_clean_name_after_trash(
                        &candidate.input_path,
                        &output_path,
                        candidate.custom_output_dir.as_deref(),
                        candidate.naming,
                    );
                }
            }
            Err(err) => {
                crate::logger::warn(&format!(
                    "Could not move original '{}' to Trash (kept intact): {:#}",
                    candidate.input_path.display(),
                    err
                ));
            }
        }
    }
    output_path
}

pub fn finalize_larger_convert_skip(
    mut candidate: LargerConvertCandidate,
) -> (PathBuf, SkipReason) {
    if let Some(guard) = candidate.pre_existing_snapshot.take()
        && paths_refer_to_same_target(&guard.planned, &candidate.output_path)
    {
        guard.restore();
    } else {
        let _ = std::fs::remove_file(&candidate.output_path);
    }
    (
        candidate.input_path,
        SkipReason::LargerThanInput {
            orig_bytes: candidate.orig_bytes,
            out_bytes: candidate.out_bytes,
        },
    )
}

pub fn convert_single_outcome_with_progress<F>(
    input_path: &Path,
    opts: &ConvertOptions,
    on_progress: F,
) -> Result<ConvertOutcome>
where
    F: FnMut(i32, &str),
{
    match convert_single_for_dispatch(input_path, opts, false, on_progress)? {
        DispatchConvertOutcome::Converted(path) => Ok(ConvertOutcome::Converted(path)),
        DispatchConvertOutcome::Skipped(path, reason) => Ok(ConvertOutcome::Skipped(path, reason)),
        DispatchConvertOutcome::NeedsLargerDecision(candidate) => Ok(ConvertOutcome::Converted(
            finalize_larger_convert_keep(candidate),
        )),
    }
}

pub fn convert_single_for_dispatch<F>(
    input_path: &Path,
    opts: &ConvertOptions,
    defer_ask: bool,
    mut on_progress: F,
) -> Result<DispatchConvertOutcome>
where
    F: FnMut(i32, &str),
{
    let policy = opts.output_policy();
    crate::process::wait_if_paused_or_cancelled()?;

    let sanitized_input = sanitize_cli_path(input_path);
    let input_path = &sanitized_input;

    if !input_path.exists() {
        bail!(
            "{}: {}",
            crate::i18n::t("err_input_not_found"),
            input_path.display()
        );
    }

    if opts.skip_same_ext && should_skip_same_ext(input_path, &opts.target) {
        return Ok(DispatchConvertOutcome::Skipped(
            input_path.to_path_buf(),
            SkipReason::SameExtension,
        ));
    }

    let (action, jxl_lossless_target) = parse_action_and_jxl_lossless(&opts.target)?;
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let out_dir = opts.custom_output_dir.as_deref();
    let orig_bytes = std::fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
    let strip_meta = opts.auto_strip_metadata;

    // Protect pre-existing targets from being overwritten if `--force` and `--skip-if-larger` are both active.
    let may_skip_larger = opts.skip_if_larger
        && (is_comparable_action(&action)
            || (matches!(action, TargetAction::Convert(_))
                && !opts.larger_convert_policy.eq_ignore_ascii_case("keep")));
    let mut pre_existing_snapshot: Option<PreExistingSnapshotGuard> =
        if may_skip_larger && opts.force {
            if let Ok((planned, true)) = plan_output_path(input_path, opts, true)
                && planned.is_file()
                && !paths_refer_to_same_target(input_path, &planned)
            {
                PreExistingSnapshotGuard::capture(planned)
            } else {
                None
            }
        } else {
            None
        };

    let result = match action {
        TargetAction::StripMetadata => {
            if is_image_ext(&ext) {
                image::strip_metadata_with_policy(input_path, out_dir, policy)
            } else if is_video_ext(&ext) {
                video::strip_video_metadata_with_policy(input_path, out_dir, policy)
            } else if is_audio_ext(&ext) {
                audio::strip_audio_metadata_with_policy(input_path, out_dir, policy)
            } else {
                bail!("{}: .{}", crate::i18n::t("err_unsupported_strip_meta"), ext)
            }
        }
        TargetAction::Resize(ref spec) => {
            if is_image_ext(&ext) {
                image::resize_image_with_policy_and_strip(
                    input_path, spec, out_dir, policy, strip_meta,
                )
            } else {
                bail!("{}: .{}", crate::i18n::t("err_unsupported_resize"), ext)
            }
        }
        TargetAction::Rotate(angle) => {
            if is_image_ext(&ext) {
                image::rotate_image_with_policy_and_strip(
                    input_path, angle, out_dir, policy, strip_meta,
                )
            } else {
                bail!("{}: .{}", crate::i18n::t("err_unsupported_rotate"), ext)
            }
        }
        TargetAction::Flip(axis) => {
            if is_image_ext(&ext) {
                image::flip_image_with_policy_and_strip(
                    input_path, axis, out_dir, policy, strip_meta,
                )
            } else {
                bail!("{}: .{}", crate::i18n::t("err_unsupported_flip"), ext)
            }
        }
        TargetAction::SplitPdf => {
            if ext == "pdf" {
                document::split_pdf_pages_with_policy(input_path, out_dir, policy)
            } else {
                bail!("{}: .{}", crate::i18n::t("err_unsupported_split_pdf"), ext)
            }
        }
        TargetAction::PdfPages(ref spec) => {
            if ext == "pdf" {
                document::reorder_pdf_pages_with_policy(input_path, spec, out_dir, policy)
            } else {
                bail!("{}: .{}", crate::i18n::t("err_unsupported_pdf_pages"), ext)
            }
        }
        TargetAction::DecodeQr => {
            if is_image_ext(&ext) {
                image::decode_qr_image(input_path).map(|_| input_path.to_path_buf())
            } else {
                bail!("{}: .{}", crate::i18n::t("err_unsupported_decode_qr"), ext)
            }
        }
        TargetAction::NormalizeAudio => {
            if is_audio_ext(&ext) {
                audio::normalize_audio_with_policy_and_strip(
                    input_path, out_dir, policy, strip_meta,
                )
            } else {
                bail!(
                    "{}: .{}",
                    crate::i18n::t("err_unsupported_normalize_audio"),
                    ext
                )
            }
        }
        TargetAction::RemoveAudio => {
            if is_video_ext(&ext) {
                video::remove_audio_with_policy_and_strip(input_path, out_dir, policy, strip_meta)
            } else {
                bail!(
                    "{}: .{}",
                    crate::i18n::t("err_unsupported_remove_audio"),
                    ext
                )
            }
        }
        TargetAction::Compress => {
            if is_video_ext(&ext) {
                video::compress_video_with_progress_policy_and_strip(
                    input_path,
                    out_dir,
                    opts.hwaccel.as_deref(),
                    policy,
                    strip_meta,
                    Some(&mut on_progress),
                )
            } else if is_image_ext(&ext) {
                image::compress_image_with_policy(input_path, opts.quality, out_dir, policy)
            } else if ext == "pdf" {
                document::compress_pdf_with_options_and_policy(
                    input_path,
                    out_dir,
                    opts.skip_if_larger,
                    policy,
                )
            } else {
                bail!(
                    "{}: .{}",
                    crate::i18n::t("err_unsupported_compression"),
                    ext
                )
            }
        }
        TargetAction::Discord => {
            let target_bytes = resolve_discord_target_bytes(&opts.discord_target_size)?;
            if is_video_ext(&ext) {
                video::compress_video_to_target_with_progress_and_policy(
                    input_path,
                    target_bytes,
                    true,
                    Some("discord"),
                    strip_meta,
                    out_dir,
                    opts.hwaccel.as_deref(),
                    policy,
                    Some(&mut on_progress),
                )
            } else if is_image_ext(&ext) {
                image::compress_image_to_size_with_suffix_and_policy(
                    input_path,
                    target_bytes,
                    out_dir,
                    Some("discord"),
                    policy,
                )
            } else if ext == "pdf" {
                document::compress_pdf_to_size_with_policy(
                    input_path,
                    target_bytes,
                    out_dir,
                    policy,
                )
            } else {
                bail!(
                    "{}: .{}",
                    crate::i18n::t("err_unsupported_compression"),
                    ext
                )
            }
        }
        TargetAction::TargetSize(target_bytes) => {
            if is_video_ext(&ext) {
                video::compress_video_to_target_with_progress_and_policy(
                    input_path,
                    target_bytes,
                    false,
                    None,
                    strip_meta,
                    out_dir,
                    opts.hwaccel.as_deref(),
                    policy,
                    Some(&mut on_progress),
                )
            } else if is_image_ext(&ext) {
                image::compress_image_to_size_with_policy(input_path, target_bytes, out_dir, policy)
            } else if ext == "pdf" {
                document::compress_pdf_to_size_with_policy(
                    input_path,
                    target_bytes,
                    out_dir,
                    policy,
                )
            } else {
                bail!(
                    "{}: .{}",
                    crate::i18n::t("err_unsupported_compression"),
                    ext
                )
            }
        }
        TargetAction::WebOpt => {
            if is_video_ext(&ext) {
                video::web_optimize_video_with_policy_and_strip(
                    input_path, out_dir, policy, strip_meta,
                )
            } else if is_image_ext(&ext) {
                image::web_optimize_image_with_policy(input_path, out_dir, policy)
            } else {
                bail!("{}: .{}", crate::i18n::t("err_unsupported_web_opt"), ext)
            }
        }
        TargetAction::ExtractAudio => {
            if is_video_ext(&ext) {
                video::extract_audio_with_policy_and_strip(input_path, out_dir, policy, strip_meta)
            } else {
                bail!(
                    "{}: .{}",
                    crate::i18n::t("err_unsupported_audio_extract"),
                    ext
                )
            }
        }
        TargetAction::Frames => {
            if is_video_ext(&ext) {
                video::extract_frames_with_policy(input_path, out_dir, policy)
            } else {
                bail!(
                    "{}: .{}",
                    crate::i18n::t("err_unsupported_frame_extract"),
                    ext
                )
            }
        }
        TargetAction::Gif => {
            if is_video_ext(&ext) {
                video::convert_to_gif_with_progress_policy_and_strip(
                    input_path,
                    out_dir,
                    opts.gif_duration,
                    opts.gif_fps,
                    policy,
                    strip_meta,
                    Some(&mut on_progress),
                )
            } else {
                bail!(
                    "{}: .{}",
                    crate::i18n::t("err_unsupported_gif_convert"),
                    ext
                )
            }
        }
        TargetAction::AudioToVideo => {
            if is_audio_ext(&ext) {
                audio::convert_audio_to_video_with_policy_and_strip(
                    input_path, out_dir, policy, strip_meta,
                )
            } else {
                bail!(
                    "{}: .{}",
                    crate::i18n::t("err_unsupported_audio_to_video"),
                    ext
                )
            }
        }
        TargetAction::Convert(ref target_fmt) => {
            if ext == "pdf" && (target_fmt == "png" || target_fmt == "jpg" || target_fmt == "jpeg")
            {
                document::convert_pdf_to_images_with_policy(
                    input_path,
                    target_fmt,
                    opts.dpi.unwrap_or(300),
                    opts.max_pages,
                    out_dir,
                    policy,
                )
            } else if ext == "udf" {
                document::convert_udf_with_policy(input_path, target_fmt, out_dir, policy)
            } else if ext == "docx" {
                document::convert_docx_with_policy(input_path, target_fmt, out_dir, policy)
            } else if is_subtitle_ext(&ext) && is_supported_subtitle_target(target_fmt) {
                document::convert_subtitle_with_policy(input_path, target_fmt, out_dir, policy)
            } else if is_image_ext(&ext) && target_fmt == "pdf" {
                image::image_to_pdf_with_policy_and_strip(input_path, out_dir, policy, strip_meta)
            } else if is_image_ext(&ext) && image::is_supported_image_target(target_fmt) {
                image::convert_image_with_policy_and_strip(
                    input_path,
                    target_fmt,
                    opts.quality,
                    opts.image_lossless || jxl_lossless_target,
                    out_dir,
                    policy,
                    strip_meta,
                )
            } else if (is_video_ext(&ext) || ext == "gif")
                && video::is_supported_video_target(target_fmt)
            {
                video::convert_video_with_progress_policy_and_strip(
                    input_path,
                    target_fmt,
                    opts.crf,
                    opts.preset.as_deref(),
                    opts.video_lossless,
                    opts.hwaccel.as_deref(),
                    out_dir,
                    policy,
                    strip_meta,
                    Some(&mut on_progress),
                )
            } else if is_video_ext(&ext) && audio::is_supported_audio_target(target_fmt) {
                // Extract audio directly from video (e.g. `-t mp3 video.mp4`).
                audio::convert_audio_with_policy_and_strip(
                    input_path,
                    target_fmt,
                    opts.bitrate.as_deref(),
                    out_dir,
                    policy,
                    strip_meta,
                )
            } else if is_audio_ext(&ext) && audio::is_supported_audio_target(target_fmt) {
                audio::convert_audio_with_policy_and_strip(
                    input_path,
                    target_fmt,
                    opts.bitrate.as_deref(),
                    out_dir,
                    policy,
                    strip_meta,
                )
            } else {
                bail!(
                    "{}: .{} -> .{}",
                    crate::i18n::t("err_unsupported_conversion"),
                    ext,
                    target_fmt
                )
            }
        }
    };

    let mut output_path = match result {
        Ok(p) => p,
        Err(err) => {
            // Converters write via atomic staging (PendingOutput / write_file_atomic) and never
            // overwrite `planned` on error, so dropping `pre_existing_snapshot` cleans up the
            // temp file without risking clobbering a sibling worker's output.
            drop(pre_existing_snapshot);
            if let Some(larger) = err.downcast_ref::<document::LargerThanInputError>() {
                return Ok(DispatchConvertOutcome::Skipped(
                    input_path.to_path_buf(),
                    SkipReason::LargerThanInput {
                        orig_bytes: larger.orig_bytes,
                        out_bytes: larger.out_bytes,
                    },
                ));
            }
            return Err(err);
        }
    };

    if opts.skip_if_larger
        && orig_bytes > 0
        && !output_path.is_dir()
        && !paths_refer_to_same_target(input_path, &output_path)
    {
        let out_bytes = std::fs::metadata(&output_path)
            .map(|m| m.len())
            .unwrap_or(0);
        if out_bytes >= orig_bytes {
            if is_comparable_action(&action) {
                if let Some(guard) = pre_existing_snapshot.take()
                    && paths_refer_to_same_target(&guard.planned, &output_path)
                {
                    guard.restore();
                } else {
                    let _ = std::fs::remove_file(&output_path);
                }
                return Ok(DispatchConvertOutcome::Skipped(
                    input_path.to_path_buf(),
                    SkipReason::LargerThanInput {
                        orig_bytes,
                        out_bytes,
                    },
                ));
            } else if matches!(action, TargetAction::Convert(_)) {
                let policy_str = opts.larger_convert_policy.trim().to_ascii_lowercase();
                if policy_str == "skip" {
                    if let Some(guard) = pre_existing_snapshot.take()
                        && paths_refer_to_same_target(&guard.planned, &output_path)
                    {
                        guard.restore();
                    } else {
                        let _ = std::fs::remove_file(&output_path);
                    }
                    return Ok(DispatchConvertOutcome::Skipped(
                        input_path.to_path_buf(),
                        SkipReason::LargerThanInput {
                            orig_bytes,
                            out_bytes,
                        },
                    ));
                } else if policy_str == "ask" && defer_ask {
                    let restorable =
                        is_restorable_in_place_action(&action, input_path, &output_path);
                    return Ok(DispatchConvertOutcome::NeedsLargerDecision(
                        LargerConvertCandidate {
                            input_path: input_path.to_path_buf(),
                            output_path,
                            orig_bytes,
                            out_bytes,
                            is_restorable_in_place: restorable,
                            custom_output_dir: opts.custom_output_dir.clone(),
                            naming: opts.naming,
                            delete_original: opts.delete_original,
                            pre_existing_snapshot: pre_existing_snapshot.take(),
                        },
                    ));
                }
            }
        }
    }

    drop(pre_existing_snapshot);

    if opts.delete_original
        && !matches!(action, TargetAction::DecodeQr)
        && !paths_refer_to_same_target(input_path, &output_path)
    {
        match trash_original_after_success(input_path, &output_path) {
            Ok(()) => {
                if !input_path.exists()
                    && is_restorable_in_place_action(&action, input_path, &output_path)
                {
                    output_path = restore_clean_name_after_trash(
                        input_path,
                        &output_path,
                        out_dir,
                        opts.naming,
                    );
                }
            }
            Err(err) => {
                crate::logger::warn(&format!(
                    "Could not move original '{}' to Trash (kept intact): {:#}",
                    input_path.display(),
                    err
                ));
            }
        }
    }

    Ok(DispatchConvertOutcome::Converted(output_path))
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
    image::merge_images_to_pdf_with_policy(images, custom_output_dir, policy)
}

pub fn convert_batch_with_progress<F>(
    files: &[PathBuf],
    opts: &ConvertOptions,
    progress_callback: F,
) -> BatchResult
where
    F: FnMut(usize, usize, &Path, i32) + Send,
{
    let res = convert_batch_for_dispatch(files, opts, false, progress_callback);
    let mut succeeded = res.succeeded;
    let mut succeeded_inputs = res.succeeded_inputs;
    for candidate in res.larger_candidates {
        succeeded_inputs.push(candidate.input_path.clone());
        succeeded.push(finalize_larger_convert_keep(candidate));
    }
    BatchResult {
        succeeded,
        succeeded_inputs,
        skipped: res.skipped,
        skipped_details: res.skipped_details,
        failed: res.failed,
        cancelled: res.cancelled,
    }
}

pub fn convert_batch_for_dispatch<F>(
    files: &[PathBuf],
    opts: &ConvertOptions,
    defer_ask: bool,
    progress_callback: F,
) -> DispatchBatchResult
where
    F: FnMut(usize, usize, &Path, i32) + Send,
{
    let total = files.len();
    if total == 0 {
        return DispatchBatchResult {
            succeeded: Vec::new(),
            succeeded_inputs: Vec::new(),
            skipped: Vec::new(),
            skipped_details: Vec::new(),
            larger_candidates: Vec::new(),
            failed: Vec::new(),
            cancelled: false,
        };
    }

    reset_claimed_outputs();
    let progress_state = Mutex::new((0usize, progress_callback));
    let jobs = opts.jobs.max(1);
    set_job_count(jobs);

    enum BatchItem {
        Succeeded(PathBuf, PathBuf),
        Skipped(PathBuf, SkipReason),
        NeedsLargerDecision(LargerConvertCandidate),
        Failed(PathBuf, String),
        Cancelled,
    }

    let run_par = || {
        files
            .par_iter()
            .map(|file| {
                if crate::process::wait_if_paused_or_cancelled().is_err() {
                    return BatchItem::Cancelled;
                }

                if opts.skip_same_ext && should_skip_same_ext(file, &opts.target) {
                    if let Ok(mut lock) = progress_state.lock() {
                        lock.0 += 1;
                        let curr = lock.0;
                        let percent = ((curr as f32 / total as f32) * 100.0) as i32;
                        (lock.1)(curr, total, file, percent);
                    }
                    return BatchItem::Skipped(file.clone(), SkipReason::SameExtension);
                }

                let res = convert_single_for_dispatch(file, opts, defer_ask, |_, _| {});

                match res {
                    Ok(DispatchConvertOutcome::Converted(p)) => {
                        if let Ok(mut lock) = progress_state.lock() {
                            lock.0 += 1;
                            let curr = lock.0;
                            let percent = ((curr as f32 / total as f32) * 100.0) as i32;
                            (lock.1)(curr, total, file, percent);
                        }
                        BatchItem::Succeeded(file.clone(), p)
                    }
                    Ok(DispatchConvertOutcome::Skipped(_, reason)) => {
                        if let Ok(mut lock) = progress_state.lock() {
                            lock.0 += 1;
                            let curr = lock.0;
                            let percent = ((curr as f32 / total as f32) * 100.0) as i32;
                            (lock.1)(curr, total, file, percent);
                        }
                        BatchItem::Skipped(file.clone(), reason)
                    }
                    Ok(DispatchConvertOutcome::NeedsLargerDecision(candidate)) => {
                        if let Ok(mut lock) = progress_state.lock() {
                            lock.0 += 1;
                            let curr = lock.0;
                            let percent = ((curr as f32 / total as f32) * 100.0) as i32;
                            (lock.1)(curr, total, file, percent);
                        }
                        BatchItem::NeedsLargerDecision(candidate)
                    }
                    Err(e) if crate::process::is_cancelled_error(&e) => BatchItem::Cancelled,
                    Err(e) => {
                        if let Ok(mut lock) = progress_state.lock() {
                            lock.0 += 1;
                            let curr = lock.0;
                            let percent = ((curr as f32 / total as f32) * 100.0) as i32;
                            (lock.1)(curr, total, file, percent);
                        }
                        BatchItem::Failed(file.clone(), format!("{:#}", e))
                    }
                }
            })
            .collect::<Vec<BatchItem>>()
    };

    let results = match rayon::ThreadPoolBuilder::new().num_threads(jobs).build() {
        Ok(pool) => pool.install(run_par),
        Err(_) => run_par(),
    };

    let mut succeeded = Vec::with_capacity(total);
    let mut succeeded_inputs = Vec::with_capacity(total);
    let mut skipped = Vec::new();
    let mut skipped_details = Vec::new();
    let mut larger_candidates = Vec::new();
    let mut failed = Vec::new();
    let mut any_cancelled = crate::process::is_job_cancelled();

    for r in results {
        match r {
            BatchItem::Succeeded(inp, out) => {
                succeeded_inputs.push(inp);
                succeeded.push(out);
            }
            BatchItem::Skipped(f, reason) => {
                skipped.push(f.clone());
                skipped_details.push((f, reason));
            }
            BatchItem::NeedsLargerDecision(candidate) => larger_candidates.push(candidate),
            BatchItem::Failed(f, err) => failed.push((f, err)),
            BatchItem::Cancelled => any_cancelled = true,
        }
    }

    DispatchBatchResult {
        succeeded,
        succeeded_inputs,
        skipped,
        skipped_details,
        larger_candidates,
        failed,
        cancelled: any_cancelled,
    }
}
