pub mod audio;
pub mod detect;
pub mod document;
pub mod image;
pub mod paths;
pub mod video;

mod dispatch;
mod options;
#[cfg(test)]
mod tests;

pub use detect::*;
#[cfg(test)]
use dispatch::PreExistingSnapshotGuard;
pub use dispatch::{
    convert_batch_with_progress, convert_single, convert_single_outcome_with_progress,
    convert_single_with_progress, expand_files_recursive, is_input_supported_for_action,
    merge_images_to_pdf, merge_images_to_pdf_with_policy, plan_output_path, run_imagemagick,
};
pub use options::{BatchResult, ConvertOptions, ConvertOutcome, SkipReason};
pub use paths::*;
