use anyhow::{Context, Result, bail};
use image::{
    DynamicImage, GenericImageView, ImageDecoder, ImageEncoder, ImageFormat, RgbImage,
    codecs::{avif::AvifEncoder, jpeg::JpegEncoder},
    imageops,
};
use std::fs::{self, File};
use std::io::{BufRead, Seek};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub use crate::converter::{
    claim_output_path, determine_output_path, determine_suffixed_output_path, ensure_parent_dir,
    get_output_dir,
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
    let mut rgb = RgbImage::new(w, h);
    for (x, y, px) in rgba.enumerate_pixels() {
        let a = px[3] as u16;
        let inv_a = 255 - a;
        let r = ((px[0] as u16 * a + 255 * inv_a + 127) / 255) as u8;
        let g = ((px[1] as u16 * a + 255 * inv_a + 127) / 255) as u8;
        let b = ((px[2] as u16 * a + 255 * inv_a + 127) / 255) as u8;
        rgb.put_pixel(x, y, image::Rgb([r, g, b]));
    }
    rgb
}

fn encode_avif_with_quality<W: std::io::Write>(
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
            .context("AVIF kodlama hatası")?;
    } else {
        let rgb = img.to_rgb8();
        encoder
            .write_image(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .context("AVIF kodlama hatası")?;
    }
    Ok(())
}

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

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

/// JXL, SVG ve standart görselleri açmak için birleşik resim yükleyici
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
                e.context("djxl komutu çalıştırılamadı")
            }
        })?;

        if !output.status.success() {
            bail!(
                "{}: {}",
                crate::i18n::t("err_jxl_decode"),
                input_path.display()
            );
        }

        image::load_from_memory(&output.stdout).with_context(|| "djxl çıktısı bellekten okunamadı")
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
                    .with_context(|| "SVG rasterleştirici (magick veya convert) çalıştırılamadı")?
            }
        };

        if !output.status.success() {
            bail!(
                "{}: {}",
                crate::i18n::t("err_svg_rasterize"),
                input_path.display()
            );
        }

        image::load_from_memory(&output.stdout)
            .with_context(|| "SVG raster çıktısı bellekten okunamadı")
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
                crate::process::run_tracked_output(&mut convert_cmd).with_context(
                    || "AVIF/HEIC/HEIF okuyucu (magick veya convert) çalıştırılamadı",
                )?
            }
        };

        if !output.status.success() {
            bail!(
                "{}: {}",
                crate::i18n::t("err_heic_decode"),
                input_path.display()
            );
        }

        image::load_from_memory(&output.stdout)
            .with_context(|| "AVIF/HEIC/HEIF çıktısı bellekten okunamadı")
    } else {
        let file = File::open(input_path)
            .with_context(|| format!("Görsel açılamadı: {}", input_path.display()))?;
        decode_with_orientation(std::io::BufReader::new(file))
            .with_context(|| format!("Görsel açılamadı: {}", input_path.display()))
    }
}

/// EXIF yön etiketini uygulayarak görseli çözer.
///
/// `image` crate yön etiketini otomatik uygulamaz; uygulanmazsa telefon
/// fotoğrafları 90° yanlış görünür. Yön, çözücüden okunup piksele gömülür.
fn decode_with_orientation<R>(reader: R) -> Result<DynamicImage>
where
    R: BufRead + Seek,
{
    let reader = image::ImageReader::new(reader)
        .with_guessed_format()
        .context("Görsel formatı tanınamadı")?;
    let mut decoder = reader
        .into_decoder()
        .context("Görsel çözücü başlatılamadı")?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).context("Görsel çözülemedi")?;
    img.apply_orientation(orientation);
    Ok(img)
}

fn image_needs_orientation_bake(input_path: &Path) -> bool {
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
    let target_lower = target_ext.to_lowercase();

    // JPEG XL (.jxl): use the standard output naming policy (collisions still get _2, _3...).
    if target_lower == "jxl" {
        let candidate = determine_output_path(input_path, &target_lower, custom_output_dir);
        let output_path = claim_output_path(candidate);
        return convert_to_jxl(input_path, &output_path, quality, lossless);
    }

    let output_path = claim_output_path(determine_output_path(
        input_path,
        &target_lower,
        custom_output_dir,
    ));
    ensure_parent_dir(&output_path)?;

    // SVG (.svg) - Sistemde potrace varsa gerçek vektörizasyon (tracing), yoksa ImageMagick ile gömme.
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
            let im_res = crate::converter::run_imagemagick(&[
                im_input.as_os_str(),
                std::ffi::OsStr::new("-auto-orient"),
                pending.path().as_os_str(),
            ]);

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

        return pending.commit();
    }

    // HEIC / HEIF (.heic, .heif)
    if target_lower == "heic" || target_lower == "heif" {
        let pending = crate::converter::PendingOutput::new(&output_path);
        let q_str = quality.unwrap_or(85).to_string();
        let im_input = crate::converter::im_input_arg(input_path);
        let res = crate::converter::run_imagemagick(&[
            im_input.as_os_str(),
            std::ffi::OsStr::new("-auto-orient"),
            std::ffi::OsStr::new("-quality"),
            std::ffi::OsStr::new(&q_str),
            pending.path().as_os_str(),
        ]);
        match res {
            Ok(()) if pending.path().exists() => return pending.commit(),
            Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
            _ => {}
        }
        bail!(
            "{}: {}",
            crate::i18n::t("err_heic_convert"),
            input_path.display()
        );
    }

    let format = parse_image_format(&target_lower)
        .with_context(|| format!("Desteklenmeyen görsel formatı: {}", target_lower))?;

    match format {
        ImageFormat::WebP => {
            if !lossless {
                let pending = crate::converter::PendingOutput::new(&output_path);
                let q_str = quality.unwrap_or(82).to_string();
                let im_input = crate::converter::im_input_arg(input_path);
                let res = crate::converter::run_imagemagick(&[
                    im_input.as_os_str(),
                    std::ffi::OsStr::new("-auto-orient"),
                    std::ffi::OsStr::new("-quality"),
                    std::ffi::OsStr::new(&q_str),
                    pending.path().as_os_str(),
                ]);
                match res {
                    Ok(()) if pending.path().exists() => return pending.commit(),
                    Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
                    _ => {}
                }
                crate::logger::warn(
                    "ImageMagick WebP encoding unavailable; falling back to lossless built-in WebP encoder",
                );
            }
            let img = open_dynamic_image(input_path)?;
            crate::converter::write_file_atomic(&output_path, |writer| {
                img.write_to(writer, ImageFormat::WebP)
                    .context("WebP kaydetme hatası")?;
                Ok(())
            })?;
        }
        ImageFormat::Png => {
            let img = open_dynamic_image(input_path)?;
            return write_atomic_with_post(&output_path, true, |writer| {
                img.write_to(writer, ImageFormat::Png)
                    .with_context(|| format!("Görsel kaydedilemedi: {}", output_path.display()))?;
                Ok(())
            });
        }
        ImageFormat::Ico => {
            let pending = crate::converter::PendingOutput::new(&output_path);
            let im_input = imagemagick_first_frame_arg(input_path);
            let res = crate::converter::run_imagemagick(&[
                im_input.as_os_str(),
                std::ffi::OsStr::new("-auto-orient"),
                std::ffi::OsStr::new("-resize"),
                std::ffi::OsStr::new("256x256>"),
                pending.path().as_os_str(),
            ]);
            match res {
                Ok(()) if pending.path().exists() => return pending.commit(),
                Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
                _ => {}
            }
            let img = open_dynamic_image(input_path)?;
            let resized = if img.width() > 256 || img.height() > 256 {
                img.resize(256, 256, image::imageops::FilterType::Lanczos3)
            } else {
                img
            };
            crate::converter::write_file_atomic(&output_path, |writer| {
                resized
                    .write_to(writer, ImageFormat::Ico)
                    .with_context(|| {
                        format!("ICO formatında kaydedilemedi: {}", output_path.display())
                    })?;
                Ok(())
            })?;
        }
        ImageFormat::Bmp => {
            let pending = crate::converter::PendingOutput::new(&output_path);
            let im_input = imagemagick_first_frame_arg(input_path);
            let res = crate::converter::run_imagemagick(&[
                im_input.as_os_str(),
                std::ffi::OsStr::new("-auto-orient"),
                pending.path().as_os_str(),
            ]);
            match res {
                Ok(()) if pending.path().exists() => return pending.commit(),
                Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
                _ => {}
            }
            let img = open_dynamic_image(input_path)?;
            crate::converter::write_file_atomic(&output_path, |writer| {
                img.write_to(writer, ImageFormat::Bmp).with_context(|| {
                    format!("BMP formatında kaydedilemedi: {}", output_path.display())
                })?;
                Ok(())
            })?;
        }
        ImageFormat::Jpeg => {
            let img = open_dynamic_image(input_path)?;
            let q = quality.unwrap_or(85).clamp(1, 100);
            let rgb = flatten_to_rgb8(&img);
            crate::converter::write_file_atomic(&output_path, |writer| {
                let mut encoder = JpegEncoder::new_with_quality(writer, q);
                encoder.encode_image(&rgb).context("JPEG kodlama hatası")?;
                Ok(())
            })?;
        }
        ImageFormat::Avif => {
            let img = open_dynamic_image(input_path)?;
            let q = quality.unwrap_or(80).clamp(1, 100);
            crate::converter::write_file_atomic(&output_path, |writer| {
                encode_avif_with_quality(&img, q, writer)
            })?;
        }
        _ => {
            let img = open_dynamic_image(input_path)?;
            crate::converter::write_file_atomic(&output_path, |writer| {
                img.write_to(writer, format)
                    .with_context(|| format!("Görsel kaydedilemedi: {}", output_path.display()))?;
                Ok(())
            })?;
        }
    }

    Ok(output_path)
}

fn imagemagick_first_frame_arg(input_path: &Path) -> std::ffi::OsString {
    let mut os = crate::converter::im_input_arg(input_path);
    let is_multiframe = input_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "gif" | "tif" | "tiff" | "ico"
            )
        });
    if is_multiframe {
        os.push("[0]");
    }
    os
}

fn optimize_png_with_oxipng(path: &Path) -> Result<()> {
    optimize_png_with_oxipng_with(path, crate::process::global_job_control())
}

fn optimize_png_with_oxipng_with(path: &Path, ctrl: &crate::process::JobControl) -> Result<()> {
    if ctrl.is_cancelled() {
        return Err(crate::process::cancelled_error());
    }
    if !crate::deps::command_exists("oxipng") {
        return Ok(());
    }
    let safe_path = crate::converter::sanitize_cli_path(path);
    let mut cmd = Command::new("oxipng");
    cmd.args(["-o", "2", "--strip", "safe", "--quiet"])
        .arg(&safe_path)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Err(err) = crate::process::run_tracked_status_with(ctrl, &mut cmd)
        && crate::process::is_cancelled_error(&err)
    {
        return Err(err);
    }
    Ok(())
}

fn write_atomic_with_post<F>(output_path: &Path, optimize_png: bool, write: F) -> Result<PathBuf>
where
    F: FnOnce(&mut std::io::BufWriter<File>) -> Result<()>,
{
    write_atomic_with_post_with(
        output_path,
        optimize_png,
        crate::process::global_job_control(),
        write,
    )
}

fn write_atomic_with_post_with<F>(
    output_path: &Path,
    optimize_png: bool,
    ctrl: &crate::process::JobControl,
    write: F,
) -> Result<PathBuf>
where
    F: FnOnce(&mut std::io::BufWriter<File>) -> Result<()>,
{
    use std::io::Write;

    let pending = crate::converter::PendingOutput::new(output_path);
    {
        let file = File::create(pending.path())
            .with_context(|| format!("Dosya oluşturulamadı: {}", pending.path().display()))?;
        let mut writer = std::io::BufWriter::with_capacity(64 * 1024, file);
        write(&mut writer)?;
        writer.flush().context("Tampon diske yazılamadı")?;
    }
    if optimize_png {
        optimize_png_with_oxipng_with(pending.path(), ctrl)?;
    }
    pending.commit()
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

fn convert_to_jxl(
    input_path: &Path,
    output_path: &Path,
    quality: Option<u8>,
    lossless: bool,
) -> Result<PathBuf> {
    ensure_parent_dir(output_path)?;
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_native_cjxl = matches!(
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
        let guard = TempFileGuard(temp_png.clone());
        let img = open_dynamic_image(input_path)?;
        img.save_with_format(&temp_png, ImageFormat::Png)?;
        (Some(guard), temp_png)
    };

    let pending = crate::converter::PendingOutput::new(output_path);
    let mut cmd = Command::new("cjxl");
    cmd.arg(&cjxl_input).arg(pending.path());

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

    pending.commit()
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
        encoder.encode_image(&rgb).context("JPEG kodlama hatası")?;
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

pub fn encode_webp_optimized(
    input_path: &Path,
    quality: Option<u8>,
    custom_output_dir: Option<&Path>,
    suffix: &str,
) -> Result<PathBuf> {
    encode_webp_optimized_with(input_path, quality, custom_output_dir, suffix, |args| {
        crate::converter::run_imagemagick(args)
    })
}

fn encode_webp_optimized_with<R>(
    input_path: &Path,
    quality: Option<u8>,
    custom_output_dir: Option<&Path>,
    suffix: &str,
    run_im: R,
) -> Result<PathBuf>
where
    R: FnOnce(&[&std::ffi::OsStr]) -> Result<()>,
{
    let output_path = claim_output_path(determine_suffixed_output_path(
        input_path,
        suffix,
        "webp",
        custom_output_dir,
    ));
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
        return pending.commit();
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
                let guard = TempFileGuard(temp_png.clone());
                let img = open_dynamic_image(input_path)?;
                img.save_with_format(&temp_png, ImageFormat::Png)?;
                (Some(guard), temp_png)
            } else {
                (None, crate::converter::sanitize_cli_path(input_path))
            };
        let mut cmd = Command::new("cwebp");
        cmd.args(["-q", &q_str, "-mt"])
            .arg(&cwebp_input)
            .arg("-o")
            .arg(pending.path())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let status = crate::process::run_tracked_status(&mut cmd);
        match status {
            Ok(st) if st.success() && pending.path().exists() => return pending.commit(),
            Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
            _ => {}
        }
    }

    bail!("Kayıplı WebP sıkıştırma için ImageMagick (magick/convert) veya cwebp kurulu olmalıdır")
}

pub fn compress_image(
    input_path: &Path,
    quality: Option<u8>,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    encode_webp_optimized(input_path, quality, custom_output_dir, "compressed")
}

pub fn web_optimize_image(input_path: &Path, custom_output_dir: Option<&Path>) -> Result<PathBuf> {
    encode_webp_optimized(input_path, Some(82), custom_output_dir, "web")
}

pub fn strip_metadata(input_path: &Path, custom_output_dir: Option<&Path>) -> Result<PathBuf> {
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_lowercase();

    let output_path = claim_output_path(determine_suffixed_output_path(
        input_path,
        "clean",
        &ext,
        custom_output_dir,
    ));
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
        let _guard = TempFileGuard(temp_png.clone());

        let mut cmd = Command::new("djxl");
        cmd.arg(crate::converter::sanitize_cli_path(input_path))
            .arg(&temp_png)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let status = crate::process::run_tracked_status(&mut cmd).map_err(|e| {
            if crate::process::is_cancelled_error(&e) {
                e
            } else {
                e.context("djxl komutu çalıştırılamadı (JXL metadata temizleme)")
            }
        })?;
        if !status.success() || !temp_png.exists() {
            bail!("{}", crate::i18n::t("err_jxl_decode"));
        }
        return convert_to_jxl(&temp_png, &output_path, None, true);
    }

    // ImageMagick ile -auto-orient uygulayarak EXIF yönünü piksele göm, ardından tüm etiketleri temizle!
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
        return pending.commit();
    }

    // Yedek: Yerel bellek içi kodlama
    let Some(fmt) = parse_image_format(&ext) else {
        bail!("Desteklenmeyen hedef formatı: .{}", ext);
    };
    let img = open_dynamic_image(input_path)?;
    write_atomic_with_post(&output_path, fmt == ImageFormat::Png, |writer| {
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
    })?;

    Ok(output_path)
}

pub fn resize_image(
    input_path: &Path,
    spec: &crate::converter::ResizeSpec,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_lowercase();
    let out_ext = if ext == "svg" { "png" } else { ext.as_str() };

    let output_path = claim_output_path(determine_suffixed_output_path(
        input_path,
        "resized",
        out_ext,
        custom_output_dir,
    ));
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
            return pending.commit();
        }
    }

    let img = open_dynamic_image(input_path)?;
    let (w, h) = img.dimensions();
    let (new_w, new_h) = compute_resize_dimensions(w, h, spec);
    let resized = img.resize(new_w, new_h, imageops::FilterType::Lanczos3);

    if out_ext == "jxl" {
        // Resized görseli geçici PNG yapıp cjxl ile dönüştür.
        // Sayaç, paralel batch'te aynı PID'nin dosyayı ezmesini engeller.
        static RESIZE_TEMP_COUNTER: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let counter = RESIZE_TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temp_png = std::env::temp_dir().join(format!(
            "konvert_resize_{}_{}.png",
            std::process::id(),
            counter
        ));
        let _guard = TempFileGuard(temp_png.clone());
        resized.save_with_format(&temp_png, ImageFormat::Png)?;
        return convert_to_jxl(&temp_png, &output_path, None, false);
    }

    let Some(fmt) = parse_image_format(out_ext) else {
        bail!("Desteklenmeyen hedef formatı: .{}", out_ext);
    };
    write_atomic_with_post(&output_path, fmt == ImageFormat::Png, |writer| {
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
    })?;

    Ok(output_path)
}

fn write_dynamic_image_to_path(
    img: &DynamicImage,
    output_path: &Path,
    out_ext: &str,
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
        let _guard = TempFileGuard(temp_png.clone());
        img.save_with_format(&temp_png, ImageFormat::Png)?;
        convert_to_jxl(&temp_png, output_path, None, false)?;
        return Ok(());
    }

    let Some(fmt) = parse_image_format(out_ext) else {
        bail!("Desteklenmeyen hedef formatı: .{}", out_ext);
    };
    write_atomic_with_post(output_path, fmt == ImageFormat::Png, |writer| {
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
    })?;
    Ok(())
}

fn transform_image_with_im_fallback<F>(
    input_path: &Path,
    suffix: &str,
    custom_output_dir: Option<&Path>,
    im_op_args: &[&str],
    in_memory_op: F,
) -> Result<PathBuf>
where
    F: FnOnce(DynamicImage) -> DynamicImage,
{
    transform_image_with_im_runner(
        input_path,
        suffix,
        custom_output_dir,
        im_op_args,
        |args| crate::converter::run_imagemagick(args),
        in_memory_op,
    )
}

fn transform_image_with_im_runner<F, R>(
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
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_lowercase();
    let out_ext = if ext == "svg" { "png" } else { ext.as_str() };

    let output_path = claim_output_path(determine_suffixed_output_path(
        input_path,
        suffix,
        out_ext,
        custom_output_dir,
    ));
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
                return pending.commit();
            }
            Ok(()) => {
                if matches!(ext.as_str(), "svg" | "heic" | "heif") {
                    bail!(
                        "ImageMagick çıktı dosyasını oluşturamadı: {}",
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
    write_dynamic_image_to_path(&transformed, &output_path, out_ext)?;
    Ok(output_path)
}

/// Rotates an image clockwise by 90, 180, or 270 degrees into `<stem>_rotated_<deg>.<ext>`.
pub fn rotate_image(
    input_path: &Path,
    angle: crate::converter::RotateAngle,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    let suffix = format!("rotated_{}", angle.degrees());
    let deg_str = angle.degrees().to_string();
    transform_image_with_im_fallback(
        input_path,
        &suffix,
        custom_output_dir,
        &["-rotate", &deg_str],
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
    let im_flag = match axis {
        crate::converter::FlipAxis::Horizontal => "-flop",
        crate::converter::FlipAxis::Vertical => "-flip",
    };
    transform_image_with_im_fallback(
        input_path,
        axis.suffix(),
        custom_output_dir,
        &[im_flag],
        |img| match axis {
            crate::converter::FlipAxis::Horizontal => img.fliph(),
            crate::converter::FlipAxis::Vertical => img.flipv(),
        },
    )
}

fn copy_to_clipboard_best_effort(text: &str) -> bool {
    use std::io::Write;
    let candidates: &[(&str, &[&str])] = &[
        ("wl-copy", &[]),
        ("xclip", &["-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--input"]),
    ];
    for &(cmd_name, args) in candidates {
        if !crate::deps::command_exists(cmd_name) {
            continue;
        }
        let Ok(mut child) = Command::new(cmd_name)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        if let Ok(status) = child.wait()
            && status.success()
        {
            return true;
        }
    }
    false
}

/// Decodes QR code(s) from an image offline using `rqrr`, prints the payload to stdout,
/// and copies it to the system clipboard (via `wl-copy` / `xclip` / `xsel`) if available.
pub fn decode_qr_image(input_path: &Path) -> Result<String> {
    if !input_path.exists() {
        bail!(
            "{}: {}",
            crate::i18n::t("err_input_not_found"),
            input_path.display()
        );
    }

    let img = open_dynamic_image(input_path)?;
    let luma = img.to_luma8();
    let (w, h) = (luma.width() as usize, luma.height() as usize);
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| {
        luma.get_pixel(x as u32, y as u32)[0]
    });
    let grids = prepared.detect_grids();
    let mut payloads = Vec::new();
    for grid in grids {
        if let Ok((_, content)) = grid.decode()
            && !content.is_empty()
        {
            payloads.push(content);
        }
    }

    if payloads.is_empty() {
        bail!("No QR code found in {}", input_path.display());
    }

    let combined = payloads.join("\n");
    println!("{}", combined);
    let _ = copy_to_clipboard_best_effort(&combined);
    Ok(combined)
}

fn build_gs_merge_command(inputs: &[PathBuf], output_path: &Path) -> Command {
    let safe_out = crate::converter::sanitize_cli_path(output_path);
    let out_escaped = safe_out.to_string_lossy().replace('%', "%%");
    let mut cmd = Command::new("gs");
    cmd.args(["-dSAFER", "-dBATCH", "-dNOPAUSE", "-q", "-sDEVICE=pdfwrite"]);
    cmd.arg(format!("-sOutputFile={}", out_escaped));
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
    let output_path = claim_output_path(target_dir.join(format!("{}_merged.pdf", first_stem)));
    ensure_parent_dir(&output_path)?;

    let pending = crate::converter::PendingOutput::new(&output_path);

    // Girdilerin tamamı PDF ise ImageMagick yerine doğrudan Ghostscript kullan (policy.xml engeline takılmaz).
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
                e.context("Ghostscript (gs) çalıştırılamadı")
            }
        })?;
        if !status.success() {
            bail!("{}", crate::i18n::t("err_gs_merge_pdf"));
        }
        return pending.commit();
    }

    // Yüzlerce dosya varsa ARG_MAX ve ImageMagick bellek sınırını aşmamak için 50'şerli parçalar halinde birleştir.
    if safe_images.len() > 50 {
        eprintln!(
            "Konvert: {} dosya tespit edildi; bellek ve argüman sınırını korumak için 50'şerli parçalar halinde birleştiriliyor...",
            safe_images.len()
        );
        static CHUNK_DIR_COUNTER: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let chunk_id = CHUNK_DIR_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temp_path = std::env::temp_dir().join(format!(
            "konvert_merge_chunks_{}_{}",
            std::process::id(),
            chunk_id
        ));
        std::fs::create_dir_all(&temp_path).context("Geçici klasör oluşturulamadı")?;

        struct TempChunkDir(PathBuf);
        impl Drop for TempChunkDir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _guard = TempChunkDir(temp_path.clone());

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
                    e.context(format!("{}. parça PDF'e dönüştürülemedi", i + 1))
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
                    e.context("Ghostscript çalıştırılamadı")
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
                    e.context("Parça PDF'leri birleştirilemedi")
                }
            })?;
        }
        return pending.commit();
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
            e.context("Görseller PDF olarak birleştirilemedi")
        }
    })?;

    pending.commit()
}

pub fn image_to_pdf(input_path: &Path, custom_output_dir: Option<&Path>) -> Result<PathBuf> {
    let output_path =
        claim_output_path(determine_output_path(input_path, "pdf", custom_output_dir));
    ensure_parent_dir(&output_path)?;

    let pending = crate::converter::PendingOutput::new(&output_path);
    let im_input = crate::converter::im_input_arg(input_path);
    let args = [
        im_input,
        std::ffi::OsStr::new("-auto-orient").to_os_string(),
        pending.path().as_os_str().to_os_string(),
    ];

    crate::converter::run_imagemagick(&args).map_err(|e| {
        if crate::process::is_cancelled_error(&e) {
            e
        } else {
            e.context("Görsel PDF'e dönüştürülemedi")
        }
    })?;

    pending.commit()
}

pub fn compress_image_to_size(
    input_path: &Path,
    target_bytes: u64,
    custom_output_dir: Option<&Path>,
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

    // Kayıpsız / vektör / palet formatları kaliteyle küçülmez; hedef küçükse WebP formatına geç
    let target_ext = if matches!(
        ext.as_str(),
        "png" | "bmp" | "tiff" | "tif" | "qoi" | "svg" | "ico" | "gif"
    ) && current_bytes > target_bytes
    {
        "webp"
    } else {
        &ext
    };

    let suffix = match target_bytes {
        bytes if bytes == 20 * 1024 * 1024 => "20mb",
        bytes if bytes == 8 * 1024 * 1024 => "8mb",
        bytes if bytes == 25 * 1024 * 1024 => "25mb",
        _ => "target",
    };
    let output_path = claim_output_path(determine_suffixed_output_path(
        input_path,
        suffix,
        target_ext,
        custom_output_dir,
    ));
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

    // Tek geçişli boyut hedefleme (-define jpeg:extent / webp:target-size)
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
            return pending.commit();
        }
    }

    // Yedek: ölçek basamakları içinde ikili arama ile en yüksek kaliteli sonucu bul
    let scales = [None, Some("75%"), Some("50%"), Some("35%")];
    for scale in scales {
        let high_opt = try_encode(scale, Some(82), None);
        if crate::process::is_job_cancelled() {
            return Err(crate::process::cancelled_error());
        }
        if let Some(len) = high_opt
            && len <= target_bytes
        {
            return pending.commit();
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
                return pending.commit();
            }
        }
    }

    // Hedefe ulaşılamadı: geçici dosya drop ile silinir, mevcut çıktı (varsa) korunur.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_image_format() {
        assert_eq!(parse_image_format("png"), Some(ImageFormat::Png));
        assert_eq!(parse_image_format("jpg"), Some(ImageFormat::Jpeg));
        assert_eq!(parse_image_format("webp"), Some(ImageFormat::WebP));
        assert_eq!(parse_image_format("bmp"), Some(ImageFormat::Bmp));
        assert_eq!(parse_image_format("ico"), Some(ImageFormat::Ico));
        assert_eq!(parse_image_format("unknown"), None);
    }

    #[test]
    fn test_is_supported_image_target() {
        assert!(is_supported_image_target("png"));
        assert!(is_supported_image_target("webp"));
        assert!(is_supported_image_target("jxl"));
        assert_eq!(jxl_quality_to_distance(100), 0.0);
        assert!((jxl_quality_to_distance(90) - 1.0).abs() < 1e-6);
        assert!((jxl_quality_to_distance(85) - 1.45).abs() < 1e-6);
        assert!(jxl_quality_to_distance(10) > 6.4 && jxl_quality_to_distance(10) <= 15.0);
        assert!(is_supported_image_target("svg"));
        assert!(is_supported_image_target("ico"));
        assert!(is_supported_image_target("heic"));
        assert!(is_supported_image_target("bmp"));
        assert!(!is_supported_image_target("mp4"));
        assert!(!is_supported_image_target("pdf"));
    }

    #[test]
    fn test_determine_output_path() {
        let input = Path::new("/test/path/image.jpg");
        let out = determine_output_path(input, "webp", None);
        assert_eq!(out, PathBuf::from("/test/path/image.webp"));

        let custom_dir = Path::new("/custom/out");
        let out_custom = determine_output_path(input, "png", Some(custom_dir));
        assert_eq!(out_custom, PathBuf::from("/custom/out/image.png"));
    }

    #[test]
    fn test_determine_output_path_same_extension() {
        let input = Path::new("/test/path/image.jpg");
        let out = determine_output_path(input, "jpg", None);
        assert_eq!(out, PathBuf::from("/test/path/image_konvert.jpg"));
    }

    #[test]
    fn test_rgba_to_rgb_conversion_safety() {
        let rgba = image::RgbaImage::new(10, 10);
        let dyn_img = DynamicImage::ImageRgba8(rgba);
        let rgb = dyn_img.to_rgb8();
        assert_eq!(rgb.width(), 10);
        assert_eq!(rgb.height(), 10);
    }

    fn jpeg_with_exif_orientation(width: u32, height: u32, orientation: u16) -> Vec<u8> {
        let img = RgbImage::new(width, height);
        let mut jpeg_bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg_bytes, 90)
            .encode_image(&img)
            .unwrap();
        assert!(jpeg_bytes.starts_with(&[0xFF, 0xD8]));

        // Build APP1 EXIF segment: "Exif\0\0" + TIFF LE header + 1 IFD entry (Orientation tag 0x0112)
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II"); // little-endian
        tiff.extend_from_slice(&42u16.to_le_bytes()); // TIFF magic 0x002A
        tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 offset = 8
        tiff.extend_from_slice(&1u16.to_le_bytes()); // 1 IFD entry
        tiff.extend_from_slice(&0x0112u16.to_le_bytes()); // Tag: Orientation
        tiff.extend_from_slice(&3u16.to_le_bytes()); // Type: SHORT (3)
        tiff.extend_from_slice(&1u32.to_le_bytes()); // Count: 1
        tiff.extend_from_slice(&orientation.to_le_bytes()); // Value (u16 in 4-byte field)
        tiff.extend_from_slice(&0u16.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes()); // Next IFD offset = 0

        let mut app1 = Vec::new();
        app1.extend_from_slice(&[0xFF, 0xE1]);
        let seg_len = (2 + 6 + tiff.len()) as u16;
        app1.extend_from_slice(&seg_len.to_be_bytes());
        app1.extend_from_slice(b"Exif\0\0");
        app1.extend_from_slice(&tiff);

        let mut out = Vec::with_capacity(jpeg_bytes.len() + app1.len());
        out.extend_from_slice(&jpeg_bytes[..2]);
        out.extend_from_slice(&app1);
        out.extend_from_slice(&jpeg_bytes[2..]);
        out
    }

    #[test]
    fn test_decode_applies_exif_orientation() {
        // 200x100, Orientation=6 (90° CW) -> piksel boyutu 100x200 olmalı.
        let bytes = jpeg_with_exif_orientation(200, 100, 6);
        let img = decode_with_orientation(std::io::Cursor::new(&bytes[..])).unwrap();
        assert_eq!(img.dimensions(), (100, 200));
    }

    fn unique_test_dir(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "konvert_img_test_{}_{}_{}",
            tag,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_image_to_pdf_creates_pdf() {
        let temp_dir = unique_test_dir("to_pdf");
        let test_img = temp_dir.join("test_to_pdf.png");
        let img = DynamicImage::new_rgb8(10, 10);
        img.save(&test_img).unwrap();

        if crate::deps::imagemagick_available() {
            let res = image_to_pdf(&test_img, None);
            if let Ok(pdf_path) = res {
                assert!(pdf_path.exists());
                assert_eq!(pdf_path.extension().and_then(|e| e.to_str()), Some("pdf"));
            }
        }
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_merge_pdfs_via_gs_when_all_inputs_are_pdf() {
        if !crate::deps::command_exists("gs") {
            return;
        }
        let temp_dir = unique_test_dir("merge_pdfs");
        let img1 = temp_dir.join("merge_a.png");
        let img2 = temp_dir.join("merge_b.png");
        let _ = ::image::DynamicImage::new_rgb8(10, 10).save(&img1);
        let _ = ::image::DynamicImage::new_rgb8(10, 10).save(&img2);

        if crate::deps::imagemagick_available() {
            let pdf1 = image_to_pdf(&img1, None).unwrap();
            let pdf2 = image_to_pdf(&img2, None).unwrap();

            let merged = merge_images_to_pdf(&[pdf1.clone(), pdf2.clone()], None).unwrap();
            assert!(merged.exists());
            assert_eq!(merged.extension().and_then(|e| e.to_str()), Some("pdf"));
        }

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_compress_image_to_size_size_guards() {
        let temp_dir = unique_test_dir("size_guards");
        let test_file = temp_dir.join("small.jpg");
        std::fs::write(&test_file, b"fake small image data").unwrap();

        // 8MB hedef boyutu, dosya çok küçük -> hata vermeli
        let res = compress_image_to_size(&test_file, 8 * 1024 * 1024, None);
        assert!(res.is_err());
        let err_msg = res.unwrap_err().to_string();
        assert!(err_msg.contains("zaten hedef boyuttan") || err_msg.contains("already smaller"));

        // 0 hedef boyutu -> hata vermeli
        let res_zero = compress_image_to_size(&test_file, 0, None);
        assert!(res_zero.is_err());

        // Boş dosya -> hata vermeli
        let empty_file = temp_dir.join("empty.jpg");
        std::fs::write(&empty_file, b"").unwrap();
        let res_empty = compress_image_to_size(&empty_file, 8 * 1024 * 1024, None);
        assert!(res_empty.is_err());
        let err_empty = res_empty.unwrap_err().to_string();
        assert!(
            err_empty.contains("boş")
                || err_empty.contains("okunamadı")
                || err_empty.contains("empty")
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_convert_image_to_svg_vectorization_or_fallback() {
        let temp_dir = std::env::temp_dir();
        let unique_id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let test_png = temp_dir.join(format!(
            "konvert_test_vector_{}_{}.png",
            std::process::id(),
            unique_id
        ));
        let img = ::image::DynamicImage::new_rgb8(32, 32);
        img.save(&test_png).expect("Failed to save test PNG");

        let svg_res = convert_image(&test_png, "svg", None, false, None);
        assert!(
            svg_res.is_ok(),
            "SVG conversion failed: {:?}",
            svg_res.err()
        );

        let svg_path = svg_res.unwrap();
        assert!(svg_path.exists());
        assert_eq!(svg_path.extension().and_then(|e| e.to_str()), Some("svg"));

        let content = std::fs::read_to_string(&svg_path).expect("Failed to read generated SVG");
        assert!(content.contains("<svg") || content.contains("SVG"));

        let _ = std::fs::remove_file(&test_png);
        let _ = std::fs::remove_file(&svg_path);
    }

    #[test]
    fn test_build_gs_merge_command_uses_safer_and_sanitizes_dash() {
        let cmd = build_gs_merge_command(
            &[PathBuf::from("-dNOSAFER"), PathBuf::from("doc.pdf")],
            Path::new("/tmp/out.pdf"),
        );
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"-dSAFER".to_string()));
        assert!(args.contains(&"-f".to_string()));
        assert!(args.contains(&"./-dNOSAFER".to_string()));
        assert!(!args.contains(&"-dNOSAFER".to_string()));
    }

    #[test]
    fn test_avif_decode_and_convert_if_imagemagick_present() {
        if !crate::deps::imagemagick_available() {
            return;
        }
        let temp_dir = std::env::temp_dir();
        let unique_id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let src_png = temp_dir.join(format!(
            "konvert_avif_src_{}_{}.png",
            std::process::id(),
            unique_id
        ));
        let avif_file = temp_dir.join(format!(
            "konvert_avif_in_{}_{}.avif",
            std::process::id(),
            unique_id
        ));

        let img = ::image::DynamicImage::new_rgb8(32, 32);
        img.save(&src_png).expect("save src png");
        if crate::converter::run_imagemagick(&[src_png.as_os_str(), avif_file.as_os_str()]).is_ok()
            && avif_file.exists()
        {
            let png_res = convert_image(&avif_file, "png", Some(85), false, None);
            assert!(
                png_res.is_ok(),
                "AVIF -> PNG decode failed: {:?}",
                png_res.err()
            );
            if let Ok(p) = png_res {
                let _ = std::fs::remove_file(p);
            }
        }
        let _ = std::fs::remove_file(&src_png);
        let _ = std::fs::remove_file(&avif_file);
    }

    #[test]
    fn test_flatten_to_rgb8_blends_alpha_over_white() {
        let mut rgba = image::RgbaImage::new(3, 1);
        rgba.put_pixel(0, 0, image::Rgba([0, 0, 0, 0]));
        rgba.put_pixel(1, 0, image::Rgba([200, 0, 0, 128]));
        rgba.put_pixel(2, 0, image::Rgba([255, 0, 0, 128]));
        let rgb = flatten_to_rgb8(&DynamicImage::ImageRgba8(rgba));
        assert_eq!(rgb.get_pixel(0, 0).0, [255, 255, 255]);
        let blended = rgb.get_pixel(1, 0).0;
        assert!(blended[0] > 210 && blended[1] > 110 && blended[2] > 110);
        let red_50 = rgb.get_pixel(2, 0).0;
        assert_eq!(red_50[0], 255);
        assert!((126..=129).contains(&red_50[1]));
        assert!((126..=129).contains(&red_50[2]));
    }

    #[test]
    fn test_compute_resize_dimensions_respects_both_bounds() {
        assert_eq!(
            compute_resize_dimensions(1920, 1440, &crate::converter::ResizeSpec::Fit1080p),
            (1440, 1080)
        );
        assert_eq!(
            compute_resize_dimensions(1440, 1920, &crate::converter::ResizeSpec::Fit1080p),
            (810, 1080)
        );
        assert_eq!(
            compute_resize_dimensions(6000, 4000, &crate::converter::ResizeSpec::Fit1080p),
            (1620, 1080)
        );
        assert_eq!(
            compute_resize_dimensions(4000, 6000, &crate::converter::ResizeSpec::Fit1080p),
            (720, 1080)
        );
        assert_eq!(
            compute_resize_dimensions(3840, 2160, &crate::converter::ResizeSpec::Fit1080p),
            (1920, 1080)
        );
        assert_eq!(
            compute_resize_dimensions(1080, 1920, &crate::converter::ResizeSpec::Fit1080p),
            (608, 1080)
        );
        assert_eq!(
            compute_resize_dimensions(800, 600, &crate::converter::ResizeSpec::Fit1080p),
            (800, 600)
        );
    }

    #[test]
    fn test_rotate_and_flip_image_dimensions_and_pixels() {
        let dir = unique_test_dir("rotate_flip");
        let src = dir.join("asym.png");
        let mut img = image::RgbaImage::new(20, 10);
        // Mark top-left pixel red, rest blue
        for p in img.pixels_mut() {
            *p = image::Rgba([0, 0, 255, 255]);
        }
        img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        DynamicImage::ImageRgba8(img).save(&src).unwrap();

        let rot90 = rotate_image(&src, crate::converter::RotateAngle::Deg90, None).unwrap();
        assert_eq!(
            rot90.file_name().and_then(|s| s.to_str()),
            Some("asym_rotated_90.png")
        );
        let d90 = image::open(&rot90).unwrap();
        assert_eq!(d90.dimensions(), (10, 20));
        // Top-left (0,0) rotated 90 CW moves to top-right (9, 0)
        assert_eq!(d90.get_pixel(9, 0).0, [255, 0, 0, 255]);

        let rot180 = rotate_image(&src, crate::converter::RotateAngle::Deg180, None).unwrap();
        let d180 = image::open(&rot180).unwrap();
        assert_eq!(d180.dimensions(), (20, 10));
        assert_eq!(d180.get_pixel(19, 9).0, [255, 0, 0, 255]);

        let rot270 = rotate_image(&src, crate::converter::RotateAngle::Deg270, None).unwrap();
        let d270 = image::open(&rot270).unwrap();
        assert_eq!(d270.dimensions(), (10, 20));
        assert_eq!(d270.get_pixel(0, 19).0, [255, 0, 0, 255]);

        let fliph = flip_image(&src, crate::converter::FlipAxis::Horizontal, None).unwrap();
        assert_eq!(
            fliph.file_name().and_then(|s| s.to_str()),
            Some("asym_flipped_h.png")
        );
        let dfh = image::open(&fliph).unwrap();
        assert_eq!(dfh.get_pixel(19, 0).0, [255, 0, 0, 255]);

        let flipv = flip_image(&src, crate::converter::FlipAxis::Vertical, None).unwrap();
        assert_eq!(
            flipv.file_name().and_then(|s| s.to_str()),
            Some("asym_flipped_v.png")
        );
        let dfv = image::open(&flipv).unwrap();
        assert_eq!(dfv.get_pixel(0, 9).0, [255, 0, 0, 255]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_decode_qr_image_valid_and_no_qr() {
        let dir = unique_test_dir("qr_decode");
        // 25x25 QR bitmap (with 2-module quiet zone) encoding "KONVERT"
        const QR_ROWS: &[&str] = &[
            ".........................",
            ".........................",
            "..#######.#####.#######..",
            "..#.....#.#.#.#.#.....#..",
            "..#.###.#.#.....#.###.#..",
            "..#.###.#.####..#.###.#..",
            "..#.###.#.....#.#.###.#..",
            "..#.....#.##.#..#.....#..",
            "..#######.#.#.#.#######..",
            "...........####..........",
            "..##..###..#.#...#.####..",
            "..#.##.#..#..##..#...##..",
            "..#.##..##...#..####.##..",
            "....#....#.....##.#..#...",
            "..#..#.##...#.###..###...",
            "..........###.###..##....",
            "..#######.....##...#..#..",
            "..#.....#.#.###..#.####..",
            "..#.###.#.##.#..###..##..",
            "..#.###.#....##....####..",
            "..#.###.#...##..####.....",
            "..#.....#.##...##.#...#..",
            "..#######.##..#########..",
            ".........................",
            ".........................",
        ];
        let scale = 8u32;
        let size = QR_ROWS.len() as u32 * scale;
        let mut qr_img = image::GrayImage::from_pixel(size, size, image::Luma([255u8]));
        for (y, row) in QR_ROWS.iter().enumerate() {
            for (x, ch) in row.chars().enumerate() {
                if ch == '#' {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            qr_img.put_pixel(
                                x as u32 * scale + dx,
                                y as u32 * scale + dy,
                                image::Luma([0u8]),
                            );
                        }
                    }
                }
            }
        }
        let qr_path = dir.join("qr.png");
        DynamicImage::ImageLuma8(qr_img).save(&qr_path).unwrap();

        let decoded = decode_qr_image(&qr_path).unwrap();
        assert_eq!(decoded, "KONVERT");

        let blank_path = dir.join("blank.png");
        DynamicImage::new_rgb8(64, 64).save(&blank_path).unwrap();
        assert!(decode_qr_image(&blank_path).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_imagemagick_first_frame_arg_escapes_globs_before_frame_zero() {
        assert_eq!(
            imagemagick_first_frame_arg(Path::new("photo [1].jpg")),
            std::ffi::OsString::from("./photo \\[1\\].jpg")
        );
        assert_eq!(
            imagemagick_first_frame_arg(Path::new("photo [1].gif")),
            std::ffi::OsString::from("./photo \\[1\\].gif[0]")
        );
        assert_eq!(
            imagemagick_first_frame_arg(Path::new("scan?.ico")),
            std::ffi::OsString::from("./scan\\?.ico[0]")
        );
        assert_eq!(
            imagemagick_first_frame_arg(Path::new("-out.png")),
            std::ffi::OsString::from("./-out.png")
        );
        assert_eq!(
            imagemagick_first_frame_arg(Path::new("out:2026.png")),
            std::ffi::OsString::from("./out:2026.png")
        );
    }

    #[test]
    fn test_special_filenames_photo_bracket_scan_question_dash_and_colon() {
        let dir = unique_test_dir("special_names");
        let names = ["photo [1].jpg", "scan?.png", "-out.png", "out:2026.png"];

        for name in names {
            let src = dir.join(name);
            let mut img = image::RgbImage::new(24, 16);
            for p in img.pixels_mut() {
                *p = image::Rgb([12, 120, 220]);
            }
            let fmt = if name.ends_with(".jpg") {
                ImageFormat::Jpeg
            } else {
                ImageFormat::Png
            };
            DynamicImage::ImageRgb8(img)
                .save_with_format(&src, fmt)
                .unwrap();

            let webp_out = convert_image(&src, "webp", Some(80), false, None).unwrap();
            assert!(webp_out.exists(), "webp output missing for {name}");
            let decoded = image::open(&webp_out).unwrap();
            assert_eq!(decoded.dimensions(), (24, 16));

            if name.ends_with(".jpg") {
                let png_out = convert_image(&src, "png", None, false, None).unwrap();
                assert!(png_out.exists(), "png output missing for {name}");
            }
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_gs_percent_dir_safety_command_and_merge() {
        let cmd = build_gs_merge_command(
            &[PathBuf::from("-dNOSAFER"), PathBuf::from("50% off/doc.pdf")],
            Path::new("/tmp/50% off/-out:2026.pdf"),
        );
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"-sOutputFile=/tmp/50%% off/-out:2026.pdf".to_string()));
        assert!(args.contains(&"./50% off/doc.pdf".to_string()));

        let rel_cmd = build_gs_merge_command(&[PathBuf::from("a.pdf")], Path::new("-out.pdf"));
        let rel_args: Vec<String> = rel_cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(rel_args.contains(&"-sOutputFile=./-out.pdf".to_string()));

        if crate::deps::command_exists("gs") && crate::deps::imagemagick_available() {
            let root = unique_test_dir("gs_pct_dir");
            let pct_dir = root.join("50% off");
            fs::create_dir_all(&pct_dir).unwrap();
            let img1 = pct_dir.join("a.png");
            let img2 = pct_dir.join("b.png");
            DynamicImage::new_rgb8(16, 16).save(&img1).unwrap();
            DynamicImage::new_rgb8(16, 16).save(&img2).unwrap();
            let pdf1 = image_to_pdf(&img1, None).unwrap();
            let pdf2 = image_to_pdf(&img2, None).unwrap();
            let merged = merge_images_to_pdf(&[pdf1, pdf2], None).unwrap();
            assert!(merged.exists());
            assert_eq!(merged.parent(), Some(pct_dir.as_path()));
            let _ = fs::remove_dir_all(&root);
        }
    }

    #[test]
    fn test_gif_rotate_and_flip_preserves_frames_and_dimensions() {
        let dir = unique_test_dir("gif_rot_flip");
        let gif_path = dir.join("anim.gif");
        {
            let file = File::create(&gif_path).unwrap();
            let mut enc = image::codecs::gif::GifEncoder::new(file);
            for color in [[255u8, 0, 0, 255], [0, 0, 255, 255]] {
                let mut rgba = image::RgbaImage::from_pixel(20, 10, image::Rgba(color));
                rgba.put_pixel(0, 0, image::Rgba([0, 255, 0, 255]));
                enc.encode_frame(image::Frame::new(rgba)).unwrap();
            }
        }

        let rotated = rotate_image(&gif_path, crate::converter::RotateAngle::Deg90, None).unwrap();
        assert!(rotated.exists());
        assert_eq!(rotated.extension().and_then(|e| e.to_str()), Some("gif"));
        let decoded = image::open(&rotated).unwrap();
        assert_eq!(decoded.dimensions(), (10, 20));
        if crate::deps::imagemagick_available() {
            use image::AnimationDecoder;
            let dec = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(
                File::open(&rotated).unwrap(),
            ))
            .unwrap();
            let frames: Vec<_> = dec.into_frames().collect_frames().unwrap();
            assert_eq!(frames.len(), 2);
            assert_eq!(frames[0].buffer().dimensions(), (10, 20));
            assert_eq!(frames[1].buffer().dimensions(), (10, 20));
        }

        let flipped = flip_image(&gif_path, crate::converter::FlipAxis::Horizontal, None).unwrap();
        assert!(flipped.exists());
        assert_eq!(image::open(&flipped).unwrap().dimensions(), (20, 10));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_lossy_webp_rotate_stays_lossy_when_imagemagick_present() {
        if !crate::deps::imagemagick_available() {
            return;
        }
        let dir = unique_test_dir("webp_lossy_rot");
        let src_png = dir.join("noise.png");
        let mut img = image::RgbImage::new(160, 80);
        for (x, y, px) in img.enumerate_pixels_mut() {
            let v = ((x.wrapping_mul(73) ^ y.wrapping_mul(197)) % 256) as u8;
            *px = image::Rgb([v, v.wrapping_mul(3), v.wrapping_add(40)]);
        }
        DynamicImage::ImageRgb8(img).save(&src_png).unwrap();

        let lossy_webp = convert_image(&src_png, "webp", Some(75), false, None).unwrap();
        let lossless_webp = dir.join("lossless_ref.webp");
        image::open(&src_png)
            .unwrap()
            .save_with_format(&lossless_webp, ImageFormat::WebP)
            .unwrap();

        let rotated =
            rotate_image(&lossy_webp, crate::converter::RotateAngle::Deg90, None).unwrap();
        assert_eq!(image::open(&rotated).unwrap().dimensions(), (80, 160));
        let rot_len = fs::metadata(&rotated).unwrap().len();
        let lossless_len = fs::metadata(&lossless_webp).unwrap().len();
        assert!(
            rot_len < lossless_len,
            "rotated lossy WebP ({rot_len} B) should be smaller than lossless ref ({lossless_len} B)"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_exif_orientation_preserved_across_bmp_ico_webp() {
        let dir = unique_test_dir("exif_orient");
        let jpg_path = dir.join("portrait_exif.jpg");
        let bytes = jpeg_with_exif_orientation(120, 60, 6);
        fs::write(&jpg_path, &bytes).unwrap();

        assert!(image_needs_orientation_bake(&jpg_path));

        for target in ["bmp", "ico", "webp"] {
            let out = convert_image(&jpg_path, target, Some(80), false, None).unwrap();
            assert!(out.exists(), "output missing for {target}");
            let dims = image::open(&out).unwrap().dimensions();
            assert_eq!(dims, (60, 120), "EXIF orientation lost for {target}");
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_image_to_pdf_honors_naming_mode_append() {
        if !crate::deps::imagemagick_available() {
            return;
        }
        let dir = unique_test_dir("pdf_append");
        let src = dir.join("photo.png");
        DynamicImage::new_rgb8(16, 16).save(&src).unwrap();

        let _guard = crate::converter::enter_output_policy(crate::converter::OutputPolicy {
            naming: crate::converter::NamingMode::Append,
            ..Default::default()
        });
        let out = image_to_pdf(&src, None).unwrap();
        assert_eq!(
            out.file_name().and_then(|n| n.to_str()),
            Some("photo.png.pdf")
        );
        assert!(out.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_compress_image_to_size_svg_ico_gif_and_min_tracking() {
        if !crate::deps::imagemagick_available() {
            return;
        }
        let dir = unique_test_dir("target_size_formats");

        // SVG with large XML payload (~8 KB) -> compressed to WebP under 2000 bytes
        let svg_path = dir.join("vector.svg");
        let padding = "svg-metadata ".repeat(600);
        let svg_body = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"64\">\
             <desc>{}</desc><rect width=\"64\" height=\"64\" fill=\"#ff0000\"/></svg>",
            padding
        );
        fs::write(&svg_path, svg_body).unwrap();
        let svg_res = compress_image_to_size(&svg_path, 2000, None).unwrap();
        assert_eq!(svg_res.extension().and_then(|e| e.to_str()), Some("webp"));
        assert!(fs::metadata(&svg_res).unwrap().len() <= 2000);

        // Animated GIF -> WebP using [0] frame selection
        let gif_path = dir.join("anim.gif");
        {
            let file = File::create(&gif_path).unwrap();
            let mut enc = image::codecs::gif::GifEncoder::new(file);
            for c in 0..8u8 {
                let mut rgba = image::RgbaImage::new(64, 64);
                for (x, y, px) in rgba.enumerate_pixels_mut() {
                    *px = image::Rgba([
                        ((x + c as u32 * 17) % 256) as u8,
                        ((y * 3) % 256) as u8,
                        128,
                        255,
                    ]);
                }
                enc.encode_frame(image::Frame::new(rgba)).unwrap();
            }
        }
        let gif_orig_len = fs::metadata(&gif_path).unwrap().len();
        let gif_target = (gif_orig_len / 2).max(500);
        let gif_res = compress_image_to_size(&gif_path, gif_target, None).unwrap();
        assert_eq!(gif_res.extension().and_then(|e| e.to_str()), Some("webp"));
        assert!(fs::metadata(&gif_res).unwrap().len() <= gif_target);

        // ICO -> WebP
        let ico_path = dir.join("icon.ico");
        let mut ico_img = image::RgbaImage::new(64, 64);
        for (x, y, px) in ico_img.enumerate_pixels_mut() {
            *px = image::Rgba([(x * 4) as u8, (y * 4) as u8, 200, 255]);
        }
        DynamicImage::ImageRgba8(ico_img)
            .save_with_format(&ico_path, ImageFormat::Ico)
            .unwrap();
        let ico_orig_len = fs::metadata(&ico_path).unwrap().len();
        let ico_target = (ico_orig_len / 2).max(400);
        let ico_res = compress_image_to_size(&ico_path, ico_target, None).unwrap();
        assert_eq!(ico_res.extension().and_then(|e| e.to_str()), Some("webp"));
        assert!(fs::metadata(&ico_res).unwrap().len() <= ico_target);

        // Impossible tiny target (1 byte) must fail cleanly reporting a reachable min size
        let noisy_jpg = dir.join("noisy.jpg");
        let mut noisy = image::RgbImage::new(80, 80);
        for (x, y, px) in noisy.enumerate_pixels_mut() {
            *px = image::Rgb([
                ((x * 37 + y * 13) % 256) as u8,
                ((x * 19 + y * 53) % 256) as u8,
                ((x * 11 + y * 97) % 256) as u8,
            ]);
        }
        DynamicImage::ImageRgb8(noisy)
            .save_with_format(&noisy_jpg, ImageFormat::Jpeg)
            .unwrap();
        let err = compress_image_to_size(&noisy_jpg, 1, None).unwrap_err();
        let err_str = err.to_string();
        assert!(
            !err_str.contains("0 B"),
            "minimum size tracking reported 0 B: {err_str}"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    static PATH_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[cfg(unix)]
    struct PathGuard(Option<std::ffi::OsString>);

    #[cfg(unix)]
    impl Drop for PathGuard {
        fn drop(&mut self) {
            // SAFETY: Tests holding PATH_TEST_LOCK serialize PATH mutations.
            unsafe {
                match &self.0 {
                    Some(val) => std::env::set_var("PATH", val),
                    None => std::env::remove_var("PATH"),
                }
            }
        }
    }

    #[cfg(unix)]
    fn prepend_stub_bin(stub_dir: &Path) -> PathGuard {
        let orig = std::env::var_os("PATH");
        let mut new_path = std::ffi::OsString::from(stub_dir.as_os_str());
        if let Some(ref existing) = orig {
            new_path.push(":");
            new_path.push(existing);
        }
        // SAFETY: Tests holding PATH_TEST_LOCK serialize PATH mutations.
        unsafe {
            std::env::set_var("PATH", &new_path);
        }
        PathGuard(orig)
    }

    #[cfg(unix)]
    fn write_exec_script(path: &Path, body: &str) {
        use std::os::unix::fs::PermissionsExt;
        fs::write(path, body).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn test_oxipng_runs_before_commit_and_propagates_cancellation() {
        let _lock = PATH_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = unique_test_dir("oxipng_stub");
        let stub_dir = dir.join("bin");
        fs::create_dir_all(&stub_dir).unwrap();

        let final_out = dir.join("sample.png");
        let marker_file = dir.join("oxipng_seen_arg.txt");
        let stub_script = stub_dir.join("oxipng");
        write_exec_script(
            &stub_script,
            &format!(
                "#!/bin/sh\n\
                 target=\"\"\n\
                 for arg in \"$@\"; do target=\"$arg\"; done\n\
                 case \"$target\" in\n\
                   *sample.png*)\n\
                     if [ -e \"{final}\" ]; then\n\
                       echo \"COMMITTED_EARLY\" > \"{marker}\"\n\
                       exit 2\n\
                     fi\n\
                     printf '%s' \"$target\" > \"{marker}\"\n\
                     ;;\n\
                 esac\n\
                 exit 0\n",
                final = final_out.display(),
                marker = marker_file.display(),
            ),
        );

        let _path_guard = prepend_stub_bin(&stub_dir);

        // 1. Pre-commit verification via convert_image (JPG -> PNG)
        let src_jpg = dir.join("sample.jpg");
        DynamicImage::new_rgb8(12, 12)
            .save_with_format(&src_jpg, ImageFormat::Jpeg)
            .unwrap();
        let committed = convert_image(&src_jpg, "png", None, false, None).unwrap();
        assert_eq!(committed, final_out);
        assert!(committed.exists());
        let recorded_arg = fs::read_to_string(&marker_file).unwrap();
        assert_ne!(recorded_arg, "COMMITTED_EARLY");
        assert!(
            recorded_arg.contains(".konvert-tmp-"),
            "oxipng must run on staging path before commit, got: {recorded_arg}"
        );

        // 2. Cancellation propagation verification using isolated JobControl
        let cancel_out = dir.join("cancelled.png");
        let started_marker = dir.join("oxipng_started.txt");
        write_exec_script(
            &stub_script,
            &format!(
                "#!/bin/sh\n\
                 touch \"{started}\"\n\
                 sleep 2\n\
                 exit 0\n",
                started = started_marker.display(),
            ),
        );

        let ctrl = crate::process::JobControl::new();
        let ctrl_clone = ctrl.clone();
        let started_clone = started_marker.clone();
        let canceller = std::thread::spawn(move || {
            for _ in 0..200 {
                if started_clone.exists() {
                    ctrl_clone.request_cancel();
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            ctrl_clone.request_cancel();
        });

        let err = write_atomic_with_post_with(&cancel_out, true, &ctrl, |writer| {
            DynamicImage::new_rgb8(8, 8)
                .write_to(writer, ImageFormat::Png)
                .map_err(anyhow::Error::from)
        })
        .unwrap_err();
        canceller.join().unwrap();

        assert!(
            crate::process::is_cancelled_error(&err),
            "expected JobCancelledError, got: {err:#}"
        );
        assert!(
            !cancel_out.exists(),
            "cancelled PNG optimization must not commit output"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_rotate_missing_output_does_not_panic() {
        let dir = unique_test_dir("rotate_no_panic");
        let fake_heic = dir.join("photo.heic");
        fs::write(&fake_heic, b"dummy").unwrap();
        let res = transform_image_with_im_runner(
            &fake_heic,
            "rotated_90",
            None,
            &["-rotate", "90"],
            |_| Ok(()),
            |img| img.rotate90(),
        );
        assert!(
            res.is_err(),
            "missing output after ok status must return clean Err without panicking"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn test_encode_webp_cwebp_fallback_bakes_exif_orientation() {
        let _lock = PATH_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = unique_test_dir("cwebp_orient");
        let stub_dir = dir.join("bin");
        fs::create_dir_all(&stub_dir).unwrap();

        let captured_dims = dir.join("cwebp_input_dims.png");
        let stub_cwebp = stub_dir.join("cwebp");
        // Stub cwebp records input path and copies a valid dummy WebP output
        write_exec_script(
            &stub_cwebp,
            &format!(
                "#!/bin/sh\n\
                 in_file=\"\"\n\
                 out_file=\"\"\n\
                 prev=\"\"\n\
                 for arg in \"$@\"; do\n\
                   if [ \"$prev\" = \"-o\" ]; then\n\
                     out_file=\"$arg\"\n\
                   elif [ \"$prev\" != \"-q\" ] && [ \"$arg\" != \"-q\" ] && [ \"$arg\" != \"-mt\" ] && [ \"$arg\" != \"-o\" ]; then\n\
                     in_file=\"$arg\"\n\
                   fi\n\
                   prev=\"$arg\"\n\
                 done\n\
                 cp \"$in_file\" \"{copied}\"\n\
                 printf 'RIFF\\x00\\x00\\x00\\x00WEBP' > \"$out_file\"\n\
                 exit 0\n",
                copied = captured_dims.display(),
            ),
        );
        let _path_guard = prepend_stub_bin(&stub_dir);

        let jpg_path = dir.join("portrait.jpg");
        fs::write(&jpg_path, jpeg_with_exif_orientation(120, 60, 6)).unwrap();

        let out = encode_webp_optimized_with(&jpg_path, Some(82), None, "compressed", |_| {
            bail!("simulated missing imagemagick")
        })
        .unwrap();
        assert!(out.exists());
        let cwebp_received = image::open(&captured_dims).unwrap();
        assert_eq!(
            cwebp_received.dimensions(),
            (60, 120),
            "cwebp fallback must receive EXIF-oriented pixels"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
