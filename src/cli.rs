use clap::Parser;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "konvert",
    author = "enesehs (https://enesehs.dev)",
    version,
    about = "Fast, lightweight, native right-click file converter and optimizer for Linux and KDE Plasma"
)]
pub struct Cli {
    /// Target format (e.g. webp, png, jpg, avif, jxl, mp4, gif, mp3, txt, pdf)
    #[arg(
        short = 't',
        long = "target",
        help_heading = "Conversion",
        conflicts_with_all = [
            "resize", "target_size", "strip_metadata", "extract_frames", "merge_pdf",
            "rotate", "flip", "split_pdf", "pdf_pages", "decode_qr",
            "target_image", "target_video", "target_audio", "target_doc", "target_subtitle"
        ]
    )]
    pub target: Option<String>,

    /// Files to convert (single or batch)
    #[arg(value_name = "FILES", help_heading = "Conversion")]
    pub files: Vec<PathBuf>,

    /// Output quality (1-100)
    #[arg(short = 'q', long = "quality", help_heading = "Media Options", value_parser = clap::value_parser!(u8).range(1..=100))]
    pub quality: Option<u8>,

    /// Lossless compression / conversion mode
    #[arg(
        short = 'l',
        long = "lossless",
        help_heading = "Media Options",
        conflicts_with = "no_lossless"
    )]
    pub lossless: bool,

    /// Disable lossless mode even if enabled in config or profile
    #[arg(
        long = "no-lossless",
        help_heading = "Media Options",
        conflicts_with = "lossless"
    )]
    pub no_lossless: bool,

    /// Overwrite existing output files instead of creating name_2, name_3, ...
    #[arg(short = 'f', long = "force", help_heading = "Output & Safety")]
    pub force: bool,

    /// Create a .bak backup before overwriting existing files
    #[arg(long = "backup", help_heading = "Output & Safety")]
    pub backup: bool,

    /// Preview conversion plan and output destinations without modifying disk
    #[arg(long = "dry-run", help_heading = "Output & Safety")]
    pub dry_run: bool,

    /// Recursively scan directories for input files
    #[arg(short = 'r', long = "recursive", help_heading = "Batch & Watch")]
    pub recursive: bool,

    /// Maximum number of files converted in parallel (default: CPU cores, capped at 4)
    #[arg(short = 'j', long = "jobs", value_name = "N", help_heading = "Batch & Watch", value_parser = parse_jobs)]
    pub jobs: Option<usize>,

    /// Merge multiple images into a single PDF document
    #[arg(
        long = "merge-pdf",
        help_heading = "Conversion",
        conflicts_with_all = [
            "target", "resize", "target_size", "strip_metadata", "extract_frames",
            "rotate", "flip", "split_pdf", "pdf_pages", "decode_qr",
            "target_image", "target_video", "target_audio", "target_doc", "target_subtitle"
        ]
    )]
    pub merge_pdf: bool,

    /// Smart compression to target file size (e.g. 8MB, 25MB)
    #[arg(
        long = "target-size",
        help_heading = "Conversion",
        conflicts_with_all = [
            "target", "resize", "strip_metadata", "extract_frames", "merge_pdf",
            "rotate", "flip", "split_pdf", "pdf_pages", "decode_qr",
            "target_image", "target_video", "target_audio", "target_doc", "target_subtitle"
        ]
    )]
    pub target_size: Option<String>,

    /// Conversion profile preset (web, balanced, archive, lossless, or custom)
    #[arg(long = "profile", help_heading = "Conversion")]
    pub profile: Option<String>,

    /// Save current CLI settings as a named preset profile in config
    #[arg(long = "save-profile", help_heading = "Conversion")]
    pub save_profile: Option<String>,

    /// List all available conversion profiles (built-in and custom)
    #[arg(long = "list-profiles", help_heading = "Conversion")]
    pub list_profiles: bool,

    /// Check for online updates from GitHub releases
    #[arg(long = "check-update", help_heading = "Configuration & Diagnostics")]
    pub check_update: bool,

    /// Strip EXIF, GPS, and privacy metadata
    #[arg(
        long = "strip-metadata",
        help_heading = "Conversion",
        conflicts_with_all = [
            "target", "resize", "target_size", "extract_frames", "merge_pdf",
            "rotate", "flip", "split_pdf", "pdf_pages", "decode_qr",
            "target_image", "target_video", "target_audio", "target_doc", "target_subtitle"
        ]
    )]
    pub strip_metadata: bool,

    /// Resize images (e.g. 50%, 1080p, 720p)
    #[arg(
        long = "resize",
        help_heading = "Conversion",
        conflicts_with_all = [
            "target", "target_size", "strip_metadata", "extract_frames", "merge_pdf",
            "rotate", "flip", "split_pdf", "pdf_pages", "decode_qr",
            "target_image", "target_video", "target_audio", "target_doc", "target_subtitle"
        ]
    )]
    pub resize: Option<String>,

    /// Rotate images clockwise by 90, 180, or 270 degrees
    #[arg(
        long = "rotate",
        value_name = "DEGREES",
        help_heading = "Conversion",
        value_parser = ["90", "180", "270"],
        conflicts_with_all = [
            "target", "resize", "target_size", "strip_metadata", "extract_frames", "merge_pdf",
            "flip", "split_pdf", "pdf_pages", "decode_qr",
            "target_image", "target_video", "target_audio", "target_doc", "target_subtitle"
        ]
    )]
    pub rotate: Option<String>,

    /// Flip images horizontally or vertically
    #[arg(
        long = "flip",
        value_name = "AXIS",
        help_heading = "Conversion",
        value_parser = ["horizontal", "vertical", "h", "v"],
        conflicts_with_all = [
            "target", "resize", "target_size", "strip_metadata", "extract_frames", "merge_pdf",
            "rotate", "split_pdf", "pdf_pages", "decode_qr",
            "target_image", "target_video", "target_audio", "target_doc", "target_subtitle"
        ]
    )]
    pub flip: Option<String>,

    /// Split each page of a PDF into separate PDF files
    #[arg(
        long = "split-pdf",
        help_heading = "Conversion",
        conflicts_with_all = [
            "target", "resize", "target_size", "strip_metadata", "extract_frames", "merge_pdf",
            "rotate", "flip", "pdf_pages", "decode_qr",
            "target_image", "target_video", "target_audio", "target_doc", "target_subtitle"
        ]
    )]
    pub split_pdf: bool,

    /// Extract or reorder PDF pages (e.g. 1-3,5,r1)
    #[arg(
        long = "pdf-pages",
        value_name = "SPEC",
        help_heading = "Conversion",
        conflicts_with_all = [
            "target", "resize", "target_size", "strip_metadata", "extract_frames", "merge_pdf",
            "rotate", "flip", "split_pdf", "decode_qr",
            "target_image", "target_video", "target_audio", "target_doc", "target_subtitle"
        ]
    )]
    pub pdf_pages: Option<String>,

    /// Decode QR code from an image offline and copy payload to clipboard
    #[arg(
        long = "decode-qr",
        help_heading = "Conversion",
        conflicts_with_all = [
            "target", "resize", "target_size", "strip_metadata", "extract_frames", "merge_pdf",
            "rotate", "flip", "split_pdf", "pdf_pages",
            "target_image", "target_video", "target_audio", "target_doc", "target_subtitle"
        ]
    )]
    pub decode_qr: bool,

    /// Target format for image files in mixed multi-media batch
    #[arg(long = "target-image", value_name = "FMT", help_heading = "Conversion")]
    pub target_image: Option<String>,

    /// Target format for video files in mixed multi-media batch
    #[arg(long = "target-video", value_name = "FMT", help_heading = "Conversion")]
    pub target_video: Option<String>,

    /// Target format for audio files in mixed multi-media batch
    #[arg(long = "target-audio", value_name = "FMT", help_heading = "Conversion")]
    pub target_audio: Option<String>,

    /// Target format for document files in mixed multi-media batch
    #[arg(long = "target-doc", value_name = "FMT", help_heading = "Conversion")]
    pub target_doc: Option<String>,

    /// Target format for subtitle files in mixed multi-media batch
    #[arg(
        long = "target-subtitle",
        value_name = "FMT",
        help_heading = "Conversion"
    )]
    pub target_subtitle: Option<String>,

    /// Skip unsupported or untargeted files cleanly during batch conversion
    #[arg(long = "ignore-unsupported", help_heading = "Output & Safety")]
    pub ignore_unsupported: bool,

    /// Video CRF value (0: Lossless, 18-28: Balanced, 35+: High compression)
    #[arg(long = "crf", help_heading = "Media Options", value_parser = clap::value_parser!(u8).range(0..=51))]
    pub crf: Option<u8>,

    /// Video encoding preset (ultrafast … veryslow)
    #[arg(
        long = "preset",
        help_heading = "Media Options",
        value_parser = ["ultrafast", "superfast", "veryfast", "faster", "fast", "medium", "slow", "slower", "veryslow", "placebo"]
    )]
    pub preset: Option<String>,

    /// Hardware acceleration mode for video encoding (auto, vaapi, nvenc, none, cpu)
    #[arg(
        long = "hwaccel",
        help_heading = "Media Options",
        value_parser = ["auto", "vaapi", "nvenc", "none", "cpu"]
    )]
    pub hwaccel: Option<String>,

    /// Audio bitrate value (e.g. 128k, 192k, 320k)
    #[arg(short = 'b', long = "bitrate", help_heading = "Media Options", value_parser = parse_bitrate)]
    pub bitrate: Option<String>,

    /// Document / PDF rendering DPI resolution (default: 300)
    #[arg(long = "dpi", help_heading = "Media Options", value_parser = parse_pdf_dpi)]
    pub dpi: Option<u32>,

    /// Extract video frames to folder as PNG images
    #[arg(
        long = "extract-frames",
        help_heading = "Conversion",
        conflicts_with_all = [
            "target", "resize", "target_size", "strip_metadata", "merge_pdf",
            "rotate", "flip", "split_pdf", "pdf_pages", "decode_qr",
            "target_image", "target_video", "target_audio", "target_doc", "target_subtitle"
        ]
    )]
    pub extract_frames: bool,

    /// GIF length in seconds (0 = entire video; default: 15)
    #[arg(long = "gif-duration", value_name = "SECONDS", help_heading = "Media Options", value_parser = parse_gif_duration)]
    pub gif_duration: Option<f64>,

    /// Maximum pages to render from a PDF (0 = unlimited, default: 200)
    #[arg(long = "max-pages", value_name = "N", help_heading = "Media Options", value_parser = clap::value_parser!(u32).range(0..=10000))]
    pub max_pages: Option<u32>,

    /// GIF frame rate (1-60, default: 15)
    #[arg(long = "gif-fps", help_heading = "Media Options", value_parser = clap::value_parser!(u32).range(1..=60))]
    pub gif_fps: Option<u32>,

    /// Output directory (default: same directory as input file)
    #[arg(short = 'o', long = "output-dir", help_heading = "Output & Safety")]
    pub output_dir: Option<PathBuf>,

    /// Output file naming mode: replace (image.jxl) or append (image.png.jxl)
    #[arg(long = "naming", help_heading = "Output & Safety", value_parser = ["replace", "append"])]
    pub naming: Option<String>,

    /// Move original input files to Trash after successful conversion (never permanently deletes)
    #[arg(
        long = "delete-original",
        help_heading = "Output & Safety",
        conflicts_with = "no_delete_original"
    )]
    pub delete_original: bool,

    /// Keep original input files even if general.delete_original is enabled in config
    #[arg(
        long = "no-delete-original",
        help_heading = "Output & Safety",
        conflicts_with = "delete_original"
    )]
    pub no_delete_original: bool,

    /// Skip input files whose extension already matches the target format
    #[arg(
        long = "skip-same-ext",
        help_heading = "Output & Safety",
        conflicts_with = "no_skip_same_ext"
    )]
    pub skip_same_ext: bool,

    /// Convert even if the input extension matches the target format (overrides config)
    #[arg(
        long = "no-skip-same-ext",
        help_heading = "Output & Safety",
        conflicts_with = "skip_same_ext"
    )]
    pub no_skip_same_ext: bool,

    /// Skip and discard outputs that are larger than or equal to the input file
    #[arg(
        long = "skip-if-larger",
        help_heading = "Output & Safety",
        conflicts_with = "no_skip_if_larger"
    )]
    pub skip_if_larger: bool,

    /// Keep converted outputs even if larger than the input (overrides config)
    #[arg(
        long = "no-skip-if-larger",
        help_heading = "Output & Safety",
        conflicts_with = "skip_if_larger"
    )]
    pub no_skip_if_larger: bool,

    /// Automatically strip EXIF, GPS, and container metadata during conversions
    #[arg(
        long = "auto-strip-metadata",
        help_heading = "Output & Safety",
        conflicts_with = "no_auto_strip_metadata"
    )]
    pub auto_strip_metadata: bool,

    /// Keep metadata during conversions even if general.auto_strip_metadata is enabled in config
    #[arg(
        long = "no-auto-strip-metadata",
        help_heading = "Output & Safety",
        conflicts_with = "auto_strip_metadata"
    )]
    pub no_auto_strip_metadata: bool,

    /// Disable desktop system notifications
    #[arg(long = "no-notify", help_heading = "Output & Safety")]
    pub no_notify: bool,

    /// Enable verbose diagnostic logging to terminal and ~/.cache/konvert/konvert.log
    #[arg(
        short = 'v',
        long = "verbose",
        help_heading = "Configuration & Diagnostics"
    )]
    pub verbose: bool,

    /// Pause running background conversion process
    #[arg(long = "pause", help_heading = "Batch & Watch", conflicts_with_all = ["resume", "cancel"])]
    pub pause: bool,

    /// Resume paused background conversion process
    #[arg(long = "resume", help_heading = "Batch & Watch", conflicts_with_all = ["pause", "cancel"])]
    pub resume: bool,

    /// Cancel running background conversion process
    #[arg(long = "cancel", help_heading = "Batch & Watch", conflicts_with_all = ["pause", "resume"])]
    pub cancel: bool,

    /// Generate shell auto-completion script (bash, zsh, fish)
    #[arg(
        long = "completions",
        value_name = "SHELL",
        help_heading = "Configuration & Diagnostics"
    )]
    pub completions: Option<clap_complete::Shell>,

    /// Run system diagnostic doctor and check external tool dependencies
    #[arg(long = "doctor", help_heading = "Configuration & Diagnostics")]
    pub doctor: bool,

    /// Check external tool dependencies (ffmpeg, ImageMagick, ghostscript, ...)
    #[arg(long = "check-deps", help_heading = "Configuration & Diagnostics")]
    pub check_deps: bool,

    /// Override interface language (en, tr, de, fr, es, it, ru, zh, ja)
    #[arg(
        long = "lang",
        value_name = "CODE",
        help_heading = "Configuration & Diagnostics"
    )]
    pub lang: Option<String>,

    /// Open Qt6 Settings GUI
    #[arg(
        short = 's',
        long = "settings",
        help_heading = "Configuration & Diagnostics"
    )]
    pub settings: bool,

    /// Set a configuration value (e.g. image.quality=90, general.notification_enabled=false)
    #[arg(
        long = "config-set",
        value_name = "KEY=VALUE",
        help_heading = "Configuration & Diagnostics"
    )]
    pub config_set: Option<String>,

    /// Get a configuration value by key (e.g. image.quality)
    #[arg(
        long = "config-get",
        value_name = "KEY",
        help_heading = "Configuration & Diagnostics"
    )]
    pub config_get: Option<String>,

    /// Save configuration payload from JSON string or stdin ('-') and sync menus
    #[arg(
        long = "save-config-json",
        value_name = "JSON",
        help_heading = "Configuration & Diagnostics"
    )]
    pub save_config_json: Option<String>,

    /// Dump active configuration as JSON (Single Source of Truth for GUI)
    #[arg(
        long = "dump-config-json",
        help_heading = "Configuration & Diagnostics"
    )]
    pub dump_config_json: bool,

    /// Reset configuration to factory defaults and re-sync context menus
    #[arg(long = "reset-config", help_heading = "Configuration & Diagnostics")]
    pub reset_config: bool,

    /// Re-synchronize right-click context menu according to config
    #[arg(long = "sync-menu", help_heading = "Desktop Integration")]
    pub sync_menu: bool,

    /// Target directory for generated menu files (for packaging)
    #[arg(long = "menu-dir", help_heading = "Desktop Integration")]
    pub menu_dir: Option<PathBuf>,

    /// Binary command to use in desktop actions (e.g. /usr/bin/konvert or konvert)
    #[arg(long = "menu-exec", help_heading = "Desktop Integration")]
    pub menu_exec: Option<String>,

    /// Install Dolphin context menu integration
    #[arg(long = "install-dolphin", help_heading = "Desktop Integration")]
    pub install_dolphin: bool,

    /// Uninstall Dolphin context menu integration
    #[arg(long = "uninstall-dolphin", help_heading = "Desktop Integration")]
    pub uninstall_dolphin: bool,

    /// Install Nemo context menu integration
    #[arg(long = "install-nemo", help_heading = "Desktop Integration")]
    pub install_nemo: bool,

    /// Uninstall Nemo context menu integration
    #[arg(long = "uninstall-nemo", help_heading = "Desktop Integration")]
    pub uninstall_nemo: bool,

    /// Install integrations for all supported file managers
    #[arg(long = "install-all", help_heading = "Desktop Integration")]
    pub install_all: bool,

    /// Uninstall integrations from all file managers
    #[arg(long = "uninstall-all", help_heading = "Desktop Integration")]
    pub uninstall_all: bool,

    /// Print desktop file manager integration status as JSON
    #[arg(long = "integration-status-json", help_heading = "Desktop Integration")]
    pub integration_status_json: bool,

    /// Add files to the persistent cross-directory batch queue
    #[arg(long = "batch-add", help_heading = "Batch & Watch")]
    pub batch_add: bool,

    /// Remove files from the persistent cross-directory batch queue
    #[arg(long = "batch-remove", help_heading = "Batch & Watch")]
    pub batch_remove: bool,

    /// List files currently in the cross-directory batch queue
    #[arg(long = "batch-list", help_heading = "Batch & Watch")]
    pub batch_list: bool,

    /// List files in the cross-directory batch queue as JSON
    #[arg(long = "batch-list-json", help_heading = "Batch & Watch")]
    pub batch_list_json: bool,

    /// Clear all files from the cross-directory batch queue
    #[arg(long = "batch-clear", help_heading = "Batch & Watch")]
    pub batch_clear: bool,

    /// Open the GUI batch queue window with queued files
    #[arg(long = "batch-open", help_heading = "Batch & Watch")]
    pub batch_open: bool,

    /// Open the Quick Convert GUI dialog with the specified files
    #[arg(long = "quick-convert", help_heading = "Batch & Watch")]
    pub quick_convert: bool,

    /// Watch a directory in the foreground and convert newly added files
    #[arg(long = "watch", value_name = "DIR", help_heading = "Batch & Watch")]
    pub watch: Option<PathBuf>,

    /// Poll interval in milliseconds for --watch mode (default: 1500)
    #[arg(
        long = "watch-interval",
        value_name = "MS",
        help_heading = "Batch & Watch"
    )]
    pub watch_interval: Option<u64>,
}

/// Validates audio bitrates such as `128k`, `192k`, or `1.5m` (`k` or `m` suffix required).
fn parse_bitrate(value: &str) -> Result<String, String> {
    crate::config::validate_bitrate(value).map_err(|e| e.to_string())
}

/// Validates PDF/document DPI for `--dpi` in the `36..=1200` range.
fn parse_pdf_dpi(value: &str) -> Result<u32, String> {
    let parsed: u32 = value
        .trim()
        .parse()
        .map_err(|_| format!("{}: {value}", crate::i18n::t("err_invalid_dpi")))?;
    crate::config::validate_pdf_dpi(parsed).map_err(|e| e.to_string())
}

/// Validates integer job count for `--jobs` in the 1-64 range.
fn parse_jobs(value: &str) -> Result<usize, String> {
    match value.trim().parse::<usize>() {
        Ok(n) if (1..=64).contains(&n) => Ok(n),
        _ => Err(format!("{}: {value}", crate::i18n::t("err_invalid_jobs"))),
    }
}

/// Validates `--gif-duration` in the 0-36000 seconds range.
fn parse_gif_duration(value: &str) -> Result<f64, String> {
    match value.trim().parse::<f64>() {
        Ok(seconds) if seconds.is_finite() && (0.0..=36000.0).contains(&seconds) => Ok(seconds),
        _ => Err(format!(
            "{}: {value}",
            crate::i18n::t("err_invalid_gif_duration")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_bitrate_requires_suffix_and_bounds() {
        assert_eq!(parse_bitrate("128k").as_deref(), Ok("128k"));
        assert_eq!(parse_bitrate("320K").as_deref(), Ok("320k"));
        assert_eq!(parse_bitrate("1.5m").as_deref(), Ok("1.5m"));

        assert!(parse_bitrate("192").is_err());
        assert!(parse_bitrate("0k").is_err());
        assert!(parse_bitrate("-5k").is_err());
        assert!(parse_bitrate("20m").is_err());
        assert!(parse_bitrate("nan").is_err());
    }

    #[test]
    fn test_cli_conflicting_action_flags_rejected() {
        assert!(
            Cli::try_parse_from(["konvert", "-t", "webp", "--resize", "50%", "a.png"]).is_err()
        );
        assert!(Cli::try_parse_from(["konvert", "-t", "pdf", "--merge-pdf", "a.png"]).is_err());
        assert!(
            Cli::try_parse_from(["konvert", "--strip-metadata", "--extract-frames", "a.mp4"])
                .is_err()
        );
        assert!(Cli::try_parse_from(["konvert", "-t", "webp", "a.png"]).is_ok());
    }

    #[test]
    fn test_cli_pause_resume_cancel_conflicts() {
        assert!(Cli::try_parse_from(["konvert", "--pause"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "--resume"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "--cancel"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "--pause", "--resume"]).is_err());
        assert!(Cli::try_parse_from(["konvert", "--pause", "--cancel"]).is_err());
        assert!(Cli::try_parse_from(["konvert", "--resume", "--cancel"]).is_err());
    }

    #[test]
    fn test_parse_jobs_and_gif_duration() {
        assert_eq!(parse_jobs("1"), Ok(1));
        assert_eq!(parse_jobs("64"), Ok(64));
        assert!(parse_jobs("0").is_err());
        assert!(parse_jobs("65").is_err());
        assert!(parse_jobs("abc").is_err());

        assert_eq!(parse_gif_duration("0"), Ok(0.0));
        assert_eq!(parse_gif_duration("15.5"), Ok(15.5));
        assert!(parse_gif_duration("-1").is_err());
        assert!(parse_gif_duration("NaN").is_err());
        assert!(parse_gif_duration("inf").is_err());
        assert!(parse_gif_duration("40000").is_err());
    }

    #[test]
    fn test_cli_v060_flags_and_conflicts() {
        // Rotate & Flip
        assert!(Cli::try_parse_from(["konvert", "--rotate", "90", "a.png"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "--rotate", "45", "a.png"]).is_err());
        assert!(Cli::try_parse_from(["konvert", "--flip", "horizontal", "a.png"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "--flip", "v", "a.png"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "--flip", "diag", "a.png"]).is_err());

        // PDF split/reorder & QR decode
        assert!(Cli::try_parse_from(["konvert", "--split-pdf", "doc.pdf"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "--pdf-pages", "1-3,5", "doc.pdf"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "--decode-qr", "qr.png"]).is_ok());

        // Conflicts between primary actions
        assert!(Cli::try_parse_from(["konvert", "--rotate", "90", "-t", "webp", "a.png"]).is_err());
        assert!(
            Cli::try_parse_from(["konvert", "--flip", "h", "--rotate", "180", "a.png"]).is_err()
        );
        assert!(
            Cli::try_parse_from(["konvert", "--split-pdf", "--pdf-pages", "1", "a.pdf"]).is_err()
        );
        assert!(Cli::try_parse_from(["konvert", "--decode-qr", "-t", "png", "qr.png"]).is_err());

        // Mixed targets can combine with each other, but conflict with -t
        let mixed = Cli::try_parse_from([
            "konvert",
            "--target-image",
            "webp",
            "--target-video",
            "mp4",
            "--target-subtitle",
            "txt",
            "--ignore-unsupported",
            "--skip-if-larger",
            "a.png",
            "b.mkv",
        ])
        .unwrap();
        assert_eq!(mixed.target_image.as_deref(), Some("webp"));
        assert_eq!(mixed.target_video.as_deref(), Some("mp4"));
        assert_eq!(mixed.target_subtitle.as_deref(), Some("txt"));
        assert!(mixed.ignore_unsupported);
        assert!(mixed.skip_if_larger);
        assert!(
            Cli::try_parse_from(["konvert", "--target-image", "webp", "-t", "png", "a.png"])
                .is_err()
        );

        // Batch, watch, and integration status flags
        assert!(Cli::try_parse_from(["konvert", "--batch-add", "a.png"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "--batch-list"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "--batch-list-json"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "--batch-clear"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "--batch-open"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "--quick-convert", "a.png"]).is_ok());
        assert!(
            Cli::try_parse_from([
                "konvert",
                "--watch",
                "/tmp",
                "--watch-interval",
                "500",
                "-t",
                "webp"
            ])
            .is_ok()
        );
        assert!(Cli::try_parse_from(["konvert", "--integration-status-json"]).is_ok());

        // One-shot negation flags parse cleanly and conflict with positive counterparts
        let neg = Cli::try_parse_from([
            "konvert",
            "-t",
            "webp",
            "--no-delete-original",
            "--no-skip-same-ext",
            "--no-skip-if-larger",
            "a.png",
        ])
        .unwrap();
        assert!(neg.no_delete_original);
        assert!(neg.no_skip_same_ext);
        assert!(neg.no_skip_if_larger);
        assert!(
            Cli::try_parse_from([
                "konvert",
                "-t",
                "webp",
                "--delete-original",
                "--no-delete-original",
                "a.png"
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "konvert",
                "-t",
                "webp",
                "--skip-same-ext",
                "--no-skip-same-ext",
                "a.png"
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "konvert",
                "-t",
                "webp",
                "--skip-if-larger",
                "--no-skip-if-larger",
                "a.png"
            ])
            .is_err()
        );
    }

    #[test]
    fn test_cli_batch_remove_and_no_lossless_flags() {
        let remove = Cli::try_parse_from(["konvert", "--batch-remove", "a.png", "b.mp4"]).unwrap();
        assert!(remove.batch_remove);
        assert_eq!(
            remove.files,
            vec![PathBuf::from("a.png"), PathBuf::from("b.mp4")]
        );

        let no_lossless =
            Cli::try_parse_from(["konvert", "-t", "webp", "--no-lossless", "a.png"]).unwrap();
        assert!(no_lossless.no_lossless);
        assert!(!no_lossless.lossless);

        assert!(
            Cli::try_parse_from([
                "konvert",
                "-t",
                "webp",
                "--lossless",
                "--no-lossless",
                "a.png"
            ])
            .is_err()
        );

        let mixed_jxl = Cli::try_parse_from([
            "konvert",
            "--target-image",
            "jxl_lossless",
            "--target-video",
            "mp4",
            "--no-lossless",
            "a.png",
            "b.mkv",
        ])
        .unwrap();
        assert_eq!(mixed_jxl.target_image.as_deref(), Some("jxl_lossless"));
        assert_eq!(mixed_jxl.target_video.as_deref(), Some("mp4"));
        assert!(mixed_jxl.no_lossless);
    }

    #[test]
    fn test_cli_help_headings_and_dpi_bitrate_parity() {
        use clap::CommandFactory;
        let help = Cli::command().render_help().to_string();
        for heading in [
            "Conversion",
            "Media Options",
            "Output & Safety",
            "Batch & Watch",
            "Configuration & Diagnostics",
            "Desktop Integration",
        ] {
            assert!(
                help.contains(heading),
                "missing help heading '{heading}' in --help"
            );
        }

        // DPI bounds match config::PDF_DPI_MIN..=PDF_DPI_MAX (36..=1200)
        assert!(Cli::try_parse_from(["konvert", "--dpi", "36", "a.pdf"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "--dpi", "1200", "a.pdf"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "--dpi", "35", "a.pdf"]).is_err());
        assert!(Cli::try_parse_from(["konvert", "--dpi", "1201", "a.pdf"]).is_err());

        // Bitrate parity with config::validate_bitrate
        assert!(Cli::try_parse_from(["konvert", "-b", "1.5m", "a.wav"]).is_ok());
        assert!(Cli::try_parse_from(["konvert", "-b", "192", "a.wav"]).is_err());
        assert!(Cli::try_parse_from(["konvert", "-b", "20m", "a.wav"]).is_err());
    }

    #[test]
    fn test_cli_auto_strip_metadata_flags_and_conflict() {
        let pos = Cli::try_parse_from(["konvert", "-t", "webp", "--auto-strip-metadata", "a.png"])
            .unwrap();
        assert!(pos.auto_strip_metadata);
        assert!(!pos.no_auto_strip_metadata);

        let neg =
            Cli::try_parse_from(["konvert", "-t", "webp", "--no-auto-strip-metadata", "a.png"])
                .unwrap();
        assert!(neg.no_auto_strip_metadata);
        assert!(!neg.auto_strip_metadata);

        assert!(
            Cli::try_parse_from([
                "konvert",
                "-t",
                "webp",
                "--auto-strip-metadata",
                "--no-auto-strip-metadata",
                "a.png",
            ])
            .is_err()
        );
    }
}
