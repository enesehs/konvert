pub mod audio;
pub mod detect;
pub mod document;
pub mod image;
pub mod paths;
pub mod video;

pub use detect::*;
pub use paths::*;

use anyhow::{Context, Result, bail};
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

fn parse_action_and_jxl_lossless(target: &str) -> Result<(TargetAction, bool)> {
    let action = TargetAction::parse(target)?;
    match action {
        TargetAction::Convert(ref fmt) if fmt == "jxl_lossless" => {
            Ok((TargetAction::Convert("jxl".to_string()), true))
        }
        other => Ok((other, false)),
    }
}

/// Dönüşüm öncesinde bir girdi dosyasının hedef yolunu ve çakışma durumunu hesaplar.
/// `(tahmini_yol, cakisma_var_mi)` ikilisi döndürür.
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
        next_free_path(&candidate, |p| p.exists())
    } else {
        candidate
    };

    Ok((final_path, exists))
}

/// Klasörleri özyinelemeli (recursive) tarayarak hedef eylemle uyumlu dosyaları toplar.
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
    let mut magick_cmd = Command::new("magick");
    magick_cmd.args(args.clone());
    let output = match crate::process::run_tracked_output(&mut magick_cmd) {
        Ok(out) => out,
        Err(err) => {
            if crate::process::is_cancelled_error(&err) {
                return Err(err);
            }
            let mut convert_cmd = Command::new("convert");
            convert_cmd.args(args);
            crate::process::run_tracked_output(&mut convert_cmd)
                .with_context(|| "ImageMagick (magick veya convert) çalıştırılamadı")?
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
                "ImageMagick güvenlik politikası (policy.xml) engeline takıldı.\n\
                 Çözüm: /etc/ImageMagick-*/policy.xml dosyasındaki PDF kuralını düzenleyin ('<policy domain=\"coder\" rights=\"read|write\" pattern=\"PDF\" />') veya Ghostscript kullanın.\n\
                 Detay: {}",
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

pub struct BatchResult {
    pub succeeded: Vec<PathBuf>,
    pub succeeded_inputs: Vec<PathBuf>,
    pub skipped: Vec<PathBuf>,
    pub skipped_details: Vec<(PathBuf, SkipReason)>,
    pub failed: Vec<(PathBuf, String)>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    SameExtension,
    LargerThanInput { orig_bytes: u64, out_bytes: u64 },
    UnsupportedInMixedBatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConvertOutcome {
    Converted(PathBuf),
    Skipped(PathBuf, SkipReason),
}

#[derive(Clone)]
pub struct ConvertOptions {
    pub target: String,
    pub quality: Option<u8>,
    /// Lossless mode for image paths (`config.image.lossless` or `-l`).
    pub image_lossless: bool,
    /// Lossless mode for video encoding (`config.video.lossless` or `-l`).
    pub video_lossless: bool,
    /// Maximum concurrent files in batch mode.
    pub jobs: usize,
    /// GIF duration in seconds (0 = full video).
    pub gif_duration: f64,
    /// GIF frame rate.
    pub gif_fps: u32,
    /// Max PDF pages to render to images (0 = unlimited).
    pub max_pages: u32,
    pub crf: Option<u8>,
    pub preset: Option<String>,
    pub bitrate: Option<String>,
    pub dpi: Option<u32>,
    pub custom_output_dir: Option<PathBuf>,
    pub hwaccel: Option<String>,
    pub force: bool,
    pub backup: bool,
    pub naming: NamingMode,
    /// Move original input file to Trash after a verified successful conversion.
    pub delete_original: bool,
    /// Skip input files whose extension already matches the target format.
    pub skip_same_ext: bool,
    /// Skip and discard outputs that are larger than or equal to the input file.
    pub skip_if_larger: bool,
}

impl ConvertOptions {
    pub fn output_policy(&self) -> OutputPolicy {
        OutputPolicy {
            force: self.force,
            backup: self.backup,
            naming: self.naming,
        }
    }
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
        TargetAction::Compress | TargetAction::TargetSize(_) => {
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
        TargetAction::Compress | TargetAction::WebOpt | TargetAction::TargetSize(_)
    )
}

fn is_comparable_single_output(action: &TargetAction, output_path: &Path) -> bool {
    is_comparable_action(action) && !output_path.is_dir()
}

struct PreExistingSnapshotGuard {
    planned: PathBuf,
    snap: PathBuf,
}

impl PreExistingSnapshotGuard {
    fn capture(planned: PathBuf) -> Option<Self> {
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

pub fn convert_single_outcome_with_progress<F>(
    input_path: &Path,
    opts: &ConvertOptions,
    mut on_progress: F,
) -> Result<ConvertOutcome>
where
    F: FnMut(i32, &str),
{
    let _policy_guard = enter_output_policy(opts.output_policy());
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
        return Ok(ConvertOutcome::Skipped(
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

    // Protect pre-existing targets from being overwritten if `--force` and `--skip-if-larger` are both active.
    let mut pre_existing_snapshot: Option<PreExistingSnapshotGuard> =
        if opts.skip_if_larger && opts.force && is_comparable_action(&action) {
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
                image::strip_metadata(input_path, out_dir)
            } else if is_video_ext(&ext) {
                video::strip_video_metadata(input_path, out_dir)
            } else if is_audio_ext(&ext) {
                audio::strip_audio_metadata(input_path, out_dir)
            } else {
                bail!("{}: .{}", crate::i18n::t("err_unsupported_strip_meta"), ext)
            }
        }
        TargetAction::Resize(ref spec) => {
            if is_image_ext(&ext) {
                image::resize_image(input_path, spec, out_dir)
            } else {
                bail!("{}: .{}", crate::i18n::t("err_unsupported_resize"), ext)
            }
        }
        TargetAction::Rotate(angle) => {
            if is_image_ext(&ext) {
                image::rotate_image(input_path, angle, out_dir)
            } else {
                bail!("Rotation is only supported for image files: .{}", ext)
            }
        }
        TargetAction::Flip(axis) => {
            if is_image_ext(&ext) {
                image::flip_image(input_path, axis, out_dir)
            } else {
                bail!("Flipping is only supported for image files: .{}", ext)
            }
        }
        TargetAction::SplitPdf => {
            if ext == "pdf" {
                document::split_pdf_pages(input_path, out_dir)
            } else {
                bail!("PDF split requires a .pdf file: .{}", ext)
            }
        }
        TargetAction::PdfPages(ref spec) => {
            if ext == "pdf" {
                document::reorder_pdf_pages(input_path, spec, out_dir)
            } else {
                bail!("PDF page selection requires a .pdf file: .{}", ext)
            }
        }
        TargetAction::DecodeQr => {
            if is_image_ext(&ext) {
                image::decode_qr_image(input_path).map(|_| input_path.to_path_buf())
            } else {
                bail!("QR decoding requires an image file: .{}", ext)
            }
        }
        TargetAction::NormalizeAudio => {
            if is_audio_ext(&ext) {
                audio::normalize_audio(input_path, out_dir)
            } else {
                bail!(
                    "Audio loudness normalization requires an audio file: .{}",
                    ext
                )
            }
        }
        TargetAction::RemoveAudio => {
            if is_video_ext(&ext) {
                video::remove_audio(input_path, out_dir)
            } else {
                bail!("Removing audio requires a video file: .{}", ext)
            }
        }
        TargetAction::Compress => {
            if is_video_ext(&ext) {
                video::compress_video_with_progress(
                    input_path,
                    out_dir,
                    opts.hwaccel.as_deref(),
                    Some(&mut on_progress),
                )
            } else if is_image_ext(&ext) {
                image::compress_image(input_path, opts.quality, out_dir)
            } else if ext == "pdf" {
                document::compress_pdf_with_options(input_path, out_dir, opts.skip_if_larger)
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
                video::compress_video_to_size_with_progress(
                    input_path,
                    target_bytes,
                    out_dir,
                    opts.hwaccel.as_deref(),
                    Some(&mut on_progress),
                )
            } else if is_image_ext(&ext) {
                image::compress_image_to_size(input_path, target_bytes, out_dir)
            } else if ext == "pdf" {
                document::compress_pdf_to_size(input_path, target_bytes, out_dir)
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
                video::web_optimize_video(input_path, out_dir)
            } else if is_image_ext(&ext) {
                image::web_optimize_image(input_path, out_dir)
            } else {
                bail!("{}: .{}", crate::i18n::t("err_unsupported_web_opt"), ext)
            }
        }
        TargetAction::ExtractAudio => {
            if is_video_ext(&ext) {
                video::extract_audio(input_path, out_dir)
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
                video::extract_frames(input_path, out_dir)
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
                video::convert_to_gif_with_progress(
                    input_path,
                    out_dir,
                    opts.gif_duration,
                    opts.gif_fps,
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
                audio::convert_audio_to_video(input_path, out_dir)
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
                document::convert_pdf_to_images(
                    input_path,
                    target_fmt,
                    opts.dpi.unwrap_or(300),
                    opts.max_pages,
                    out_dir,
                )
            } else if ext == "udf" {
                document::convert_udf(input_path, target_fmt, out_dir)
            } else if ext == "docx" {
                document::convert_docx(input_path, target_fmt, out_dir)
            } else if is_subtitle_ext(&ext) && is_supported_subtitle_target(target_fmt) {
                document::convert_subtitle(input_path, target_fmt, out_dir)
            } else if is_image_ext(&ext) && target_fmt == "pdf" {
                image::image_to_pdf(input_path, out_dir)
            } else if is_image_ext(&ext) && image::is_supported_image_target(target_fmt) {
                image::convert_image(
                    input_path,
                    target_fmt,
                    opts.quality,
                    opts.image_lossless || jxl_lossless_target,
                    out_dir,
                )
            } else if (is_video_ext(&ext) || ext == "gif")
                && video::is_supported_video_target(target_fmt)
            {
                video::convert_video_with_progress(
                    input_path,
                    target_fmt,
                    opts.crf,
                    opts.preset.as_deref(),
                    opts.video_lossless,
                    opts.hwaccel.as_deref(),
                    out_dir,
                    Some(&mut on_progress),
                )
            } else if is_video_ext(&ext) && audio::is_supported_audio_target(target_fmt) {
                // Videodan doğrudan ses çıkarma (ör. `-t mp3 video.mp4`).
                audio::convert_audio(input_path, target_fmt, opts.bitrate.as_deref(), out_dir)
            } else if is_audio_ext(&ext) && audio::is_supported_audio_target(target_fmt) {
                audio::convert_audio(input_path, target_fmt, opts.bitrate.as_deref(), out_dir)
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
                return Ok(ConvertOutcome::Skipped(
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
        && is_comparable_single_output(&action, &output_path)
        && !paths_refer_to_same_target(input_path, &output_path)
    {
        let out_bytes = std::fs::metadata(&output_path)
            .map(|m| m.len())
            .unwrap_or(0);
        if out_bytes >= orig_bytes {
            if let Some(guard) = pre_existing_snapshot.take()
                && paths_refer_to_same_target(&guard.planned, &output_path)
            {
                guard.restore();
            } else {
                let _ = std::fs::remove_file(&output_path);
            }
            return Ok(ConvertOutcome::Skipped(
                input_path.to_path_buf(),
                SkipReason::LargerThanInput {
                    orig_bytes,
                    out_bytes,
                },
            ));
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

    Ok(ConvertOutcome::Converted(output_path))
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
    let _policy_guard = enter_output_policy(policy);
    image::merge_images_to_pdf(images, custom_output_dir)
}

pub fn convert_batch_with_progress<F>(
    files: &[PathBuf],
    opts: &ConvertOptions,
    progress_callback: F,
) -> BatchResult
where
    F: FnMut(usize, usize, &Path, i32) + Send,
{
    let total = files.len();
    if total == 0 {
        return BatchResult {
            succeeded: Vec::new(),
            succeeded_inputs: Vec::new(),
            skipped: Vec::new(),
            skipped_details: Vec::new(),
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

                let res = convert_single_outcome_with_progress(file, opts, |_, _| {});

                match res {
                    Ok(ConvertOutcome::Converted(p)) => {
                        if let Ok(mut lock) = progress_state.lock() {
                            lock.0 += 1;
                            let curr = lock.0;
                            let percent = ((curr as f32 / total as f32) * 100.0) as i32;
                            (lock.1)(curr, total, file, percent);
                        }
                        BatchItem::Succeeded(file.clone(), p)
                    }
                    Ok(ConvertOutcome::Skipped(_, reason)) => {
                        if let Ok(mut lock) = progress_state.lock() {
                            lock.0 += 1;
                            let curr = lock.0;
                            let percent = ((curr as f32 / total as f32) * 100.0) as i32;
                            (lock.1)(curr, total, file, percent);
                        }
                        BatchItem::Skipped(file.clone(), reason)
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
            BatchItem::Failed(f, err) => failed.push((f, err)),
            BatchItem::Cancelled => any_cancelled = true,
        }
    }

    BatchResult {
        succeeded,
        succeeded_inputs,
        skipped,
        skipped_details,
        failed,
        cancelled: any_cancelled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_is_image_ext() {
        assert!(is_image_ext("png"));
        assert!(is_image_ext("PNG"));
        assert!(is_image_ext("jpg"));
        assert!(is_image_ext("JPG"));
        assert!(is_image_ext("webp"));
        assert!(is_image_ext("avif"));
        assert!(is_image_ext("jxl"));
        assert!(is_image_ext("heic"));
        assert!(is_image_ext("heif"));
        assert!(is_image_ext("bmp"));
        assert!(is_image_ext("ico"));
        assert!(is_image_ext("svg"));
        assert!(is_image_ext("gif"));
        assert!(is_image_ext("GIF"));
        assert!(!is_image_ext("mp4"));
        assert!(!is_image_ext("pdf"));
    }

    #[test]
    fn test_is_video_ext() {
        assert!(is_video_ext("mp4"));
        assert!(is_video_ext("MP4"));
        assert!(is_video_ext("mkv"));
        assert!(is_video_ext("webm"));
        assert!(is_video_ext("ts"));
        assert!(!is_video_ext("png"));
        assert!(!is_video_ext("mp3"));
    }

    #[test]
    fn test_is_audio_ext() {
        assert!(is_audio_ext("mp3"));
        assert!(is_audio_ext("MP3"));
        assert!(is_audio_ext("flac"));
        assert!(is_audio_ext("wav"));
        assert!(!is_audio_ext("mp4"));
        assert!(!is_audio_ext("png"));
    }

    #[test]
    fn test_get_output_dir_empty_parent() {
        let path = Path::new("test.docx");
        let dir = get_output_dir(path, None);
        assert_eq!(dir, PathBuf::from("."));
        assert!(!dir.as_os_str().is_empty());
    }

    #[test]
    fn test_determine_suffixed_output_path() {
        let path = Path::new("my_photo.jpg");
        let out = determine_suffixed_output_path(path, "clean", "jpg", None);
        assert_eq!(out, PathBuf::from("./my_photo_clean.jpg"));

        let already_clean = Path::new("my_photo_clean.jpg");
        let out2 = determine_suffixed_output_path(already_clean, "clean", "jpg", None);
        assert_eq!(out2, PathBuf::from("./my_photo_clean_new.jpg"));
    }

    #[test]
    fn test_sanitize_cli_path() {
        let normal = Path::new("file.jpg");
        assert_eq!(sanitize_cli_path(normal), PathBuf::from("./file.jpg"));

        let dash = Path::new("-dash_file.mp4");
        assert_eq!(sanitize_cli_path(dash), PathBuf::from("./-dash_file.mp4"));

        let colon = Path::new("12:30.mp4");
        assert_eq!(sanitize_cli_path(colon), PathBuf::from("./12:30.mp4"));

        let protocol = Path::new("ephemeral:x");
        assert_eq!(sanitize_cli_path(protocol), PathBuf::from("./ephemeral:x"));

        let at_list = Path::new("@list.txt");
        assert_eq!(sanitize_cli_path(at_list), PathBuf::from("./@list.txt"));

        let abs = Path::new("/tmp/video.mp4");
        assert_eq!(sanitize_cli_path(abs), PathBuf::from("/tmp/video.mp4"));

        let stdin_dash = Path::new("-");
        assert_eq!(sanitize_cli_path(stdin_dash), PathBuf::from("-"));
    }

    #[test]
    fn test_detect_extension_from_bytes() {
        assert_eq!(detect_extension_from_bytes(b"%PDF-1.7\n..."), "pdf");
        assert_eq!(
            detect_extension_from_bytes(b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"),
            "svg"
        );
        assert_eq!(
            detect_extension_from_bytes(b"<?xml version=\"1.0\"?><svg></svg>"),
            "svg"
        );
        assert_eq!(detect_extension_from_bytes(b"ID3\x04\x00\x00..."), "mp3");
        assert_eq!(
            detect_extension_from_bytes(b"RIFF\x24\x00\x00\x00WAVEfmt "),
            "wav"
        );
        assert_eq!(
            detect_extension_from_bytes(b"\x00\x00\x00\x18ftypmp42..."),
            "mp4"
        );
        assert_eq!(detect_extension_from_bytes(b"unknown data stream"), "tmp");
    }

    #[test]
    fn test_target_action_parse() {
        assert_eq!(
            TargetAction::parse("compress").unwrap(),
            TargetAction::Compress
        );
        assert_eq!(
            TargetAction::parse("web_opt").unwrap(),
            TargetAction::WebOpt
        );
        assert_eq!(
            TargetAction::parse("web-opt").unwrap(),
            TargetAction::WebOpt
        );
        assert_eq!(
            TargetAction::parse("discord_8mb").unwrap(),
            TargetAction::TargetSize(8 * 1024 * 1024)
        );
        assert_eq!(
            TargetAction::parse("email_25mb").unwrap(),
            TargetAction::TargetSize(25 * 1024 * 1024)
        );
        assert_eq!(
            TargetAction::parse("50mb").unwrap(),
            TargetAction::TargetSize(50 * 1024 * 1024)
        );
        assert_eq!(
            TargetAction::parse("target_100mb").unwrap(),
            TargetAction::TargetSize(100 * 1024 * 1024)
        );
        assert_eq!(
            TargetAction::parse("strip-metadata").unwrap(),
            TargetAction::StripMetadata
        );
        assert_eq!(
            TargetAction::parse("resize_50%").unwrap(),
            TargetAction::Resize(ResizeSpec::Percent(50))
        );
        assert_eq!(
            TargetAction::parse("resize_30%").unwrap(),
            TargetAction::Resize(ResizeSpec::Percent(30))
        );
        assert_eq!(
            TargetAction::parse("resize_150").unwrap(),
            TargetAction::Resize(ResizeSpec::Percent(150))
        );
        assert!(TargetAction::parse("resize_0").is_err());
        assert!(TargetAction::parse("resize_401").is_err());
        assert_eq!(
            TargetAction::parse("resize_1080p").unwrap(),
            TargetAction::Resize(ResizeSpec::Fit1080p)
        );
        assert!(TargetAction::parse("resize_invalid").is_err());
        assert_eq!(
            TargetAction::parse("webp").unwrap(),
            TargetAction::Convert("webp".to_string())
        );
    }

    #[test]
    fn test_target_size_is_not_substring_matched() {
        // Regresyon: "18mb" eskiden içinde "8" geçtiği için 8 MB'a düşüyordu.
        assert_eq!(
            TargetAction::parse("target_18mb").unwrap(),
            TargetAction::TargetSize(18 * 1024 * 1024)
        );
        assert_eq!(
            TargetAction::parse("128mb").unwrap(),
            TargetAction::TargetSize(128 * 1024 * 1024)
        );
        assert_eq!(
            TargetAction::parse("target_8mb").unwrap(),
            TargetAction::TargetSize(8 * 1024 * 1024)
        );
    }

    #[test]
    fn test_ffmpeg_thread_budget() {
        assert_eq!(ffmpeg_threads_for(16, 1), 16);
        assert_eq!(ffmpeg_threads_for(16, 4), 4);
        assert_eq!(ffmpeg_threads_for(4, 8), 1);
        assert_eq!(ffmpeg_threads_for(0, 2), 1);
        assert_eq!(ffmpeg_threads_for(8, 0), 8);
    }

    #[test]
    fn test_parse_size_bytes() {
        assert_eq!(parse_size_bytes("8mb"), Some(8 * 1024 * 1024));
        assert_eq!(parse_size_bytes("18 MB"), Some(18 * 1024 * 1024));
        assert_eq!(parse_size_bytes("1.5gb"), Some(1_610_612_736));
        assert_eq!(parse_size_bytes("800kb"), Some(800 * 1024));
        assert_eq!(parse_size_bytes("500"), Some(500 * 1024 * 1024));
        assert_eq!(parse_size_bytes("1024b"), Some(1024));
        assert_eq!(parse_size_bytes(""), None);
        assert_eq!(parse_size_bytes("0mb"), None);
        assert_eq!(parse_size_bytes("abc"), None);
        assert_eq!(parse_size_bytes("-5mb"), None);
    }

    #[test]
    fn test_next_free_path() {
        use std::collections::HashSet;

        let mut taken: HashSet<PathBuf> = HashSet::new();
        let candidate = Path::new("/tmp/photo.webp");

        assert_eq!(next_free_path(candidate, |p| taken.contains(p)), candidate);
        taken.insert(candidate.to_path_buf());
        assert_eq!(
            next_free_path(candidate, |p| taken.contains(p)),
            PathBuf::from("/tmp/photo_2.webp")
        );
        taken.insert(PathBuf::from("/tmp/photo_2.webp"));
        assert_eq!(
            next_free_path(candidate, |p| taken.contains(p)),
            PathBuf::from("/tmp/photo_3.webp")
        );

        // Uzantısız (dizin) çıktılar
        let dir = Path::new("/tmp/photo_frames");
        taken.clear();
        taken.insert(dir.to_path_buf());
        assert_eq!(
            next_free_path(dir, |p| taken.contains(p)),
            PathBuf::from("/tmp/photo_frames_2")
        );
    }

    fn unique_test_dir(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "konvert_mod_test_{}_{}_{}",
            tag,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_claim_output_path_avoids_existing_files_unless_forced() {
        let dir = unique_test_dir("overwrite");
        let candidate = dir.join("existing.webp");
        std::fs::write(&candidate, b"old").unwrap();

        {
            let _g = enter_output_policy(OutputPolicy {
                force: false,
                ..Default::default()
            });
            let claimed = claim_output_path(candidate.clone());
            assert_ne!(claimed, candidate, "existing file must not be overwritten");
            assert!(claimed.to_string_lossy().contains("_2"));
        }

        {
            let _g = enter_output_policy(OutputPolicy {
                force: true,
                ..Default::default()
            });
            let forced = claim_output_path(candidate.clone());
            assert_eq!(forced, candidate, "--force should overwrite existing file");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_pending_output_creates_backup_when_enabled() {
        let dir = unique_test_dir("backup");
        let target = dir.join("file.txt");
        std::fs::write(&target, b"original content").unwrap();

        {
            let _g = enter_output_policy(OutputPolicy {
                backup: true,
                ..Default::default()
            });
            let pending = PendingOutput::new(&target);
            std::fs::write(pending.path(), b"new content").unwrap();
            let committed = pending.commit().unwrap();
            assert_eq!(committed, target);
        }

        let backup = dir.join("file.txt.bak");
        assert!(backup.exists(), "backup file must be created");
        assert_eq!(
            std::fs::read_to_string(&backup).unwrap(),
            "original content"
        );
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new content");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_claim_output_path_is_unique_within_process() {
        let dir = unique_test_dir("claim");
        let base = dir.join("sample.webp");
        let first = claim_output_path(base.clone());
        let second = claim_output_path(base.clone());
        assert_ne!(first, second);
        assert!(second.to_string_lossy().contains("_2"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_batch_empty() {
        let opts = ConvertOptions {
            target: "webp".to_string(),
            quality: None,
            image_lossless: false,
            video_lossless: false,
            jobs: 1,
            gif_duration: 15.0,
            gif_fps: 15,
            max_pages: 200,
            crf: None,
            preset: None,
            bitrate: None,
            dpi: None,
            custom_output_dir: None,
            hwaccel: None,
            force: false,
            backup: false,
            naming: NamingMode::Replace,
            delete_original: false,
            skip_same_ext: false,
            skip_if_larger: false,
        };
        let result = convert_batch_with_progress(&[], &opts, |_, _, _, _| {});
        assert!(result.succeeded.is_empty());
        assert!(result.failed.is_empty());
    }

    #[test]
    fn test_convert_single_image_to_pdf() {
        let temp_dir = unique_test_dir("single_to_pdf");
        let test_img = temp_dir.join("single_to_pdf.png");
        let img = ::image::DynamicImage::new_rgb8(10, 10);
        img.save(&test_img).unwrap();

        if crate::deps::imagemagick_available() {
            let opts = ConvertOptions {
                target: "pdf".to_string(),
                quality: None,
                image_lossless: false,
                video_lossless: false,
                jobs: 1,
                gif_duration: 15.0,
                gif_fps: 15,
                max_pages: 200,
                crf: None,
                preset: None,
                bitrate: None,
                dpi: None,
                custom_output_dir: None,
                hwaccel: None,
                force: false,
                backup: false,
                naming: NamingMode::Replace,
                delete_original: false,
                skip_same_ext: false,
                skip_if_larger: false,
            };
            let res = convert_single(&test_img, &opts);
            if let Ok(pdf_path) = res {
                assert!(pdf_path.exists());
                assert_eq!(pdf_path.extension().and_then(|e| e.to_str()), Some("pdf"));
            }
        }
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_plan_output_path_detects_collision() {
        let temp_dir = unique_test_dir("dry_collision");
        let in_file = temp_dir.join("konvert_dry_input.png");
        let existing_out = temp_dir.join("konvert_dry_input.webp");
        fs::write(&in_file, b"test").unwrap();
        fs::write(&existing_out, b"exists").unwrap();

        let opts = ConvertOptions {
            target: "webp".to_string(),
            quality: None,
            image_lossless: false,
            video_lossless: false,
            jobs: 1,
            gif_duration: 15.0,
            gif_fps: 15,
            max_pages: 200,
            crf: None,
            preset: None,
            bitrate: None,
            dpi: None,
            custom_output_dir: None,
            hwaccel: None,
            force: false,
            backup: false,
            naming: NamingMode::Replace,
            delete_original: false,
            skip_same_ext: false,
            skip_if_larger: false,
        };

        // force = false -> collision detected, new name predicted
        let (pred, exists) = plan_output_path(&in_file, &opts, false).unwrap();
        assert!(exists);
        assert_eq!(pred, temp_dir.join("konvert_dry_input_2.webp"));

        // force = true -> collision detected, but keeps original name for overwrite
        let (pred_force, exists_force) = plan_output_path(&in_file, &opts, true).unwrap();
        assert!(exists_force);
        assert_eq!(pred_force, existing_out);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_determine_output_path_relative_same_file_guard() {
        let out = determine_output_path(Path::new("photo.jpg"), "jpg", None);
        assert_eq!(out, PathBuf::from("./photo_konvert.jpg"));
    }

    #[test]
    fn test_determine_output_path_append_naming_mode() {
        let out = determine_output_path_with_naming(
            Path::new("/tmp/bouquet.png"),
            "jxl",
            None,
            NamingMode::Append,
        );
        assert_eq!(out, PathBuf::from("/tmp/bouquet.png.jxl"));

        // Same extension falls back to _konvert guard rather than .jxl.jxl
        let same = determine_output_path_with_naming(
            Path::new("/tmp/bouquet.jxl"),
            "jxl",
            None,
            NamingMode::Append,
        );
        assert_eq!(same, PathBuf::from("/tmp/bouquet_konvert.jxl"));
    }

    #[test]
    fn test_plan_output_path_matches_all_five_actions() {
        let base_opts = ConvertOptions {
            target: "compress".to_string(),
            quality: None,
            image_lossless: false,
            video_lossless: false,
            jobs: 1,
            gif_duration: 15.0,
            gif_fps: 15,
            max_pages: 200,
            crf: None,
            preset: None,
            bitrate: None,
            dpi: None,
            custom_output_dir: Some(PathBuf::from("/tmp")),
            hwaccel: None,
            force: false,
            backup: false,
            naming: NamingMode::Replace,
            delete_original: false,
            skip_same_ext: false,
            skip_if_larger: false,
        };

        let (p_vid_comp, _) = plan_output_path(Path::new("clip.mkv"), &base_opts, true).unwrap();
        assert_eq!(p_vid_comp, PathBuf::from("/tmp/clip_compressed.mp4"));

        let mut web_opts = base_opts.clone();
        web_opts.target = "web_opt".to_string();
        let (p_vid_web, _) = plan_output_path(Path::new("clip.webm"), &web_opts, true).unwrap();
        assert_eq!(p_vid_web, PathBuf::from("/tmp/clip_web.mp4"));

        let mut disc_opts = base_opts.clone();
        disc_opts.target = "discord_20mb".to_string();
        let (p_vid_20, _) = plan_output_path(Path::new("clip.mov"), &disc_opts, true).unwrap();
        assert_eq!(p_vid_20, PathBuf::from("/tmp/clip_discord_20mb.mp4"));

        let (p_pdf_20, _) = plan_output_path(Path::new("doc.pdf"), &disc_opts, true).unwrap();
        assert_eq!(p_pdf_20, PathBuf::from("/tmp/doc_compressed.pdf"));

        let (p_png_20, _) = plan_output_path(Path::new("img.png"), &disc_opts, true).unwrap();
        assert_eq!(p_png_20, PathBuf::from("/tmp/img_20mb.webp"));

        let mut resize_opts = base_opts.clone();
        resize_opts.target = "resize_1080p".to_string();
        let (p_svg_res, _) = plan_output_path(Path::new("icon.svg"), &resize_opts, true).unwrap();
        assert_eq!(p_svg_res, PathBuf::from("/tmp/icon_resized.png"));

        let mut jxl_opts = base_opts.clone();
        jxl_opts.target = "jxl".to_string();
        jxl_opts.image_lossless = true;
        let (p_jxl_l, _) = plan_output_path(Path::new("pic.png"), &jxl_opts, true).unwrap();
        assert_eq!(p_jxl_l, PathBuf::from("/tmp/pic.jxl"));

        jxl_opts.naming = NamingMode::Append;
        let (p_jxl_append, _) = plan_output_path(Path::new("pic.png"), &jxl_opts, true).unwrap();
        assert_eq!(p_jxl_append, PathBuf::from("/tmp/pic.png.jxl"));
    }

    #[test]
    fn test_expand_files_recursive_finds_nested_files() {
        let temp_dir = unique_test_dir("rec_expand");
        let sub_dir = temp_dir.join("sub");
        let hidden_dir = temp_dir.join(".hidden");
        fs::create_dir_all(&sub_dir).unwrap();
        fs::create_dir_all(&hidden_dir).unwrap();

        let img1 = temp_dir.join("pic1.png");
        let img2 = sub_dir.join("pic2.jpg");
        let doc = sub_dir.join("doc.docx");
        let hidden_img = hidden_dir.join("secret.png");
        let txt = temp_dir.join("note.txt");

        fs::write(&img1, b"1").unwrap();
        fs::write(&img2, b"2").unwrap();
        fs::write(&doc, b"3").unwrap();
        fs::write(&hidden_img, b"hidden").unwrap();
        fs::write(&txt, b"txt").unwrap();

        let action = TargetAction::Convert("webp".to_string());
        let expanded = expand_files_recursive(std::slice::from_ref(&temp_dir), Some(&action));

        assert!(expanded.contains(&img1));
        assert!(expanded.contains(&img2));
        assert!(!expanded.contains(&hidden_img));
        assert!(!expanded.contains(&txt));

        let _ = fs::remove_dir_all(temp_dir);
    }

    #[cfg(unix)]
    #[test]
    fn test_expand_files_recursive_skips_symlink_loops() {
        let temp_dir =
            std::env::temp_dir().join(format!("konvert_test_symlink_loop_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).unwrap();
        let img = temp_dir.join("ok.png");
        fs::write(&img, b"png").unwrap();
        std::os::unix::fs::symlink(&temp_dir, temp_dir.join("loop")).unwrap();

        let expanded = expand_files_recursive(std::slice::from_ref(&temp_dir), None);
        assert_eq!(expanded, vec![img]);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_target_action_parse_size_units() {
        assert!(matches!(
            TargetAction::parse("500kb"),
            Ok(TargetAction::TargetSize(512_000))
        ));
        assert!(matches!(
            TargetAction::parse("2m"),
            Ok(TargetAction::TargetSize(2_097_152))
        ));
        assert!(matches!(
            TargetAction::parse("1gb"),
            Ok(TargetAction::TargetSize(1_073_741_824))
        ));
    }

    #[test]
    fn test_detect_extension_from_bytes_ftyp_ebml_jxl() {
        assert_eq!(
            detect_extension_from_bytes(b"\x00\x00\x00\x1cftypavif\x00\x00"),
            "avif"
        );
        assert_eq!(
            detect_extension_from_bytes(b"\x00\x00\x00\x1cftypheic\x00\x00"),
            "heic"
        );
        assert_eq!(
            detect_extension_from_bytes(b"\x00\x00\x00\x20ftypM4A \x00\x00"),
            "m4a"
        );
        assert_eq!(
            detect_extension_from_bytes(b"\x00\x00\x00\x14ftypqt  \x00\x00"),
            "mov"
        );
        assert_eq!(
            detect_extension_from_bytes(b"\x1A\x45\xDF\xA3\x9FwebmB\x82"),
            "webm"
        );
        assert_eq!(
            detect_extension_from_bytes(b"\x1A\x45\xDF\xA3matroska"),
            "mkv"
        );
        assert_eq!(detect_extension_from_bytes(b"\xFF\x0A\x00\x00"), "jxl");
        assert_eq!(
            detect_extension_from_bytes(b"\x00\x00\x00\x0CJXL \r\n\x87\n\x00\x00"),
            "jxl"
        );
    }

    #[test]
    fn test_expand_files_recursive_matches_docs_and_gif_av1() {
        let temp_dir =
            std::env::temp_dir().join(format!("konvert_test_rec_docs_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).unwrap();

        let docx = temp_dir.join("note.docx");
        let udf = temp_dir.join("filing.udf");
        let gif = temp_dir.join("anim.gif");
        let png = temp_dir.join("pic.png");
        fs::write(&docx, b"d").unwrap();
        fs::write(&udf, b"u").unwrap();
        fs::write(&gif, b"g").unwrap();
        fs::write(&png, b"p").unwrap();

        let txt_action = TargetAction::Convert("txt".to_string());
        let txt_files = expand_files_recursive(std::slice::from_ref(&temp_dir), Some(&txt_action));
        assert!(txt_files.contains(&docx));
        assert!(txt_files.contains(&udf));
        assert!(!txt_files.contains(&gif));
        assert!(!txt_files.contains(&png));

        let av1_action = TargetAction::Convert("av1".to_string());
        let av1_files = expand_files_recursive(std::slice::from_ref(&temp_dir), Some(&av1_action));
        assert!(av1_files.contains(&gif));
        assert!(!av1_files.contains(&png));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_reset_claimed_outputs_clears_state() {
        let dir = unique_test_dir("reset_claim");
        let path = dir.join("unique_test.webp");
        assert_eq!(claim_output_path(path.clone()), path);
        assert_ne!(claim_output_path(path.clone()), path);
        reset_claimed_outputs();
        assert_eq!(claim_output_path(path.clone()), path);
        reset_claimed_outputs();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_move_to_trash_in_dir_preserves_file_and_writes_trashinfo() {
        let dir = unique_test_dir("trash_spec");
        let trash_dir = dir.join("Trash");
        let orig = dir.join("my photo.png");
        fs::write(&orig, b"png-bytes").unwrap();

        let trashed = move_to_trash_in_dir(&orig, &trash_dir).unwrap();
        assert!(!orig.exists(), "original should have moved to Trash");
        assert!(
            trashed.exists(),
            "trashed file must exist inside Trash/files"
        );
        assert_eq!(fs::read(&trashed).unwrap(), b"png-bytes");

        let info_file = trash_dir.join("info").join("my photo.png.trashinfo");
        assert!(info_file.exists(), "trashinfo metadata must be written");
        let info_content = fs::read_to_string(&info_file).unwrap();
        assert!(info_content.contains("[Trash Info]"));
        assert!(info_content.contains("my%20photo.png"));
        assert!(info_content.contains("DeletionDate="));

        // Second file with same name gets unique _2 suffix inside Trash
        fs::write(&orig, b"png-bytes-2").unwrap();
        let trashed_2 = move_to_trash_in_dir(&orig, &trash_dir).unwrap();
        assert_ne!(trashed_2, trashed);
        assert!(trashed_2.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_batch_skip_same_ext_skips_matching_files() {
        let dir = unique_test_dir("batch_skip");
        let already = dir.join("a.webp");
        fs::write(&already, b"dummy").unwrap();

        let opts = ConvertOptions {
            target: "webp".to_string(),
            quality: None,
            image_lossless: false,
            video_lossless: false,
            jobs: 1,
            gif_duration: 15.0,
            gif_fps: 15,
            max_pages: 200,
            crf: None,
            preset: None,
            bitrate: None,
            dpi: None,
            custom_output_dir: Some(dir.clone()),
            hwaccel: None,
            force: false,
            backup: false,
            naming: NamingMode::Replace,
            delete_original: false,
            skip_same_ext: true,
            skip_if_larger: false,
        };
        let res =
            convert_batch_with_progress(std::slice::from_ref(&already), &opts, |_, _, _, _| {});
        assert_eq!(res.skipped.len(), 1);
        assert!(res.succeeded.is_empty());
        assert!(res.failed.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_skip_if_larger_discards_bloated_output_and_keeps_existing_target() {
        let dir = unique_test_dir("skip_if_larger");
        let input = dir.join("tiny.jpg");

        // Create a small noisy JPEG at very low quality so lossless/q=100 WebP compression is larger.
        let mut img = ::image::RgbImage::new(32, 32);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = ::image::Rgb([
                ((x * 37 + y * 13) % 256) as u8,
                ((x * 19 + y * 53) % 256) as u8,
                ((x * 71 + y * 29) % 256) as u8,
            ]);
        }
        {
            let mut file = fs::File::create(&input).unwrap();
            let mut enc = ::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 5);
            enc.encode_image(&img).unwrap();
        }

        // Pre-existing compressed WebP target with --force + --skip-if-larger must NOT be overwritten
        let existing_webp = dir.join("tiny_compressed.webp");
        fs::write(&existing_webp, b"preserve-me").unwrap();

        let opts = ConvertOptions {
            target: "compress".to_string(),
            quality: Some(100),
            image_lossless: false,
            video_lossless: false,
            jobs: 1,
            gif_duration: 15.0,
            gif_fps: 15,
            max_pages: 200,
            crf: None,
            preset: None,
            bitrate: None,
            dpi: None,
            custom_output_dir: None,
            hwaccel: None,
            force: true,
            backup: false,
            naming: NamingMode::Replace,
            delete_original: true,
            skip_same_ext: false,
            skip_if_larger: true,
        };

        let outcome = convert_single_outcome_with_progress(&input, &opts, |_, _| {}).unwrap();
        match outcome {
            ConvertOutcome::Skipped(
                p,
                SkipReason::LargerThanInput {
                    orig_bytes,
                    out_bytes,
                },
            ) => {
                assert_eq!(p, input);
                assert!(out_bytes >= orig_bytes);
            }
            other => panic!("Expected Skipped(LargerThanInput), got {:?}", other),
        }
        assert!(
            input.exists(),
            "original input must not be trashed when skipped"
        );
        assert_eq!(
            fs::read(&existing_webp).unwrap(),
            b"preserve-me",
            "existing target must never be overwritten"
        );

        // Without --force and without pre-existing target, bloated output is deleted cleanly
        let _ = fs::remove_file(&existing_webp);
        let mut no_force_opts = opts.clone();
        no_force_opts.force = false;
        let outcome2 =
            convert_single_outcome_with_progress(&input, &no_force_opts, |_, _| {}).unwrap();
        assert!(matches!(
            outcome2,
            ConvertOutcome::Skipped(_, SkipReason::LargerThanInput { .. })
        ));
        assert!(!existing_webp.exists(), "bloated output must be deleted");
        assert!(input.exists(), "original input must remain intact");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_skip_if_larger_preserves_format_conversions() {
        let dir = unique_test_dir("skip_if_larger_format_convert");
        let input_png = dir.join("sample.png");
        let img = ::image::DynamicImage::new_rgb8(64, 64);
        img.save(&input_png).unwrap();
        let png_bytes = fs::metadata(&input_png).unwrap().len();

        let opts = ConvertOptions {
            target: "bmp".to_string(),
            quality: None,
            image_lossless: false,
            video_lossless: false,
            jobs: 1,
            gif_duration: 15.0,
            gif_fps: 15,
            max_pages: 200,
            crf: None,
            preset: None,
            bitrate: None,
            dpi: None,
            custom_output_dir: None,
            hwaccel: None,
            force: false,
            backup: false,
            naming: NamingMode::Replace,
            delete_original: false,
            skip_same_ext: false,
            skip_if_larger: true,
        };

        let outcome = convert_single_outcome_with_progress(&input_png, &opts, |_, _| {}).unwrap();
        let bmp_path = match outcome {
            ConvertOutcome::Converted(p) => p,
            other => panic!(
                "Expected format conversion png -> bmp to succeed, got {:?}",
                other
            ),
        };
        assert!(bmp_path.exists());
        assert!(input_png.exists());
        let bmp_bytes = fs::metadata(&bmp_path).unwrap().len();
        assert!(
            bmp_bytes > png_bytes,
            "BMP should be larger than PNG ({} vs {}), yet not skipped",
            bmp_bytes,
            png_bytes
        );

        if crate::deps::command_exists("ffmpeg") {
            let input_mp3 = dir.join("tone.mp3");
            let status = Command::new("ffmpeg")
                .args([
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "anullsrc=r=44100:cl=mono",
                    "-t",
                    "0.2",
                    "-b:a",
                    "32k",
                ])
                .arg(&input_mp3)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap();
            if status.success() && input_mp3.exists() {
                let mp3_bytes = fs::metadata(&input_mp3).unwrap().len();
                let mut wav_opts = opts.clone();
                wav_opts.target = "wav".to_string();
                let wav_outcome =
                    convert_single_outcome_with_progress(&input_mp3, &wav_opts, |_, _| {}).unwrap();
                let wav_path = match wav_outcome {
                    ConvertOutcome::Converted(p) => p,
                    other => panic!(
                        "Expected format conversion mp3 -> wav to succeed, got {:?}",
                        other
                    ),
                };
                assert!(wav_path.exists());
                assert!(input_mp3.exists());
                assert!(fs::metadata(&wav_path).unwrap().len() > mp3_bytes);
            }
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_pre_existing_snapshot_no_leak_and_no_sibling_clobber() {
        let dir = unique_test_dir("preskip_guard");
        let existing = dir.join("corrupt_compressed.webp");
        fs::write(&existing, b"sibling-output").unwrap();

        // Direct RAII guard drop removes temp snapshot without touching target
        let guard = PreExistingSnapshotGuard::capture(existing.clone()).unwrap();
        let snap_path = guard.snap.clone();
        assert!(snap_path.exists());
        drop(guard);
        assert!(
            !snap_path.exists(),
            "snapshot temp file must be cleaned up on drop"
        );
        assert_eq!(fs::read(&existing).unwrap(), b"sibling-output");

        // Error during conversion must not clobber existing sibling output
        let bad_jpg = dir.join("corrupt.jpg");
        fs::write(&bad_jpg, b"not-a-valid-jpeg").unwrap();
        let opts = ConvertOptions {
            target: "compress".to_string(),
            quality: Some(80),
            image_lossless: false,
            video_lossless: false,
            jobs: 1,
            gif_duration: 15.0,
            gif_fps: 15,
            max_pages: 200,
            crf: None,
            preset: None,
            bitrate: None,
            dpi: None,
            custom_output_dir: None,
            hwaccel: None,
            force: true,
            backup: false,
            naming: NamingMode::Replace,
            delete_original: false,
            skip_same_ext: false,
            skip_if_larger: true,
        };
        assert!(convert_single_outcome_with_progress(&bad_jpg, &opts, |_, _| {}).is_err());
        assert_eq!(fs::read(&existing).unwrap(), b"sibling-output");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_jxl_lossless_direct_convert_options() {
        let dir = unique_test_dir("jxl_lossless_direct");
        let png = dir.join("pic.png");
        let mp4 = dir.join("clip.mp4");
        ::image::DynamicImage::new_rgb8(8, 8).save(&png).unwrap();
        fs::write(&mp4, b"mp4").unwrap();

        let opts = ConvertOptions {
            target: "jxl_lossless".to_string(),
            quality: None,
            image_lossless: false,
            video_lossless: false,
            jobs: 1,
            gif_duration: 15.0,
            gif_fps: 15,
            max_pages: 200,
            crf: None,
            preset: None,
            bitrate: None,
            dpi: None,
            custom_output_dir: None,
            hwaccel: None,
            force: false,
            backup: false,
            naming: NamingMode::Replace,
            delete_original: false,
            skip_same_ext: false,
            skip_if_larger: true,
        };

        let (planned, _) = plan_output_path(&png, &opts, false).unwrap();
        assert_eq!(planned, dir.join("pic.jxl"));

        let action = TargetAction::parse(&opts.target).unwrap();
        assert!(is_input_supported_for_action(&png, &action));
        assert!(!is_input_supported_for_action(&mp4, &action));

        let expanded = expand_files_recursive(std::slice::from_ref(&dir), Some(&action));
        assert_eq!(expanded, vec![png.clone()]);

        if crate::deps::command_exists("cjxl") {
            let outcome = convert_single_outcome_with_progress(&png, &opts, |_, _| {}).unwrap();
            match outcome {
                ConvertOutcome::Converted(out) => {
                    assert_eq!(out, dir.join("pic.jxl"));
                    assert!(out.exists());
                }
                other => panic!("Expected Converted for jxl_lossless, got {:?}", other),
            }
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_gif_rotate_flip_dispatch() {
        let dir = unique_test_dir("gif_rotate_flip");
        let gif = dir.join("anim.gif");
        fs::write(&gif, b"GIF89a").unwrap();

        let rot_action = TargetAction::parse("rotate-90").unwrap();
        let flip_action = TargetAction::parse("flip-h").unwrap();
        assert!(is_input_supported_for_action(&gif, &rot_action));
        assert!(is_input_supported_for_action(&gif, &flip_action));

        let expanded_rot = expand_files_recursive(std::slice::from_ref(&dir), Some(&rot_action));
        assert_eq!(expanded_rot, vec![gif.clone()]);

        let opts = ConvertOptions {
            target: "rotate-90".to_string(),
            quality: None,
            image_lossless: false,
            video_lossless: false,
            jobs: 1,
            gif_duration: 15.0,
            gif_fps: 15,
            max_pages: 200,
            crf: None,
            preset: None,
            bitrate: None,
            dpi: None,
            custom_output_dir: None,
            hwaccel: None,
            force: false,
            backup: false,
            naming: NamingMode::Replace,
            delete_original: false,
            skip_same_ext: false,
            skip_if_larger: false,
        };
        let (planned_rot, _) = plan_output_path(&gif, &opts, false).unwrap();
        assert_eq!(planned_rot, dir.join("anim_rotated_90.gif"));

        let mut flip_opts = opts;
        flip_opts.target = "flip-h".to_string();
        let (planned_flip, _) = plan_output_path(&gif, &flip_opts, false).unwrap();
        assert_eq!(planned_flip, dir.join("anim_flipped_h.gif"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_same_target_trash_guard_with_parent_dir_and_symlink() {
        let dir = unique_test_dir("same_target_trash_guard");
        let sub = dir.join("sub");
        fs::create_dir_all(&sub).unwrap();
        let real = dir.join("photo.png");
        fs::write(&real, b"png-bytes").unwrap();

        let dotdot = sub.join("..").join("photo.png");
        trash_original_after_success(&dotdot, &real).unwrap();
        assert!(real.exists(), "same target via .. must never be trashed");

        #[cfg(unix)]
        {
            let link = dir.join("alias.png");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            trash_original_after_success(&link, &real).unwrap();
            assert!(real.exists(), "symlink target must remain intact");
            assert!(
                fs::symlink_metadata(&link).is_ok(),
                "same-target symlink must not be trashed"
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_expand_files_recursive_txt_includes_subtitles_and_excludes_pdf() {
        let dir = unique_test_dir("rec_txt_subs");
        let srt = dir.join("movie.srt");
        let vtt = dir.join("clip.vtt");
        let docx = dir.join("report.docx");
        let udf = dir.join("doc.udf");
        let pdf = dir.join("manual.pdf");
        let png = dir.join("img.png");

        for f in [&srt, &vtt, &docx, &udf, &pdf, &png] {
            fs::write(f, b"x").unwrap();
        }

        let txt_action = TargetAction::Convert("txt".to_string());
        let collected = expand_files_recursive(std::slice::from_ref(&dir), Some(&txt_action));
        assert!(collected.contains(&srt));
        assert!(collected.contains(&vtt));
        assert!(collected.contains(&docx));
        assert!(collected.contains(&udf));
        assert!(
            !collected.contains(&pdf),
            "pdf -> txt is unsupported and must not be collected"
        );
        assert!(!collected.contains(&png));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_restore_clean_name_after_trash_handles_modes_and_guards() {
        let dir = unique_test_dir("restore_name");

        // 1. Replace mode: original trashed -> photo_clean.jpg becomes photo.jpg
        let in1 = dir.join("photo.jpg");
        let out1 = dir.join("photo_clean.jpg");
        fs::write(&out1, b"cleaned").unwrap();
        let restored1 = restore_clean_name_after_trash(&in1, &out1, None, NamingMode::Replace);
        assert_eq!(restored1, dir.join("photo.jpg"));
        assert!(restored1.exists());
        assert!(!out1.exists());

        // 2. Append mode with changed extension: pic.png -> pic_compressed.webp -> pic.png.webp
        let in2 = dir.join("pic.png");
        let out2 = dir.join("pic_compressed.webp");
        fs::write(&out2, b"webp").unwrap();
        let restored2 = restore_clean_name_after_trash(&in2, &out2, None, NamingMode::Append);
        assert_eq!(restored2, dir.join("pic.png.webp"));
        assert!(restored2.exists());

        // 3. Collision guard: if clean target already exists, keep suffixed output
        let in4 = dir.join("pic2.png");
        let clean4 = dir.join("pic2.webp");
        let out4 = dir.join("pic2_compressed.webp");
        fs::write(&clean4, b"existing-target").unwrap();
        fs::write(&out4, b"new-compressed").unwrap();
        let restored4 = restore_clean_name_after_trash(&in4, &out4, None, NamingMode::Replace);
        assert_eq!(restored4, out4);
        assert_eq!(fs::read(&clean4).unwrap(), b"existing-target");

        // 4. custom_output_dir guard: never renames when custom_output_dir is Some
        let custom_dir = dir.join("out");
        fs::create_dir_all(&custom_dir).unwrap();
        let in5 = dir.join("clip.mp4");
        let out5 = custom_dir.join("clip_muted.mp4");
        fs::write(&out5, b"muted").unwrap();
        let restored5 =
            restore_clean_name_after_trash(&in5, &out5, Some(&custom_dir), NamingMode::Replace);
        assert_eq!(restored5, out5);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_target_action_parse_v060_variants() {
        assert_eq!(
            TargetAction::parse("rotate-90").unwrap(),
            TargetAction::Rotate(RotateAngle::Deg90)
        );
        assert_eq!(
            TargetAction::parse("rotate_180").unwrap(),
            TargetAction::Rotate(RotateAngle::Deg180)
        );
        assert_eq!(
            TargetAction::parse("rotate-270").unwrap(),
            TargetAction::Rotate(RotateAngle::Deg270)
        );
        assert_eq!(
            TargetAction::parse("flip-h").unwrap(),
            TargetAction::Flip(FlipAxis::Horizontal)
        );
        assert_eq!(
            TargetAction::parse("flip-vertical").unwrap(),
            TargetAction::Flip(FlipAxis::Vertical)
        );
        assert_eq!(
            TargetAction::parse("split-pdf").unwrap(),
            TargetAction::SplitPdf
        );
        assert_eq!(
            TargetAction::parse("pdf-pages:1-3,5,r1").unwrap(),
            TargetAction::PdfPages("1-3,5,r1".to_string())
        );
        assert_eq!(
            TargetAction::parse("decode-qr").unwrap(),
            TargetAction::DecodeQr
        );
        assert_eq!(
            TargetAction::parse("normalize").unwrap(),
            TargetAction::NormalizeAudio
        );
        assert_eq!(
            TargetAction::parse("remove-audio").unwrap(),
            TargetAction::RemoveAudio
        );
        assert_eq!(
            TargetAction::parse("mute").unwrap(),
            TargetAction::RemoveAudio
        );
    }
}
