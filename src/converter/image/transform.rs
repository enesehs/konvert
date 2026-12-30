use anyhow::{Result, bail};
use image::{DynamicImage, GenericImageView, ImageFormat, codecs::jpeg::JpegEncoder, imageops};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::{
    OutputPolicy, TempFileGuard, claim_output_path_with_policy, determine_suffixed_output_path,
    ensure_parent_dir,
    formats::{
        convert_to_jxl, encode_avif_with_quality, flatten_to_rgb8, image_needs_orientation_bake,
        open_dynamic_image, parse_image_format, save_fast_png_to_path,
    },
    optimize_png_with_oxipng, write_atomic_with_post_with_policy,
};

fn fit_within_bounds(w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    if w <= max_w && h <= max_h {
        return (w, h);
    }
    let ratio = (max_w as f32 / w as f32).min(max_h as f32 / h as f32);
    (
        ((w as f32 * ratio).round() as u32).max(1),
        ((h as f32 * ratio).round() as u32).max(1),
    )
}

pub(crate) fn compute_resize_dimensions(
    w: u32,
    h: u32,
    spec: &crate::converter::ResizeSpec,
) -> (u32, u32) {
    match spec {
        crate::converter::ResizeSpec::Percent(pct) => {
            let p = *pct as f32 / 100.0;
            (
                ((w as f32 * p).round() as u32).max(1),
                ((h as f32 * p).round() as u32).max(1),
            )
        }
        crate::converter::ResizeSpec::Fit1080p => fit_within_bounds(w, h, 1920, 1080),
        crate::converter::ResizeSpec::Fit720p => fit_within_bounds(w, h, 1280, 720),
    }
}

pub fn encode_webp_optimized(
    input_path: &Path,
    quality: Option<u8>,
    custom_output_dir: Option<&Path>,
    suffix: &str,
) -> Result<PathBuf> {
    encode_webp_optimized_with_policy(
        input_path,
        quality,
        custom_output_dir,
        suffix,
        OutputPolicy::default(),
    )
}

pub fn encode_webp_optimized_with_policy(
    input_path: &Path,
    quality: Option<u8>,
    custom_output_dir: Option<&Path>,
    suffix: &str,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    encode_webp_optimized_with_policy_and_runner(
        input_path,
        quality,
        custom_output_dir,
        suffix,
        policy,
        |args| crate::converter::run_imagemagick(args),
    )
}

#[cfg(test)]
pub(super) fn encode_webp_optimized_with<R>(
    input_path: &Path,
    quality: Option<u8>,
    custom_output_dir: Option<&Path>,
    suffix: &str,
    run_im: R,
) -> Result<PathBuf>
where
    R: FnOnce(&[&std::ffi::OsStr]) -> Result<()>,
{
    encode_webp_optimized_with_policy_and_runner(
        input_path,
        quality,
        custom_output_dir,
        suffix,
        OutputPolicy::default(),
        run_im,
    )
}

pub(super) fn encode_webp_optimized_with_policy_and_runner<R>(
    input_path: &Path,
    quality: Option<u8>,
    custom_output_dir: Option<&Path>,
    suffix: &str,
    policy: OutputPolicy,
    run_im: R,
) -> Result<PathBuf>
where
    R: FnOnce(&[&std::ffi::OsStr]) -> Result<()>,
{
    let output_path = claim_output_path_with_policy(
        determine_suffixed_output_path(input_path, suffix, "webp", custom_output_dir),
        policy,
    )?;
    ensure_parent_dir(&output_path)?;

    let q_str = quality.unwrap_or(82).to_string();
    let pending = crate::converter::PendingOutput::new(&output_path);
    let im_input = crate::converter::im_input_arg(input_path);
    let im_res = run_im(&[
        im_input.as_os_str(),
        std::ffi::OsStr::new("-auto-orient"),
        std::ffi::OsStr::new("-strip"),
        std::ffi::OsStr::new("-quality"),
        std::ffi::OsStr::new(&q_str),
        pending.path().as_os_str(),
    ]);
    if let Err(ref err) = im_res
        && crate::process::is_cancelled_error(err)
    {
        return Err(crate::process::cancelled_error());
    }
    if im_res.is_ok() && pending.path().exists() {
        return pending.commit_with_policy(policy);
    }

    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if crate::deps::command_exists("cwebp")
        && matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "tif" | "tiff" | "webp"
        )
    {
        let (_guard, cwebp_input): (Option<TempFileGuard>, PathBuf) =
            if image_needs_orientation_bake(input_path) {
                static CWEBP_ORIENT_COUNTER: std::sync::atomic::AtomicUsize =
                    std::sync::atomic::AtomicUsize::new(0);
                let cnt = CWEBP_ORIENT_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let temp_png = std::env::temp_dir().join(format!(
                    "konvert_cwebp_orient_{}_{}.png",
                    std::process::id(),
                    cnt
                ));
                let guard = TempFileGuard::new(temp_png.clone());
                let img = open_dynamic_image(input_path)?;
                save_fast_png_to_path(&img, &temp_png)?;
                (Some(guard), temp_png)
            } else {
                (None, crate::converter::sanitize_cli_path(input_path))
            };
        let mut cmd = Command::new("cwebp");
        cmd.args(["-q", &q_str, "-metadata", "none"]);
        if crate::converter::per_job_threads() > 1 {
            cmd.arg("-mt");
        }
        cmd.arg(&cwebp_input)
            .arg("-o")
            .arg(pending.path())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let status = crate::process::run_tracked_status(&mut cmd);
        match status {
            Ok(st) if st.success() && pending.path().exists() => {
                return pending.commit_with_policy(policy);
            }
            Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
            _ => {}
        }
    }

    bail!("{}", crate::i18n::t("err_webp_lossy_missing_tools"))
}

pub fn compress_image(
    input_path: &Path,
    quality: Option<u8>,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    compress_image_with_policy(
        input_path,
        quality,
        custom_output_dir,
        OutputPolicy::default(),
    )
}

pub fn compress_image_with_policy(
    input_path: &Path,
    quality: Option<u8>,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    encode_webp_optimized_with_policy(input_path, quality, custom_output_dir, "compressed", policy)
}

pub fn web_optimize_image(input_path: &Path, custom_output_dir: Option<&Path>) -> Result<PathBuf> {
    web_optimize_image_with_policy(input_path, custom_output_dir, OutputPolicy::default())
}

pub fn web_optimize_image_with_policy(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    encode_webp_optimized_with_policy(input_path, Some(82), custom_output_dir, "web", policy)
}

pub fn strip_metadata(input_path: &Path, custom_output_dir: Option<&Path>) -> Result<PathBuf> {
    strip_metadata_with_policy(input_path, custom_output_dir, OutputPolicy::default())
}

pub fn strip_metadata_with_policy(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_lowercase();

    let output_path = claim_output_path_with_policy(
        determine_suffixed_output_path(input_path, "clean", &ext, custom_output_dir),
        policy,
    )?;
    ensure_parent_dir(&output_path)?;

    if ext == "jxl" {
        static JXL_STRIP_COUNTER: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let cnt = JXL_STRIP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temp_png = std::env::temp_dir().join(format!(
            "konvert_jxl_clean_{}_{}.png",
            std::process::id(),
            cnt
        ));
        let _guard = TempFileGuard::new(temp_png.clone());

        let mut cmd = Command::new("djxl");
        cmd.arg(crate::converter::sanitize_cli_path(input_path))
            .arg(&temp_png)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let status = crate::process::run_tracked_status(&mut cmd).map_err(|e| {
            if crate::process::is_cancelled_error(&e) {
                e
            } else {
                e.context(crate::i18n::t("err_djxl_spawn"))
            }
        })?;
        if !status.success() || !temp_png.exists() {
            bail!("{}", crate::i18n::t("err_jxl_decode"));
        }
        return convert_to_jxl(&temp_png, &output_path, None, true, policy, true);
    }

    // Apply -auto-orient via ImageMagick to bake EXIF orientation into pixels, then strip all metadata tags!
    let pending = crate::converter::PendingOutput::new(&output_path);
    let im_input = crate::converter::im_input_arg(input_path);
    let im_res = crate::converter::run_imagemagick(&[
        im_input.as_os_str(),
        std::ffi::OsStr::new("-auto-orient"),
        std::ffi::OsStr::new("-strip"),
        pending.path().as_os_str(),
    ]);
    if let Err(ref err) = im_res
        && crate::process::is_cancelled_error(err)
    {
        return Err(crate::process::cancelled_error());
    }
    if im_res.is_ok() && pending.path().exists() {
        if ext == "png" {
            optimize_png_with_oxipng(pending.path())?;
        }
        return pending.commit_with_policy(policy);
    }

    // Fallback: built-in in-memory encoding
    let Some(fmt) = parse_image_format(&ext) else {
        bail!(
            "{}: .{}",
            crate::i18n::t("err_unsupported_target_format"),
            ext
        );
    };
    let img = open_dynamic_image(input_path)?;
    write_atomic_with_post_with_policy(
        &output_path,
        fmt == ImageFormat::Png,
        policy,
        crate::process::global_job_control(),
        |writer| {
            match fmt {
                ImageFormat::Jpeg => {
                    let rgb = flatten_to_rgb8(&img);
                    let mut encoder = JpegEncoder::new_with_quality(writer, 95);
                    encoder.encode_image(&rgb)?;
                }
                ImageFormat::Avif => encode_avif_with_quality(&img, 85, writer)?,
                _ => {
                    img.write_to(writer, fmt)?;
                }
            }
            Ok(())
        },
    )?;

    Ok(output_path)
}

pub fn resize_image(
    input_path: &Path,
    spec: &crate::converter::ResizeSpec,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    resize_image_with_policy(input_path, spec, custom_output_dir, OutputPolicy::default())
}

pub fn resize_image_with_policy(
    input_path: &Path,
    spec: &crate::converter::ResizeSpec,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    resize_image_with_policy_and_strip(input_path, spec, custom_output_dir, policy, false)
}

pub fn resize_image_with_policy_and_strip(
    input_path: &Path,
    spec: &crate::converter::ResizeSpec,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
    strip_metadata: bool,
) -> Result<PathBuf> {
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_lowercase();
    let out_ext = if ext == "svg" { "png" } else { ext.as_str() };

    let output_path = claim_output_path_with_policy(
        determine_suffixed_output_path(input_path, "resized", out_ext, custom_output_dir),
        policy,
    )?;
    ensure_parent_dir(&output_path)?;

    if matches!(out_ext, "webp" | "heic" | "heif" | "gif" | "avif") {
        let im_resize_arg = match spec {
            crate::converter::ResizeSpec::Percent(pct) => format!("{}%", pct),
            crate::converter::ResizeSpec::Fit1080p => "1920x1080>".to_string(),
            crate::converter::ResizeSpec::Fit720p => "1280x720>".to_string(),
        };
        let pending = crate::converter::PendingOutput::new(&output_path);
        let im_input = crate::converter::im_input_arg(input_path);
        let mut im_args: Vec<std::ffi::OsString> = vec![
            im_input,
            std::ffi::OsStr::new("-auto-orient").to_os_string(),
        ];
        if strip_metadata {
            im_args.push(std::ffi::OsStr::new("-strip").to_os_string());
        }
        if out_ext == "gif" {
            im_args.push(std::ffi::OsStr::new("-coalesce").to_os_string());
        }
        im_args.push(std::ffi::OsStr::new("-resize").to_os_string());
        im_args.push(std::ffi::OsStr::new(&im_resize_arg).to_os_string());
        if out_ext == "gif" {
            im_args.push(std::ffi::OsStr::new("-layers").to_os_string());
            im_args.push(std::ffi::OsStr::new("Optimize").to_os_string());
        }
        im_args.push(pending.path().as_os_str().to_os_string());
        let im_res = crate::converter::run_imagemagick(&im_args);
        if let Err(ref err) = im_res
            && crate::process::is_cancelled_error(err)
        {
            return Err(crate::process::cancelled_error());
        }
        if im_res.is_ok() && pending.path().exists() {
            return pending.commit_with_policy(policy);
        }
    }

    let img = open_dynamic_image(input_path)?;
    let (w, h) = img.dimensions();
    let (new_w, new_h) = compute_resize_dimensions(w, h, spec);
    let resized = img.resize(new_w, new_h, imageops::FilterType::Lanczos3);

    if out_ext == "jxl" {
        // Save the resized image to a temporary PNG and convert via cjxl.
        // The atomic counter prevents concurrent batch jobs with the same PID from clobbering.
        static RESIZE_TEMP_COUNTER: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let counter = RESIZE_TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temp_png = std::env::temp_dir().join(format!(
            "konvert_resize_{}_{}.png",
            std::process::id(),
            counter
        ));
        let _guard = TempFileGuard::new(temp_png.clone());
        resized.save_with_format(&temp_png, ImageFormat::Png)?;
        return convert_to_jxl(&temp_png, &output_path, None, false, policy, strip_metadata);
    }

    let Some(fmt) = parse_image_format(out_ext) else {
        bail!(
            "{}: .{}",
            crate::i18n::t("err_unsupported_target_format"),
            out_ext
        );
    };
    write_atomic_with_post_with_policy(
        &output_path,
        fmt == ImageFormat::Png,
        policy,
        crate::process::global_job_control(),
        |writer| {
            match fmt {
                ImageFormat::Jpeg => {
                    let rgb = flatten_to_rgb8(&resized);
                    let mut encoder = JpegEncoder::new_with_quality(writer, 90);
                    encoder.encode_image(&rgb)?;
                }
                ImageFormat::Avif => encode_avif_with_quality(&resized, 80, writer)?,
                _ => {
                    resized.write_to(writer, fmt)?;
                }
            }
            Ok(())
        },
    )?;

    Ok(output_path)
}

fn write_dynamic_image_to_path(
    img: &DynamicImage,
    output_path: &Path,
    out_ext: &str,
    policy: OutputPolicy,
) -> Result<()> {
    if out_ext == "jxl" {
        static IMG_TEMP_COUNTER: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let counter = IMG_TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temp_png = std::env::temp_dir().join(format!(
            "konvert_img_tmp_{}_{}.png",
            std::process::id(),
            counter
        ));
        let _guard = TempFileGuard::new(temp_png.clone());
        img.save_with_format(&temp_png, ImageFormat::Png)?;
        convert_to_jxl(&temp_png, output_path, None, false, policy, true)?;
        return Ok(());
    }

    let Some(fmt) = parse_image_format(out_ext) else {
        bail!(
            "{}: .{}",
            crate::i18n::t("err_unsupported_target_format"),
            out_ext
        );
    };
    write_atomic_with_post_with_policy(
        output_path,
        fmt == ImageFormat::Png,
        policy,
        crate::process::global_job_control(),
        |writer| {
            match fmt {
                ImageFormat::Jpeg => {
                    let rgb = flatten_to_rgb8(img);
                    let mut encoder = JpegEncoder::new_with_quality(writer, 90);
                    encoder.encode_image(&rgb)?;
                }
                ImageFormat::Avif => encode_avif_with_quality(img, 85, writer)?,
                _ => {
                    img.write_to(writer, fmt)?;
                }
            }
            Ok(())
        },
    )?;
    Ok(())
}

fn transform_image_with_im_fallback<F>(
    input_path: &Path,
    suffix: &str,
    custom_output_dir: Option<&Path>,
    im_op_args: &[&str],
    policy: OutputPolicy,
    strip_metadata: bool,
    in_memory_op: F,
) -> Result<PathBuf>
where
    F: FnOnce(DynamicImage) -> DynamicImage,
{
    transform_image_with_im_runner_and_policy_and_strip(
        input_path,
        suffix,
        custom_output_dir,
        im_op_args,
        policy,
        strip_metadata,
        |args| crate::converter::run_imagemagick(args),
        in_memory_op,
    )
}

#[cfg(test)]
pub(super) fn transform_image_with_im_runner<F, R>(
    input_path: &Path,
    suffix: &str,
    custom_output_dir: Option<&Path>,
    im_op_args: &[&str],
    run_im: R,
    in_memory_op: F,
) -> Result<PathBuf>
where
    F: FnOnce(DynamicImage) -> DynamicImage,
    R: FnOnce(&[std::ffi::OsString]) -> Result<()>,
{
    transform_image_with_im_runner_and_policy_and_strip(
        input_path,
        suffix,
        custom_output_dir,
        im_op_args,
        OutputPolicy::default(),
        false,
        run_im,
        in_memory_op,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn transform_image_with_im_runner_and_policy_and_strip<F, R>(
    input_path: &Path,
    suffix: &str,
    custom_output_dir: Option<&Path>,
    im_op_args: &[&str],
    policy: OutputPolicy,
    strip_metadata: bool,
    run_im: R,
    in_memory_op: F,
) -> Result<PathBuf>
where
    F: FnOnce(DynamicImage) -> DynamicImage,
    R: FnOnce(&[std::ffi::OsString]) -> Result<()>,
{
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_lowercase();
    let out_ext = if ext == "svg" { "png" } else { ext.as_str() };

    let output_path = claim_output_path_with_policy(
        determine_suffixed_output_path(input_path, suffix, out_ext, custom_output_dir),
        policy,
    )?;
    ensure_parent_dir(&output_path)?;

    if matches!(
        ext.as_str(),
        "svg" | "heic" | "heif" | "jxl" | "avif" | "gif" | "webp"
    ) {
        let pending = crate::converter::PendingOutput::new(&output_path);
        let safe_input = crate::converter::im_input_arg(input_path);
        let mut args: Vec<std::ffi::OsString> = Vec::new();
        if ext == "svg" {
            args.push(std::ffi::OsStr::new("-background").to_os_string());
            args.push(std::ffi::OsStr::new("none").to_os_string());
            args.push(std::ffi::OsStr::new("-density").to_os_string());
            args.push(std::ffi::OsStr::new("300").to_os_string());
        }
        args.push(safe_input);
        args.push(std::ffi::OsStr::new("-auto-orient").to_os_string());
        if strip_metadata {
            args.push(std::ffi::OsStr::new("-strip").to_os_string());
        }
        if ext == "gif" {
            args.push(std::ffi::OsStr::new("-coalesce").to_os_string());
        }
        for a in im_op_args {
            args.push(std::ffi::OsStr::new(a).to_os_string());
        }
        if ext == "gif" {
            args.push(std::ffi::OsStr::new("-layers").to_os_string());
            args.push(std::ffi::OsStr::new("Optimize").to_os_string());
        }
        args.push(pending.path().as_os_str().to_os_string());

        let im_res = run_im(&args);
        match im_res {
            Ok(()) if pending.path().exists() => {
                if out_ext == "png" {
                    optimize_png_with_oxipng(pending.path())?;
                }
                return pending.commit_with_policy(policy);
            }
            Ok(()) => {
                if matches!(ext.as_str(), "svg" | "heic" | "heif") {
                    bail!(
                        "{}: {}",
                        crate::i18n::t("err_magick_no_output"),
                        output_path.display()
                    );
                }
            }
            Err(err) => {
                if crate::process::is_cancelled_error(&err) {
                    return Err(err);
                }
                if matches!(ext.as_str(), "svg" | "heic" | "heif") {
                    return Err(err);
                }
            }
        }
    }

    let img = open_dynamic_image(input_path)?;
    let transformed = in_memory_op(img);
    write_dynamic_image_to_path(&transformed, &output_path, out_ext, policy)?;
    Ok(output_path)
}

/// Rotates an image clockwise by 90, 180, or 270 degrees into `<stem>_rotated_<deg>.<ext>`.
pub fn rotate_image(
    input_path: &Path,
    angle: crate::converter::RotateAngle,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    rotate_image_with_policy(
        input_path,
        angle,
        custom_output_dir,
        OutputPolicy::default(),
    )
}

pub fn rotate_image_with_policy(
    input_path: &Path,
    angle: crate::converter::RotateAngle,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    rotate_image_with_policy_and_strip(input_path, angle, custom_output_dir, policy, false)
}

pub fn rotate_image_with_policy_and_strip(
    input_path: &Path,
    angle: crate::converter::RotateAngle,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
    strip_metadata: bool,
) -> Result<PathBuf> {
    let suffix = format!("rotated_{}", angle.degrees());
    let deg_str = angle.degrees().to_string();
    transform_image_with_im_fallback(
        input_path,
        &suffix,
        custom_output_dir,
        &["-rotate", &deg_str],
        policy,
        strip_metadata,
        |img| match angle {
            crate::converter::RotateAngle::Deg90 => img.rotate90(),
            crate::converter::RotateAngle::Deg180 => img.rotate180(),
            crate::converter::RotateAngle::Deg270 => img.rotate270(),
        },
    )
}

/// Flips an image horizontally or vertically into `<stem>_flipped_h.<ext>` / `<stem>_flipped_v.<ext>`.
pub fn flip_image(
    input_path: &Path,
    axis: crate::converter::FlipAxis,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    flip_image_with_policy(input_path, axis, custom_output_dir, OutputPolicy::default())
}

pub fn flip_image_with_policy(
    input_path: &Path,
    axis: crate::converter::FlipAxis,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    flip_image_with_policy_and_strip(input_path, axis, custom_output_dir, policy, false)
}

pub fn flip_image_with_policy_and_strip(
    input_path: &Path,
    axis: crate::converter::FlipAxis,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
    strip_metadata: bool,
) -> Result<PathBuf> {
    let im_flag = match axis {
        crate::converter::FlipAxis::Horizontal => "-flop",
        crate::converter::FlipAxis::Vertical => "-flip",
    };
    transform_image_with_im_fallback(
        input_path,
        axis.suffix(),
        custom_output_dir,
        &[im_flag],
        policy,
        strip_metadata,
        |img| match axis {
            crate::converter::FlipAxis::Horizontal => img.fliph(),
            crate::converter::FlipAxis::Vertical => img.flipv(),
        },
    )
}
