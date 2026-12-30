use anyhow::{Context, Result, bail};
use image::{
    DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, RgbImage,
    codecs::{avif::AvifEncoder, jpeg::JpegEncoder},
};
use std::fs::{self, File};
use std::io::{BufRead, Seek};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::{
    OutputPolicy, TempFileGuard, claim_output_path_with_policy, determine_output_path_with_policy,
    ensure_parent_dir, imagemagick_first_frame_arg, write_atomic_with_post_with_policy,
};

pub fn is_supported_image_target(target: &str) -> bool {
    let t = target.to_lowercase();
    t == "jxl" || t == "svg" || t == "heic" || t == "heif" || parse_image_format(&t).is_some()
}

pub(crate) fn flatten_to_rgb8(img: &DynamicImage) -> RgbImage {
    if !img.color().has_alpha() {
        return img.to_rgb8();
    }
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let src = rgba.as_raw();
    let pixel_bytes = (w as usize).saturating_mul(h as usize).saturating_mul(3);
    let mut out = Vec::with_capacity(pixel_bytes);
    for &[r, g, b, a_raw] in src.as_chunks::<4>().0 {
        let a = u32::from(a_raw);
        if a == 255 {
            out.extend_from_slice(&[r, g, b]);
        } else if a == 0 {
            out.extend_from_slice(&[255, 255, 255]);
        } else {
            let inv_a = 255 - a;
            let white_term = 255 * inv_a + 127;
            out.push(((u32::from(r) * a + white_term) / 255) as u8);
            out.push(((u32::from(g) * a + white_term) / 255) as u8);
            out.push(((u32::from(b) * a + white_term) / 255) as u8);
        }
    }
    RgbImage::from_raw(w, h, out).unwrap_or_else(|| RgbImage::new(w, h))
}

pub(super) fn write_fast_png<W: std::io::Write>(img: &DynamicImage, writer: W) -> Result<()> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let encoder = PngEncoder::new_with_quality(writer, CompressionType::Fast, FilterType::Sub);
    img.write_with_encoder(encoder)
        .context(crate::i18n::t("err_image_save"))
}

pub(super) fn save_fast_png_to_path(img: &DynamicImage, path: &Path) -> Result<()> {
    use std::io::Write;
    let file = File::create(path)
        .with_context(|| format!("{}: {}", crate::i18n::t("err_file_create"), path.display()))?;
    let mut writer = std::io::BufWriter::with_capacity(64 * 1024, file);
    write_fast_png(img, &mut writer)?;
    writer.flush().context(crate::i18n::t("err_flush_buffer"))?;
    Ok(())
}

fn is_direct_image_rs_input(input_path: &Path) -> bool {
    input_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "bmp" | "qoi" | "tif" | "tiff" | "ico"
            )
        })
}

fn try_encode_webp_cwebp(
    input_path: &Path,
    pending_path: &Path,
    quality: u8,
    strip_metadata: bool,
) -> Result<bool> {
    if !crate::deps::command_exists("cwebp") {
        return Ok(false);
    }
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "tif" | "tiff" | "webp"
    ) {
        return Ok(false);
    }

    let (_guard, cwebp_input): (Option<TempFileGuard>, PathBuf) =
        if image_needs_orientation_bake(input_path) {
            static CWEBP_FAST_COUNTER: std::sync::atomic::AtomicUsize =
                std::sync::atomic::AtomicUsize::new(0);
            let cnt = CWEBP_FAST_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let temp_png = std::env::temp_dir().join(format!(
                "konvert_cwebp_fast_{}_{}.png",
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

    let q_str = quality.clamp(1, 100).to_string();
    let mut cmd = Command::new("cwebp");
    cmd.args(["-q", &q_str]);
    if strip_metadata {
        cmd.args(["-metadata", "none"]);
    } else {
        cmd.args(["-metadata", "all"]);
    }
    if crate::converter::per_job_threads() > 1 {
        cmd.arg("-mt");
    }
    cmd.arg(&cwebp_input)
        .arg("-o")
        .arg(pending_path)
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    match crate::process::run_tracked_status(&mut cmd) {
        Ok(st) if st.success() && pending_path.exists() => Ok(true),
        Err(err) if crate::process::is_cancelled_error(&err) => Err(err),
        _ => Ok(false),
    }
}

fn file_has_avif_header(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let mut header = [0u8; 12];
    f.read_exact(&mut header).is_ok() && &header[4..8] == b"ftyp"
}

fn try_encode_avif_native(
    input_path: &Path,
    pending_path: &Path,
    quality: u8,
    strip_metadata: bool,
) -> Result<bool> {
    let q = quality.clamp(1, 100);
    let q_str = q.to_string();
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if crate::deps::command_exists("avifenc")
        && matches!(ext.as_str(), "png" | "jpg" | "jpeg")
        && !image_needs_orientation_bake(input_path)
    {
        let threads = crate::converter::per_job_threads().to_string();
        let safe_input = crate::converter::sanitize_cli_path(input_path);
        let mut cmd = Command::new("avifenc");
        cmd.args(["-q", &q_str, "-s", "6", "-j", &threads]);
        if strip_metadata {
            cmd.args(["--ignore-exif", "--ignore-xmp"]);
        }
        cmd.arg(&safe_input)
            .arg(pending_path)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        match crate::process::run_tracked_status(&mut cmd) {
            Ok(st) if st.success() && file_has_avif_header(pending_path) => return Ok(true),
            Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
            _ => {
                let _ = fs::remove_file(pending_path);
            }
        }
    }

    if crate::deps::imagemagick_available() {
        let im_input = imagemagick_first_frame_arg(input_path);
        // Prefix with "AVIF:" because pending_path ends with ".part".
        let mut im_output = std::ffi::OsString::from("AVIF:");
        im_output.push(pending_path.as_os_str());
        let mut im_args: Vec<&std::ffi::OsStr> =
            vec![im_input.as_os_str(), std::ffi::OsStr::new("-auto-orient")];
        if strip_metadata {
            im_args.push(std::ffi::OsStr::new("-strip"));
        }
        im_args.extend([
            std::ffi::OsStr::new("-quality"),
            std::ffi::OsStr::new(&q_str),
            im_output.as_os_str(),
        ]);
        match crate::converter::run_imagemagick(&im_args) {
            Ok(()) if file_has_avif_header(pending_path) => return Ok(true),
            Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
            _ => {
                let _ = fs::remove_file(pending_path);
            }
        }
    }

    Ok(false)
}

pub(super) fn encode_avif_with_quality<W: std::io::Write>(
    img: &DynamicImage,
    quality: u8,
    writer: W,
) -> Result<()> {
    let encoder = AvifEncoder::new_with_speed_quality(writer, 6, quality.clamp(1, 100));
    if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        encoder
            .write_image(
                rgba.as_raw(),
                rgba.width(),
                rgba.height(),
                image::ExtendedColorType::Rgba8,
            )
            .context(crate::i18n::t("err_avif_encode"))?;
    } else {
        let rgb = img.to_rgb8();
        encoder
            .write_image(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .context(crate::i18n::t("err_avif_encode"))?;
    }
    Ok(())
}

pub fn parse_image_format(target: &str) -> Option<ImageFormat> {
    match target.to_lowercase().as_str() {
        "png" => Some(ImageFormat::Png),
        "jpg" | "jpeg" => Some(ImageFormat::Jpeg),
        "webp" => Some(ImageFormat::WebP),
        "gif" => Some(ImageFormat::Gif),
        "bmp" => Some(ImageFormat::Bmp),
        "ico" => Some(ImageFormat::Ico),
        "tiff" | "tif" => Some(ImageFormat::Tiff),
        "qoi" => Some(ImageFormat::Qoi),
        "avif" => Some(ImageFormat::Avif),
        _ => None,
    }
}

/// Error for a failed external decoder, keeping what the tool printed for bug reports.
fn decode_failure(key: &str, input_path: &Path, stderr: &[u8]) -> anyhow::Error {
    anyhow::anyhow!(
        "{}: {}\n{}",
        crate::i18n::t(key),
        input_path.display(),
        String::from_utf8_lossy(stderr).trim()
    )
}

/// Unified image loader supporting JXL, SVG, HEIC/AVIF, and standard formats.
pub fn open_dynamic_image(input_path: &Path) -> Result<DynamicImage> {
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    if ext == "jxl" {
        let safe_input = crate::converter::sanitize_cli_path(input_path);
        let mut cmd = Command::new("djxl");
        cmd.arg(&safe_input)
            .arg("-")
            .arg("--output_format")
            .arg("png");
        let output = crate::process::run_tracked_output(&mut cmd).map_err(|e| {
            if crate::process::is_cancelled_error(&e) {
                e
            } else {
                e.context(crate::i18n::t("err_djxl_spawn"))
            }
        })?;

        if !output.status.success() {
            return Err(decode_failure("err_jxl_decode", input_path, &output.stderr));
        }

        image::load_from_memory(&output.stdout).with_context(|| crate::i18n::t("err_djxl_read"))
    } else if ext == "svg" {
        let safe_input = crate::converter::im_input_arg(input_path);
        let mut magick_cmd = Command::new("magick");
        magick_cmd
            .arg("-background")
            .arg("none")
            .arg("-density")
            .arg("300")
            .arg(&safe_input)
            .arg("png:-");
        let output = match crate::process::run_tracked_output(&mut magick_cmd) {
            Ok(out) => out,
            Err(err) => {
                if crate::process::is_cancelled_error(&err) {
                    return Err(err);
                }
                let mut convert_cmd = Command::new("convert");
                convert_cmd
                    .arg("-background")
                    .arg("none")
                    .arg("-density")
                    .arg("300")
                    .arg(&safe_input)
                    .arg("png:-");
                crate::process::run_tracked_output(&mut convert_cmd)
                    .with_context(|| crate::i18n::t("err_svg_raster_spawn"))?
            }
        };

        if !output.status.success() {
            return Err(decode_failure(
                "err_svg_rasterize",
                input_path,
                &output.stderr,
            ));
        }

        image::load_from_memory(&output.stdout)
            .with_context(|| crate::i18n::t("err_svg_raster_read"))
    } else if ext == "heic" || ext == "heif" || ext == "avif" {
        let safe_input = crate::converter::im_input_arg(input_path);
        let mut magick_cmd = Command::new("magick");
        magick_cmd.arg(&safe_input).arg("-auto-orient").arg("png:-");
        let output = match crate::process::run_tracked_output(&mut magick_cmd) {
            Ok(out) => out,
            Err(err) => {
                if crate::process::is_cancelled_error(&err) {
                    return Err(err);
                }
                let mut convert_cmd = Command::new("convert");
                convert_cmd
                    .arg(&safe_input)
                    .arg("-auto-orient")
                    .arg("png:-");
                crate::process::run_tracked_output(&mut convert_cmd)
                    .with_context(|| crate::i18n::t("err_heif_spawn"))?
            }
        };

        if !output.status.success() {
            return Err(decode_failure(
                "err_heic_decode",
                input_path,
                &output.stderr,
            ));
        }

        image::load_from_memory(&output.stdout).with_context(|| crate::i18n::t("err_heif_read"))
    } else {
        let file = File::open(input_path).with_context(|| {
            format!(
                "{}: {}",
                crate::i18n::t("err_image_open"),
                input_path.display()
            )
        })?;
        decode_with_orientation(std::io::BufReader::with_capacity(64 * 1024, file)).with_context(
            || {
                format!(
                    "{}: {}",
                    crate::i18n::t("err_image_open"),
                    input_path.display()
                )
            },
        )
    }
}

/// Decodes an image while applying its EXIF orientation tag.
///
/// The `image` crate does not apply orientation tags automatically; without this,
/// phone photos appear rotated by 90 degrees. Orientation is read from the decoder
/// and baked into pixels.
pub(super) fn decode_with_orientation<R>(reader: R) -> Result<DynamicImage>
where
    R: BufRead + Seek,
{
    let reader = image::ImageReader::new(reader)
        .with_guessed_format()
        .context(crate::i18n::t("err_image_format_unknown"))?;
    let mut decoder = reader
        .into_decoder()
        .context(crate::i18n::t("err_image_decoder_init"))?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img =
        DynamicImage::from_decoder(decoder).context(crate::i18n::t("err_image_decode"))?;
    img.apply_orientation(orientation);
    Ok(img)
}

pub(super) fn image_needs_orientation_bake(input_path: &Path) -> bool {
    let Ok(file) = File::open(input_path) else {
        return false;
    };
    let Ok(reader) = image::ImageReader::new(std::io::BufReader::new(file)).with_guessed_format()
    else {
        return false;
    };
    let Ok(mut decoder) = reader.into_decoder() else {
        return false;
    };
    decoder
        .orientation()
        .is_ok_and(|o| o != image::metadata::Orientation::NoTransforms)
}

pub fn convert_image(
    input_path: &Path,
    target_ext: &str,
    quality: Option<u8>,
    lossless: bool,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    convert_image_with_policy(
        input_path,
        target_ext,
        quality,
        lossless,
        custom_output_dir,
        OutputPolicy::default(),
    )
}

pub fn convert_image_with_policy(
    input_path: &Path,
    target_ext: &str,
    quality: Option<u8>,
    lossless: bool,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    convert_image_with_policy_and_strip(
        input_path,
        target_ext,
        quality,
        lossless,
        custom_output_dir,
        policy,
        false,
    )
}

pub fn convert_image_with_policy_and_strip(
    input_path: &Path,
    target_ext: &str,
    quality: Option<u8>,
    lossless: bool,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
    strip_metadata: bool,
) -> Result<PathBuf> {
    let target_lower = target_ext.to_lowercase();

    // JPEG XL (.jxl): use the standard output naming policy (collisions still get _2, _3...).
    if target_lower == "jxl" {
        let candidate =
            determine_output_path_with_policy(input_path, &target_lower, custom_output_dir, policy);
        let output_path = claim_output_path_with_policy(candidate, policy)?;
        return convert_to_jxl(
            input_path,
            &output_path,
            quality,
            lossless,
            policy,
            strip_metadata,
        );
    }

    let output_path = claim_output_path_with_policy(
        determine_output_path_with_policy(input_path, &target_lower, custom_output_dir, policy),
        policy,
    )?;
    ensure_parent_dir(&output_path)?;

    // SVG (.svg) - true vector tracing if potrace is installed; otherwise embed via ImageMagick.
    if target_lower == "svg" {
        let pending = crate::converter::PendingOutput::new(&output_path);

        let mut vectorized = false;
        if crate::deps::command_exists("potrace") {
            crate::process::wait_if_paused_or_cancelled()?;
            let safe_input = crate::converter::im_input_arg(input_path);
            let magick_args = [
                "-auto-orient",
                "-background",
                "white",
                "-alpha",
                "remove",
                "-alpha",
                "off",
                "-colorspace",
                "Gray",
                "-threshold",
                "50%",
                "pbm:-",
            ];
            let mut magick_cmd = Command::new("magick");
            magick_cmd
                .arg(&safe_input)
                .args(magick_args)
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            crate::process::configure_tracked_command(&mut magick_cmd);

            let magick_child = magick_cmd.spawn().or_else(|_| {
                let mut convert_cmd = Command::new("convert");
                convert_cmd
                    .arg(&safe_input)
                    .args(magick_args)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null());
                crate::process::configure_tracked_command(&mut convert_cmd);
                convert_cmd.spawn()
            });

            if let Ok(mut m_child) = magick_child
                && let Some(m_out) = m_child.stdout.take()
            {
                let m_guard = crate::process::register_running_child(m_child.id());
                let mut p_cmd = Command::new("potrace");
                p_cmd
                    .args(["-s", "-", "-o"])
                    .arg(pending.path())
                    .stdin(m_out)
                    .stderr(Stdio::null());
                crate::process::configure_tracked_command(&mut p_cmd);
                let potrace_status = match p_cmd.spawn() {
                    Ok(mut p_child) => {
                        let p_guard = crate::process::register_running_child(p_child.id());
                        let status = p_child.wait();
                        drop(p_guard);
                        status
                    }
                    Err(e) => Err(e),
                };

                let magick_ok = matches!(m_child.wait(), Ok(st) if st.success());
                drop(m_guard);
                let potrace_ok = matches!(potrace_status, Ok(st) if st.success());
                if crate::process::is_job_cancelled() {
                    return Err(crate::process::cancelled_error());
                }
                let non_empty = fs::metadata(pending.path())
                    .map(|m| m.len() > 0)
                    .unwrap_or(false);

                if magick_ok && potrace_ok && non_empty {
                    crate::logger::info(&format!(
                        "Vectorized raster image to SVG via potrace: {}",
                        input_path.display()
                    ));
                    vectorized = true;
                }
            }
        }

        if !vectorized {
            let im_input = crate::converter::im_input_arg(input_path);
            let mut im_args: Vec<&std::ffi::OsStr> =
                vec![im_input.as_os_str(), std::ffi::OsStr::new("-auto-orient")];
            if strip_metadata {
                im_args.push(std::ffi::OsStr::new("-strip"));
            }
            im_args.push(pending.path().as_os_str());
            let im_res = crate::converter::run_imagemagick(&im_args);

            if let Err(ref err) = im_res
                && crate::process::is_cancelled_error(err)
            {
                return Err(crate::process::cancelled_error());
            }

            if im_res.is_err() || !pending.path().exists() {
                crate::logger::info(&format!(
                    "ImageMagick SVG delegate unavailable; falling back to native SVG bitmap embedding: {}",
                    input_path.display()
                ));
                embed_image_to_svg(input_path, pending.path()).with_context(|| {
                    format!(
                        "{}: {}",
                        crate::i18n::t("err_svg_convert"),
                        input_path.display()
                    )
                })?;
            } else {
                crate::logger::info(&format!(
                    "Converting raster image to SVG (bitmap embed) via ImageMagick: {}",
                    input_path.display()
                ));
            }
        }

        return pending.commit_with_policy(policy);
    }

    // HEIC / HEIF (.heic, .heif)
    if target_lower == "heic" || target_lower == "heif" {
        let pending = crate::converter::PendingOutput::new(&output_path);
        let q_str = quality.unwrap_or(85).to_string();
        let im_input = crate::converter::im_input_arg(input_path);
        let mut im_args: Vec<&std::ffi::OsStr> =
            vec![im_input.as_os_str(), std::ffi::OsStr::new("-auto-orient")];
        if strip_metadata {
            im_args.push(std::ffi::OsStr::new("-strip"));
        }
        im_args.extend([
            std::ffi::OsStr::new("-quality"),
            std::ffi::OsStr::new(&q_str),
            pending.path().as_os_str(),
        ]);
        let res = crate::converter::run_imagemagick(&im_args);
        match res {
            Ok(()) if pending.path().exists() => return pending.commit_with_policy(policy),
            Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
            _ => {}
        }
        bail!(
            "{}: {}",
            crate::i18n::t("err_heic_convert"),
            input_path.display()
        );
    }

    let format = parse_image_format(&target_lower).with_context(|| {
        format!(
            "{}: {}",
            crate::i18n::t("err_unsupported_image_format"),
            target_lower
        )
    })?;

    match format {
        ImageFormat::WebP => {
            if !lossless {
                let pending = crate::converter::PendingOutput::new(&output_path);
                let q = quality.unwrap_or(82).clamp(1, 100);
                if try_encode_webp_cwebp(input_path, pending.path(), q, strip_metadata)? {
                    return pending.commit_with_policy(policy);
                }
                let q_str = q.to_string();
                let im_input = crate::converter::im_input_arg(input_path);
                let mut im_args: Vec<&std::ffi::OsStr> =
                    vec![im_input.as_os_str(), std::ffi::OsStr::new("-auto-orient")];
                if strip_metadata {
                    im_args.push(std::ffi::OsStr::new("-strip"));
                }
                im_args.extend([
                    std::ffi::OsStr::new("-quality"),
                    std::ffi::OsStr::new(&q_str),
                    pending.path().as_os_str(),
                ]);
                let res = crate::converter::run_imagemagick(&im_args);
                match res {
                    Ok(()) if pending.path().exists() => return pending.commit_with_policy(policy),
                    Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
                    _ => {}
                }
                crate::logger::warn(
                    "ImageMagick WebP encoding unavailable; falling back to lossless built-in WebP encoder",
                );
            }
            let img = open_dynamic_image(input_path)?;
            crate::converter::write_file_atomic_with_policy(&output_path, policy, |writer| {
                img.write_to(writer, ImageFormat::WebP).with_context(|| {
                    format!(
                        "{}: {}",
                        crate::i18n::t("err_image_save"),
                        output_path.display()
                    )
                })?;
                Ok(())
            })?;
        }
        ImageFormat::Png => {
            let img = open_dynamic_image(input_path)?;
            let will_oxipng = crate::deps::command_exists("oxipng");
            return write_atomic_with_post_with_policy(
                &output_path,
                true,
                policy,
                crate::process::global_job_control(),
                |writer| {
                    if will_oxipng {
                        write_fast_png(&img, writer)
                    } else {
                        img.write_to(writer, ImageFormat::Png).with_context(|| {
                            format!(
                                "{}: {}",
                                crate::i18n::t("err_image_save"),
                                output_path.display()
                            )
                        })
                    }
                },
            );
        }
        ImageFormat::Ico => {
            if is_direct_image_rs_input(input_path)
                && let Ok(img) = open_dynamic_image(input_path)
            {
                let resized = if img.width() > 256 || img.height() > 256 {
                    img.resize(256, 256, image::imageops::FilterType::CatmullRom)
                } else {
                    img
                };
                return crate::converter::write_file_atomic_with_policy(
                    &output_path,
                    policy,
                    |writer| {
                        image::DynamicImage::ImageRgba8(resized.to_rgba8())
                            .write_to(writer, ImageFormat::Ico)
                            .with_context(|| {
                                format!(
                                    "{}: {}",
                                    crate::i18n::t("err_image_save"),
                                    output_path.display()
                                )
                            })
                    },
                );
            }
            let pending = crate::converter::PendingOutput::new(&output_path);
            let im_input = imagemagick_first_frame_arg(input_path);
            let mut im_args: Vec<&std::ffi::OsStr> =
                vec![im_input.as_os_str(), std::ffi::OsStr::new("-auto-orient")];
            if strip_metadata {
                im_args.push(std::ffi::OsStr::new("-strip"));
            }
            im_args.extend([
                std::ffi::OsStr::new("-resize"),
                std::ffi::OsStr::new("256x256>"),
                pending.path().as_os_str(),
            ]);
            let res = crate::converter::run_imagemagick(&im_args);
            match res {
                Ok(()) if pending.path().exists() => return pending.commit_with_policy(policy),
                Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
                _ => {}
            }
            let img = open_dynamic_image(input_path)?;
            let resized = if img.width() > 256 || img.height() > 256 {
                img.resize(256, 256, image::imageops::FilterType::CatmullRom)
            } else {
                img
            };
            crate::converter::write_file_atomic_with_policy(&output_path, policy, |writer| {
                image::DynamicImage::ImageRgba8(resized.to_rgba8())
                    .write_to(writer, ImageFormat::Ico)
                    .with_context(|| {
                        format!(
                            "{}: {}",
                            crate::i18n::t("err_image_save"),
                            output_path.display()
                        )
                    })?;
                Ok(())
            })?;
        }
        ImageFormat::Bmp => {
            if is_direct_image_rs_input(input_path)
                && let Ok(img) = open_dynamic_image(input_path)
            {
                return crate::converter::write_file_atomic_with_policy(
                    &output_path,
                    policy,
                    |writer| {
                        img.write_to(writer, ImageFormat::Bmp).with_context(|| {
                            format!(
                                "{}: {}",
                                crate::i18n::t("err_image_save"),
                                output_path.display()
                            )
                        })
                    },
                );
            }
            let pending = crate::converter::PendingOutput::new(&output_path);
            let im_input = imagemagick_first_frame_arg(input_path);
            let mut im_args: Vec<&std::ffi::OsStr> =
                vec![im_input.as_os_str(), std::ffi::OsStr::new("-auto-orient")];
            if strip_metadata {
                im_args.push(std::ffi::OsStr::new("-strip"));
            }
            im_args.push(pending.path().as_os_str());
            let res = crate::converter::run_imagemagick(&im_args);
            match res {
                Ok(()) if pending.path().exists() => return pending.commit_with_policy(policy),
                Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
                _ => {}
            }
            let img = open_dynamic_image(input_path)?;
            crate::converter::write_file_atomic_with_policy(&output_path, policy, |writer| {
                img.write_to(writer, ImageFormat::Bmp).with_context(|| {
                    format!(
                        "{}: {}",
                        crate::i18n::t("err_image_save"),
                        output_path.display()
                    )
                })?;
                Ok(())
            })?;
        }
        ImageFormat::Jpeg => {
            let img = open_dynamic_image(input_path)?;
            let q = quality.unwrap_or(85).clamp(1, 100);
            let rgb = flatten_to_rgb8(&img);
            crate::converter::write_file_atomic_with_policy(&output_path, policy, |writer| {
                let mut encoder = JpegEncoder::new_with_quality(writer, q);
                encoder.encode_image(&rgb).with_context(|| {
                    format!(
                        "{}: {}",
                        crate::i18n::t("err_image_save"),
                        output_path.display()
                    )
                })?;
                Ok(())
            })?;
        }
        ImageFormat::Avif => {
            let q = quality.unwrap_or(80).clamp(1, 100);
            let pending = crate::converter::PendingOutput::new(&output_path);
            if try_encode_avif_native(input_path, pending.path(), q, strip_metadata)? {
                return pending.commit_with_policy(policy);
            }
            drop(pending);
            let img = open_dynamic_image(input_path)?;
            crate::converter::write_file_atomic_with_policy(&output_path, policy, |writer| {
                encode_avif_with_quality(&img, q, writer)
            })?;
        }
        _ => {
            let img = open_dynamic_image(input_path)?;
            crate::converter::write_file_atomic_with_policy(&output_path, policy, |writer| {
                img.write_to(writer, format).with_context(|| {
                    format!(
                        "{}: {}",
                        crate::i18n::t("err_image_save"),
                        output_path.display()
                    )
                })?;
                Ok(())
            })?;
        }
    }

    Ok(output_path)
}

/// Maps 1..=100 quality to libjxl Butteraugli distance (`-d`), matching
/// `JxlEncoderDistanceFromQuality` and clamping to 0.0..=15.0 for broad `cjxl` compatibility.
pub(crate) fn jxl_quality_to_distance(quality: u8) -> f64 {
    let q = quality.clamp(1, 100) as f64;
    if q >= 100.0 {
        0.0
    } else if q >= 30.0 {
        0.1 + (100.0 - q) * 0.09
    } else {
        (53.0 / 3000.0 * q * q - 23.0 / 20.0 * q + 25.0).clamp(0.0, 15.0)
    }
}

pub(super) fn convert_to_jxl(
    input_path: &Path,
    output_path: &Path,
    quality: Option<u8>,
    lossless: bool,
    policy: OutputPolicy,
    strip_metadata: bool,
) -> Result<PathBuf> {
    ensure_parent_dir(output_path)?;
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_native_cjxl = !strip_metadata
        && matches!(
            ext.as_str(),
            "png" | "apng" | "gif" | "jpg" | "jpeg" | "ppm" | "pgm" | "pbm" | "pnm" | "pfm" | "pam"
        );

    let (_guard, cjxl_input): (Option<TempFileGuard>, PathBuf) = if is_native_cjxl {
        (None, crate::converter::sanitize_cli_path(input_path))
    } else {
        static JXL_INPUT_COUNTER: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let cnt = JXL_INPUT_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temp_png =
            std::env::temp_dir().join(format!("konvert_jxl_in_{}_{}.png", std::process::id(), cnt));
        let guard = TempFileGuard::new(temp_png.clone());
        let img = open_dynamic_image(input_path)?;
        save_fast_png_to_path(&img, &temp_png)?;
        (Some(guard), temp_png)
    };

    let pending = crate::converter::PendingOutput::new(output_path);
    let mut cmd = Command::new("cjxl");
    cmd.arg(&cjxl_input).arg(pending.path()).arg(format!(
        "--num_threads={}",
        crate::converter::per_job_threads()
    ));

    if lossless {
        cmd.arg("-d").arg("0");
    } else {
        let distance = jxl_quality_to_distance(quality.unwrap_or(85));
        cmd.arg("-d").arg(format!("{:.2}", distance));
    }

    let output = crate::process::run_tracked_output(&mut cmd).map_err(|e| {
        if crate::process::is_cancelled_error(&e) {
            e
        } else {
            e.context("Failed to execute cjxl")
        }
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr.trim();
        if detail.is_empty() {
            bail!("{}", crate::i18n::t("err_cjxl_failed"));
        } else {
            bail!("{}: {}", crate::i18n::t("err_cjxl_failed"), detail);
        }
    }

    pending.commit_with_policy(policy)
}

fn base64_encode(data: &[u8]) -> String {
    const CHARSET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = chunk.get(1).copied().unwrap_or(0) as usize;
        let b2 = chunk.get(2).copied().unwrap_or(0) as usize;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        result.push(CHARSET[(triple >> 18) & 0x3F] as char);
        result.push(CHARSET[(triple >> 12) & 0x3F] as char);
        if chunk.len() > 1 {
            result.push(CHARSET[(triple >> 6) & 0x3F] as char);
        } else {
            result.push('=');
        }
        if chunk.len() > 2 {
            result.push(CHARSET[triple & 0x3F] as char);
        } else {
            result.push('=');
        }
    }
    result
}

fn embed_image_to_svg(input_path: &Path, output_path: &Path) -> Result<()> {
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let img = open_dynamic_image(input_path)?;
    let (width, height) = (img.width(), img.height());
    let mut buf = std::io::Cursor::new(Vec::new());
    let mime = if ext == "jpg" || ext == "jpeg" {
        let rgb = flatten_to_rgb8(&img);
        let mut encoder = JpegEncoder::new_with_quality(&mut buf, 92);
        encoder.encode_image(&rgb).with_context(|| {
            format!(
                "{}: {}",
                crate::i18n::t("err_image_save"),
                output_path.display()
            )
        })?;
        "image/jpeg"
    } else {
        img.write_to(&mut buf, ImageFormat::Png)?;
        "image/png"
    };

    let b64 = base64_encode(&buf.into_inner());
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n  <image width=\"{w}\" height=\"{h}\" href=\"data:{mime};base64,{b64}\"/>\n</svg>\n",
        w = width,
        h = height,
        mime = mime,
        b64 = b64
    );
    fs::write(output_path, svg)?;
    Ok(())
}
