use super::*;
use crate::converter::determine_output_path;
use anyhow::bail;
use image::{DynamicImage, GenericImageView, ImageFormat, RgbImage, codecs::jpeg::JpegEncoder};
use std::fs::{self, File};
use std::path::{Path, PathBuf};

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
    // 200x100, Orientation=6 (90° CW) -> pixel dimensions should be 100x200.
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

    // 8MB target size, file too small -> should return an error
    let res = compress_image_to_size(&test_file, 8 * 1024 * 1024, None);
    assert!(res.is_err());
    let err_msg = res.unwrap_err().to_string();
    assert!(
        err_msg.contains(crate::i18n::t("err_file_already_smaller"))
            || err_msg.contains("already smaller")
    );

    // 0 target size -> should return an error
    let res_zero = compress_image_to_size(&test_file, 0, None);
    assert!(res_zero.is_err());

    // Empty file -> should return an error
    let empty_file = temp_dir.join("empty.jpg");
    std::fs::write(&empty_file, b"").unwrap();
    let res_empty = compress_image_to_size(&empty_file, 8 * 1024 * 1024, None);
    assert!(res_empty.is_err());
    let err_empty = res_empty.unwrap_err().to_string();
    assert!(
        err_empty.contains(crate::i18n::t("err_file_empty_or_unreadable"))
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

    let rotated = rotate_image(&lossy_webp, crate::converter::RotateAngle::Deg90, None).unwrap();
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

    let policy = crate::converter::OutputPolicy {
        naming: crate::converter::NamingMode::Append,
        ..Default::default()
    };
    let out = image_to_pdf_with_policy(&src, None, policy).unwrap();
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

#[test]
fn test_decode_error_includes_imagemagick_output() {
    let has_imagemagick = ["magick", "convert"].iter().any(|tool| {
        std::process::Command::new(tool)
            .arg("-version")
            .output()
            .is_ok()
    });
    if !has_imagemagick {
        return;
    }
    let path = std::env::temp_dir().join(format!("konvert_broken_{}.avif", std::process::id()));
    fs::write(&path, b"not an image").unwrap();
    let err = format!("{:#}", open_dynamic_image(&path).unwrap_err());
    let _ = fs::remove_file(&path);
    // ImageMagick tags its diagnostics with "@ error/".
    assert!(err.contains("@ error/"), "error was: {err}");
}
