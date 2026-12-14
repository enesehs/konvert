use super::NamingMode;
use super::OutputPolicy;
use super::dispatch::PreExistingSnapshotGuard;
use std::path::PathBuf;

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

#[derive(Debug)]
pub struct LargerConvertCandidate {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub orig_bytes: u64,
    pub out_bytes: u64,
    pub is_restorable_in_place: bool,
    pub custom_output_dir: Option<PathBuf>,
    pub naming: NamingMode,
    pub delete_original: bool,
    pub(crate) pre_existing_snapshot: Option<PreExistingSnapshotGuard>,
}

#[derive(Debug)]
pub enum DispatchConvertOutcome {
    Converted(PathBuf),
    Skipped(PathBuf, SkipReason),
    NeedsLargerDecision(LargerConvertCandidate),
}

pub struct DispatchBatchResult {
    pub succeeded: Vec<PathBuf>,
    pub succeeded_inputs: Vec<PathBuf>,
    pub skipped: Vec<PathBuf>,
    pub skipped_details: Vec<(PathBuf, SkipReason)>,
    pub larger_candidates: Vec<LargerConvertCandidate>,
    pub failed: Vec<(PathBuf, String)>,
    pub cancelled: bool,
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
    /// Configured target size string for `-t discord` (e.g. `"10MB"`, `"25MB"`, `"50MB"`).
    pub discord_target_size: String,
    /// Automatically strip EXIF, GPS, and container metadata during conversions.
    pub auto_strip_metadata: bool,
    /// Policy for format conversions (`Convert(_)`) when output >= input (`"ask"`, `"keep"`, `"skip"`).
    pub larger_convert_policy: String,
    /// Whether `--no-notify` was passed on CLI (suppresses desktop GUI prompts/notifications).
    pub no_notify: bool,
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
