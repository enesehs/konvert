use anyhow::{Result, bail};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResizeSpec {
    Percent(u32),
    Fit1080p,
    Fit720p,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RotateAngle {
    Deg90,
    Deg180,
    Deg270,
}

impl RotateAngle {
    pub fn degrees(self) -> u16 {
        match self {
            Self::Deg90 => 90,
            Self::Deg180 => 180,
            Self::Deg270 => 270,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlipAxis {
    Horizontal,
    Vertical,
}

impl FlipAxis {
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Horizontal => "flipped_h",
            Self::Vertical => "flipped_v",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetAction {
    Convert(String),
    Compress,
    Discord,
    TargetSize(u64),
    WebOpt,
    StripMetadata,
    Resize(ResizeSpec),
    Rotate(RotateAngle),
    Flip(FlipAxis),
    SplitPdf,
    PdfPages(String),
    DecodeQr,
    NormalizeAudio,
    RemoveAudio,
    ExtractAudio,
    Frames,
    Gif,
    AudioToVideo,
}

/// Parses human-readable size strings (`"18mb"`, `"1.5gb"`, `"800kb"`, `"500"`) into bytes.
/// Uses binary 1024-based units (`KB/KiB = 1024`, `MB/MiB = 1024^2`, `GB/GiB = 1024^3`) to match
/// file-size upload limits (e.g. Discord 8 MiB, Email 25 MiB). Unitless numbers default to MiB.
/// Returns `None` for invalid, non-finite, or zero values.
pub fn parse_size_bytes(raw: &str) -> Option<u64> {
    let s = raw.trim().to_lowercase();
    if s.is_empty() {
        return None;
    }

    let (num_part, multiplier) = if let Some(v) = s.strip_suffix("gib") {
        (v, 1024u64.pow(3))
    } else if let Some(v) = s.strip_suffix("gb") {
        (v, 1024u64.pow(3))
    } else if let Some(v) = s.strip_suffix('g') {
        (v, 1024u64.pow(3))
    } else if let Some(v) = s.strip_suffix("mib") {
        (v, 1024u64.pow(2))
    } else if let Some(v) = s.strip_suffix("mb") {
        (v, 1024u64.pow(2))
    } else if let Some(v) = s.strip_suffix('m') {
        (v, 1024u64.pow(2))
    } else if let Some(v) = s.strip_suffix("kib") {
        (v, 1024u64)
    } else if let Some(v) = s.strip_suffix("kb") {
        (v, 1024u64)
    } else if let Some(v) = s.strip_suffix('k') {
        (v, 1024u64)
    } else if let Some(v) = s.strip_suffix('b') {
        (v, 1u64)
    } else {
        // Default unitless numbers to MiB for backward compatibility ("8" => 8 MiB).
        (s.as_str(), 1024u64.pow(2))
    };

    let value: f64 = num_part.trim().parse().ok()?;
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    let bytes = (value * multiplier as f64).round();
    if bytes < 1.0 || bytes > u64::MAX as f64 {
        return None;
    }
    Some(bytes as u64)
}

/// Applies safe Discord upload headroom (~5%: `bytes * 95 / 100`) to a binary-MiB parsed size.
///
/// Exact math:
/// `parse_size_bytes("10MB")` returns `10 * 1024 * 1024 = 10_485_760` bytes (10 MiB).
/// Platforms that enforce decimal MB caps treat 10 MB as `10 * 1000 * 1000 = 10_000_000` bytes
/// (~4.63% smaller than 10 MiB). Applying a 5% margin (`* 95 / 100`) yields `9_961_472` bytes
/// (~9.50 MiB), strictly below both `10_000_000` bytes and `10_485_760` bytes while leaving
/// ~38 KB of safety margin below the decimal 10 MB limit.
pub fn apply_discord_headroom(raw_bytes: u64) -> u64 {
    if raw_bytes == 0 {
        return 0;
    }
    ((raw_bytes as u128 * 95) / 100).max(1) as u64
}

/// Parses `discord_target_size` (defaulting empty strings to `"10MB"`) and applies
/// [`apply_discord_headroom`] once.
pub fn resolve_discord_target_bytes(raw_size: &str) -> Result<u64> {
    let effective = if raw_size.trim().is_empty() {
        "10MB"
    } else {
        raw_size.trim()
    };
    let raw_bytes = parse_size_bytes(effective)
        .ok_or_else(|| anyhow::anyhow!("Invalid Discord target size '{}'", effective))?;
    Ok(apply_discord_headroom(raw_bytes))
}

impl TargetAction {
    pub fn parse(target: &str) -> Result<Self> {
        let t = target.trim().to_lowercase();
        match t.as_str() {
            "compress" => Ok(TargetAction::Compress),
            "web_opt" | "web-opt" => Ok(TargetAction::WebOpt),
            "strip-metadata" | "strip_metadata" => Ok(TargetAction::StripMetadata),
            "discord" | "discord_20mb" | "discord_8mb" => Ok(TargetAction::Discord),
            "email_25mb" | "target_25mb" => Ok(TargetAction::TargetSize(25 * 1024 * 1024)),
            "audio-to-video" | "audio_to_video" => Ok(TargetAction::AudioToVideo),
            "extract-audio" | "extract_audio" => Ok(TargetAction::ExtractAudio),
            "frames" | "png-frames" => Ok(TargetAction::Frames),
            "gif" => Ok(TargetAction::Gif),
            "rotate-90" | "rotate_90" => Ok(TargetAction::Rotate(RotateAngle::Deg90)),
            "rotate-180" | "rotate_180" => Ok(TargetAction::Rotate(RotateAngle::Deg180)),
            "rotate-270" | "rotate_270" => Ok(TargetAction::Rotate(RotateAngle::Deg270)),
            "flip-h" | "flip_h" | "flip-horizontal" | "flip_horizontal" => {
                Ok(TargetAction::Flip(FlipAxis::Horizontal))
            }
            "flip-v" | "flip_v" | "flip-vertical" | "flip_vertical" => {
                Ok(TargetAction::Flip(FlipAxis::Vertical))
            }
            "split-pdf" | "split_pdf" => Ok(TargetAction::SplitPdf),
            _ if t.starts_with("pdf-pages:") || t.starts_with("pdf_pages:") => {
                let spec = t.split_once(':').map(|(_, s)| s.trim()).unwrap_or("");
                Ok(TargetAction::PdfPages(spec.to_string()))
            }
            "decode-qr" | "decode_qr" => Ok(TargetAction::DecodeQr),
            "normalize" | "normalize-audio" | "normalize_audio" => Ok(TargetAction::NormalizeAudio),
            "remove-audio" | "remove_audio" | "mute" => Ok(TargetAction::RemoveAudio),
            _ if t.starts_with("resize_") => {
                let spec = t.trim_start_matches("resize_");
                match spec {
                    "1080p" | "1080" => Ok(TargetAction::Resize(ResizeSpec::Fit1080p)),
                    "720p" | "720" => Ok(TargetAction::Resize(ResizeSpec::Fit720p)),
                    _ => {
                        // Arbitrary percentage: 30, 30%, 150, ...
                        let percent = spec.trim_end_matches('%');
                        match percent.parse::<u32>() {
                            Ok(pct) if (1..=400).contains(&pct) => {
                                Ok(TargetAction::Resize(ResizeSpec::Percent(pct)))
                            }
                            _ => bail!(
                                "{}: {} (e.g. 50%, 1080p, 720p)",
                                crate::i18n::t("err_invalid_resize_spec"),
                                spec
                            ),
                        }
                    }
                }
            }
            _ if t.starts_with("target_")
                || (t.as_bytes().first().is_some_and(u8::is_ascii_digit)
                    && parse_size_bytes(&t).is_some()) =>
            {
                let raw = t.strip_prefix("target_").unwrap_or(&t);
                match parse_size_bytes(raw) {
                    Some(bytes) => Ok(TargetAction::TargetSize(bytes)),
                    None => Ok(TargetAction::Convert(t)),
                }
            }
            _ => Ok(TargetAction::Convert(t)),
        }
    }
}

fn detect_zip_document_ext(bytes: &[u8]) -> Option<&'static str> {
    if let Ok(mut archive) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) {
        if archive.by_name("word/document.xml").is_ok() {
            return Some("docx");
        }
        if archive.by_name("content.xml").is_ok() {
            return Some("udf");
        }
        return None;
    }
    if bytes.windows(17).any(|w| w == b"word/document.xml") {
        Some("docx")
    } else if bytes.windows(11).any(|w| w == b"content.xml") {
        Some("udf")
    } else {
        None
    }
}

fn looks_like_srt_timestamp(line: &str) -> bool {
    let Some((left, right)) = line.split_once("-->") else {
        return false;
    };
    let l = left.trim();
    let r = right.trim();
    l.contains(':') && r.contains(':')
}

fn detect_subtitle_ext(bytes: &[u8]) -> Option<&'static str> {
    let trimmed = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if trimmed.starts_with(b"WEBVTT")
        && matches!(
            trimmed.get(6).copied(),
            None | Some(b' ' | b'\t' | b'\r' | b'\n')
        )
    {
        return Some("vtt");
    }

    let text = std::str::from_utf8(trimmed).ok()?;
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next()?;
    let second = lines.next()?;
    if !first.is_empty()
        && first.bytes().all(|b| b.is_ascii_digit())
        && looks_like_srt_timestamp(second)
    {
        return Some("srt");
    }
    None
}

/// Used to save bytes incoming from stdin (`-`) into a temporary file with the right extension.
pub fn detect_extension_from_bytes(bytes: &[u8]) -> &'static str {
    let text_bytes = bytes
        .strip_prefix(b"\xEF\xBB\xBF")
        .unwrap_or(bytes)
        .trim_ascii_start();

    if bytes.starts_with(b"%PDF-") {
        "pdf"
    } else if text_bytes.starts_with(b"<!DOCTYPE svg")
        || text_bytes.starts_with(b"<svg")
        || (text_bytes.starts_with(b"<?xml") && text_bytes.windows(4).any(|w| w == b"<svg"))
    {
        "svg"
    } else if bytes.starts_with(b"ID3")
        || bytes.starts_with(b"\xFF\xFB")
        || bytes.starts_with(b"\xFF\xF3")
        || bytes.starts_with(b"\xFF\xF2")
        || bytes.starts_with(b"\xFF\xFA")
    {
        "mp3"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        "wav"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"AVI " {
        "avi"
    } else if bytes.len() >= 12
        && &bytes[0..4] == b"FORM"
        && (&bytes[8..12] == b"AIFF" || &bytes[8..12] == b"AIFC")
    {
        "aiff"
    } else if bytes.starts_with(b"FLV\x01") {
        "flv"
    } else if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        match &bytes[8..12] {
            b"avif" | b"avis" => "avif",
            b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1" => "heic",
            b"M4A " | b"M4B " => "m4a",
            b"qt  " => "mov",
            b"3gp4" | b"3gp5" | b"3gp6" | b"3g2a" => "3gp",
            _ => "mp4",
        }
    } else if bytes.len() >= 8 && (&bytes[4..8] == b"ftyp" || &bytes[4..8] == b"moov") {
        "mp4"
    } else if bytes.starts_with(b"\x1A\x45\xDF\xA3") {
        if bytes.windows(4).any(|w| w == b"webm") {
            "webm"
        } else {
            "mkv"
        }
    } else if bytes.starts_with(b"\xFF\x0A")
        || bytes.starts_with(b"\x00\x00\x00\x0C\x4A\x58\x4C\x20\x0D\x0A\x87\x0A")
    {
        "jxl"
    } else if bytes.starts_with(b"OggS") {
        "ogg"
    } else if bytes.starts_with(b"fLaC") {
        "flac"
    } else if bytes.starts_with(b"PK\x03\x04")
        && let Some(doc_ext) = detect_zip_document_ext(bytes)
    {
        doc_ext
    } else if let Ok(fmt) = ::image::guess_format(bytes) {
        match fmt {
            ::image::ImageFormat::Png => "png",
            ::image::ImageFormat::Jpeg => "jpg",
            ::image::ImageFormat::Gif => "gif",
            ::image::ImageFormat::WebP => "webp",
            ::image::ImageFormat::Bmp => "bmp",
            ::image::ImageFormat::Ico => "ico",
            ::image::ImageFormat::Tiff => "tiff",
            ::image::ImageFormat::Qoi => "qoi",
            _ => "tmp",
        }
    } else if let Some(sub_ext) = detect_subtitle_ext(bytes) {
        sub_ext
    } else {
        "tmp"
    }
}

use crate::formats_generated::{
    AUDIO_EXTENSIONS, DOC_EXTENSIONS, IMAGE_EXTENSIONS, SUBTITLE_EXTENSIONS, SUBTITLE_TARGETS,
    VIDEO_EXTENSIONS, canonical_ext_alias,
};
pub use crate::formats_generated::{MediaCategory, detect_category_from_ext};

pub fn is_image_ext(ext: &str) -> bool {
    IMAGE_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext))
}

pub fn is_video_ext(ext: &str) -> bool {
    VIDEO_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext))
}

pub fn is_audio_ext(ext: &str) -> bool {
    AUDIO_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext))
}

pub fn is_doc_ext(ext: &str) -> bool {
    DOC_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext))
}

pub fn is_subtitle_ext(ext: &str) -> bool {
    SUBTITLE_EXTENSIONS
        .iter()
        .any(|e| e.eq_ignore_ascii_case(ext))
}

pub fn is_supported_subtitle_target(target: &str) -> bool {
    SUBTITLE_TARGETS
        .iter()
        .any(|t| t.eq_ignore_ascii_case(target))
}

fn canonical_ext(ext: &str) -> String {
    let lower = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    canonical_ext_alias(&lower).unwrap_or(&lower).to_string()
}

/// Returns `true` when `input_path`'s extension already matches the requested conversion target
/// (e.g. `photo.webp` with `-t webp`, or `photo.jpeg` with `-t jpg`).
/// Never skips transformative actions like `compress`, `resize`, `strip-metadata`, or `target_size`.
pub fn should_skip_same_ext(input_path: &std::path::Path, target: &str) -> bool {
    let Some(orig_ext) = input_path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let orig_canon = canonical_ext(orig_ext);
    if orig_canon.is_empty() {
        return false;
    }
    match TargetAction::parse(target) {
        Ok(TargetAction::Convert(target_fmt)) => {
            if target_fmt.eq_ignore_ascii_case("av1") {
                return false;
            }
            orig_canon == canonical_ext(&target_fmt)
        }
        Ok(TargetAction::Gif) => orig_canon == "gif",
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_extension_fuzz_truncated_and_malformed_headers() {
        let edge_cases: &[&[u8]] = &[
            b"",
            b"\x00",
            b"\xFF",
            b"\xFF\xD8",
            b"\x89PNG",
            b"RIFF\x00\x00\x00\x00",
            b"RIFF\x00\x00\x00\x00XXXX",
            b"\x00\x00\x00\x18ftyp",
            b"\x00\x00\x00\x18ftypXXXX",
            b"\x1A\x45\xDF",
            b"\xFF\x0A",
            b"\x00\x00\x00\x0CJXL ",
            b"PK\x03",
            b"%PDF",
            b"<svg",
            b"\xFF\xFE\xFD<svg xmlns>",
            &[0u8; 64],
            &[0xFFu8; 64],
        ];
        for bytes in edge_cases {
            // Must never panic on any short, truncated, or invalid UTF-8 input.
            let _ = detect_extension_from_bytes(bytes);
        }
        assert_eq!(detect_extension_from_bytes(b""), "tmp");
        assert_eq!(detect_extension_from_bytes(&[0u8; 64]), "tmp");
    }

    #[test]
    fn test_parse_size_bytes_edge_cases() {
        assert_eq!(parse_size_bytes(""), None);
        assert_eq!(parse_size_bytes("0mb"), None);
        assert_eq!(parse_size_bytes("-5mb"), None);
        assert_eq!(parse_size_bytes("NaNmb"), None);
        assert_eq!(parse_size_bytes("infmb"), None);
        assert_eq!(parse_size_bytes("1e300gb"), None);
        assert_eq!(parse_size_bytes("1gib"), Some(1024u64.pow(3)));
        assert_eq!(parse_size_bytes("1gb"), Some(1024u64.pow(3)));
        assert_eq!(parse_size_bytes("1024b"), Some(1024));
    }

    #[test]
    fn test_should_skip_same_ext() {
        use std::path::Path;
        assert!(should_skip_same_ext(Path::new("photo.webp"), "webp"));
        assert!(should_skip_same_ext(Path::new("photo.JPEG"), "jpg"));
        assert!(should_skip_same_ext(Path::new("photo.tif"), "tiff"));
        assert!(should_skip_same_ext(Path::new("anim.gif"), "gif"));
        assert!(!should_skip_same_ext(Path::new("photo.png"), "webp"));
        assert!(!should_skip_same_ext(Path::new("clip.mp4"), "compress"));
        assert!(!should_skip_same_ext(Path::new("clip.mp4"), "discord"));
        assert!(!should_skip_same_ext(Path::new("clip.mp4"), "discord_20mb"));
        assert!(!should_skip_same_ext(Path::new("clip.mp4"), "discord_8mb"));
        assert!(!should_skip_same_ext(Path::new("clip.mp4"), "av1"));
        assert!(!should_skip_same_ext(
            Path::new("photo.jpg"),
            "strip-metadata"
        ));
    }

    #[test]
    fn test_detect_3gp_and_subtitles() {
        assert!(is_video_ext("3gp"));
        assert!(is_video_ext("3G2"));
        assert_eq!(
            detect_extension_from_bytes(b"\x00\x00\x00\x18ftyp3gp4\x00\x00"),
            "3gp"
        );
        assert_eq!(
            detect_extension_from_bytes(b"\x00\x00\x00\x18ftyp3gp5\x00\x00"),
            "3gp"
        );
        assert_eq!(
            detect_extension_from_bytes(b"\x00\x00\x00\x18ftyp3gp6\x00\x00"),
            "3gp"
        );
        assert_eq!(
            detect_extension_from_bytes(b"\x00\x00\x00\x18ftyp3g2a\x00\x00"),
            "3gp"
        );

        assert!(is_subtitle_ext("srt"));
        assert!(is_subtitle_ext("VTT"));
        assert!(!is_subtitle_ext("txt"));
        assert!(is_supported_subtitle_target("srt"));
        assert!(is_supported_subtitle_target("vtt"));
        assert!(is_supported_subtitle_target("txt"));
        assert!(!is_supported_subtitle_target("pdf"));

        assert!(is_doc_ext("pdf"));
        assert!(is_doc_ext("UDF"));
        assert!(is_doc_ext("docx"));
        assert!(!is_doc_ext("doc"));
        assert_eq!(detect_category_from_ext("png"), Some(MediaCategory::Photos));
        assert_eq!(
            detect_category_from_ext(".MP4"),
            Some(MediaCategory::Videos)
        );
        assert_eq!(detect_category_from_ext("flac"), Some(MediaCategory::Music));
        assert_eq!(detect_category_from_ext("pdf"), Some(MediaCategory::Pdf));
        assert_eq!(detect_category_from_ext("udf"), Some(MediaCategory::Udf));
        assert_eq!(detect_category_from_ext("docx"), Some(MediaCategory::Word));
        assert_eq!(
            detect_category_from_ext("vtt"),
            Some(MediaCategory::Subtitles)
        );
        assert_eq!(detect_category_from_ext("unknown"), None);
    }

    fn make_zip_bytes(entry_name: &str, contents: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file(entry_name, opts).unwrap();
            zw.write_all(contents).unwrap();
            zw.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn test_detect_extension_new_v061_signatures() {
        let docx_bytes = make_zip_bytes("word/document.xml", b"<w:document/>");
        assert_eq!(detect_extension_from_bytes(&docx_bytes), "docx");

        let udf_bytes = make_zip_bytes("content.xml", b"<template/>");
        assert_eq!(detect_extension_from_bytes(&udf_bytes), "udf");

        let unknown_zip = make_zip_bytes("hello.txt", b"world");
        assert_eq!(detect_extension_from_bytes(&unknown_zip), "tmp");

        assert_eq!(
            detect_extension_from_bytes(b"RIFF\x00\x00\x00\x00AVI \x00\x00"),
            "avi"
        );
        assert_eq!(
            detect_extension_from_bytes(b"FLV\x01\x05\x00\x00\x00\x09"),
            "flv"
        );
        assert_eq!(
            detect_extension_from_bytes(b"FORM\x00\x00\x00\x00AIFF\x00\x00"),
            "aiff"
        );
        assert_eq!(
            detect_extension_from_bytes(b"FORM\x00\x00\x00\x00AIFC\x00\x00"),
            "aiff"
        );
        assert_eq!(detect_extension_from_bytes(b"\xFF\xF2\x00\x00"), "mp3");
        assert_eq!(detect_extension_from_bytes(b"\xFF\xFA\x00\x00"), "mp3");

        assert_eq!(
            detect_extension_from_bytes(b"\xEF\xBB\xBF<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
            "svg"
        );
        assert_eq!(
            detect_extension_from_bytes(b"\xEF\xBB\xBF  <?xml version=\"1.0\"?><svg/>"),
            "svg"
        );

        assert_eq!(
            detect_extension_from_bytes(b"WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHi\n"),
            "vtt"
        );
        assert_eq!(
            detect_extension_from_bytes(b"\xEF\xBB\xBFWEBVTT\r\n\r\nHello\r\n"),
            "vtt"
        );
        assert_eq!(
            detect_extension_from_bytes(b"1\n00:00:01,000 --> 00:00:02,000\nHello\n"),
            "srt"
        );
        assert_eq!(
            detect_extension_from_bytes(
                b"\xEF\xBB\xBF1\r\n00:00:01,000 --> 00:00:02,000\r\nHi\r\n"
            ),
            "srt"
        );
    }

    #[test]
    fn test_discord_headroom_and_target_resolution() {
        // 10 MiB = 10_485_760 B; 5% headroom => 9_961_472 B (< 10_000_000 decimal MB)
        let ten_mib = 10 * 1024 * 1024;
        let safe_10mb = apply_discord_headroom(ten_mib);
        assert_eq!(safe_10mb, 9_961_472);
        assert!(safe_10mb < 10_000_000);
        assert_eq!(resolve_discord_target_bytes("10MB").unwrap(), safe_10mb);
        assert_eq!(resolve_discord_target_bytes("").unwrap(), safe_10mb);

        // 50 MiB = 52_428_800 B; 5% headroom => 49_807_360 B (< 50_000_000 decimal MB)
        let safe_50mb = resolve_discord_target_bytes("50MB").unwrap();
        assert_eq!(safe_50mb, 49_807_360);
        assert!(safe_50mb < 50_000_000);

        // Legacy aliases parse cleanly to TargetAction::Discord
        assert_eq!(
            TargetAction::parse("discord").unwrap(),
            TargetAction::Discord
        );
        assert_eq!(
            TargetAction::parse("discord_20mb").unwrap(),
            TargetAction::Discord
        );
        assert_eq!(
            TargetAction::parse("discord_8mb").unwrap(),
            TargetAction::Discord
        );
        assert!(resolve_discord_target_bytes("0mb").is_err());
    }
}
