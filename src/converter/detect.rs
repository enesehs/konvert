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

impl TargetAction {
    pub fn parse(target: &str) -> Result<Self> {
        let t = target.trim().to_lowercase();
        match t.as_str() {
            "compress" => Ok(TargetAction::Compress),
            "web_opt" | "web-opt" => Ok(TargetAction::WebOpt),
            "strip-metadata" | "strip_metadata" => Ok(TargetAction::StripMetadata),
            "discord_20mb" | "target_20mb" => Ok(TargetAction::TargetSize(20 * 1024 * 1024)),
            "discord_8mb" | "target_8mb" => Ok(TargetAction::TargetSize(8 * 1024 * 1024)),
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

/// stdin (`-`) üzerinden gelen verinin geçici dosyaya kaydedilmesinde kullanılır.
pub fn detect_extension_from_bytes(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"%PDF-") {
        "pdf"
    } else if bytes.starts_with(b"<!DOCTYPE svg")
        || bytes.starts_with(b"<svg")
        || (bytes.starts_with(b"<?xml") && bytes.windows(4).any(|w| w == b"<svg"))
    {
        "svg"
    } else if bytes.starts_with(b"ID3")
        || bytes.starts_with(b"\xFF\xFB")
        || bytes.starts_with(b"\xFF\xF3")
    {
        "mp3"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        "wav"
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
    } else {
        "tmp"
    }
}

pub fn is_image_ext(ext: &str) -> bool {
    matches!(
        ext.to_lowercase().as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "avif"
            | "jxl"
            | "bmp"
            | "ico"
            | "tiff"
            | "tif"
            | "qoi"
            | "svg"
            | "heic"
            | "heif"
            | "gif"
    )
}

pub fn is_video_ext(ext: &str) -> bool {
    matches!(
        ext.to_lowercase().as_str(),
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "flv" | "wmv" | "m4v" | "ts" | "3gp" | "3g2"
    )
}

pub fn is_audio_ext(ext: &str) -> bool {
    matches!(
        ext.to_lowercase().as_str(),
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus" | "wma" | "aiff"
    )
}

pub fn is_subtitle_ext(ext: &str) -> bool {
    matches!(ext.to_lowercase().as_str(), "srt" | "vtt")
}

pub fn is_supported_subtitle_target(target: &str) -> bool {
    matches!(target.to_lowercase().as_str(), "srt" | "vtt" | "txt")
}

fn canonical_ext(ext: &str) -> String {
    match ext
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase()
        .as_str()
    {
        "jpeg" => "jpg".to_string(),
        "tiff" => "tif".to_string(),
        "heif" => "heic".to_string(),
        other => other.to_string(),
    }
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
        assert!(!should_skip_same_ext(Path::new("clip.mp4"), "discord_20mb"));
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
    }
}
