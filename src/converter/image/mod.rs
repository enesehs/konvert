mod formats;
mod pdf;
mod qr;
mod target_size;
#[cfg(test)]
mod tests;
mod transform;

pub use crate::converter::{
    OutputPolicy, TempDirGuard, TempFileGuard, claim_output_path_with_policy,
    determine_output_path_with_policy, determine_suffixed_output_path, ensure_parent_dir,
    get_output_dir,
};
pub use formats::{
    convert_image, convert_image_with_policy, convert_image_with_policy_and_strip,
    is_supported_image_target, open_dynamic_image, parse_image_format,
};
#[cfg(test)]
use formats::{decode_with_orientation, image_needs_orientation_bake};
#[allow(unused_imports)]
pub(crate) use formats::{flatten_to_rgb8, jxl_quality_to_distance};
#[cfg(test)]
use pdf::build_gs_merge_command;
pub use pdf::{
    image_to_pdf, image_to_pdf_with_policy, image_to_pdf_with_policy_and_strip,
    merge_images_to_pdf, merge_images_to_pdf_with_policy,
};
pub use qr::decode_qr_image;
pub use target_size::{
    compress_image_to_size, compress_image_to_size_with_policy,
    compress_image_to_size_with_suffix_and_policy,
};
#[allow(unused_imports)]
pub(crate) use transform::compute_resize_dimensions;
pub use transform::{
    compress_image, compress_image_with_policy, encode_webp_optimized, flip_image,
    flip_image_with_policy, flip_image_with_policy_and_strip, resize_image,
    resize_image_with_policy, resize_image_with_policy_and_strip, rotate_image,
    rotate_image_with_policy, rotate_image_with_policy_and_strip, strip_metadata,
    strip_metadata_with_policy, web_optimize_image, web_optimize_image_with_policy,
};
#[cfg(test)]
use transform::{encode_webp_optimized_with, transform_image_with_im_runner};

use anyhow::{Context, Result};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub(super) fn imagemagick_first_frame_arg(input_path: &Path) -> std::ffi::OsString {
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

pub(super) fn optimize_png_with_oxipng(path: &Path) -> Result<()> {
    optimize_png_with_oxipng_with(path, crate::process::global_job_control())
}

pub(super) fn optimize_png_with_oxipng_with(
    path: &Path,
    ctrl: &crate::process::JobControl,
) -> Result<()> {
    if ctrl.is_cancelled() {
        return Err(crate::process::cancelled_error());
    }
    if !crate::deps::command_exists("oxipng") {
        return Ok(());
    }
    let safe_path = crate::converter::sanitize_cli_path(path);
    let threads = crate::converter::ffmpeg_threads().to_string();
    let mut cmd = Command::new("oxipng");
    cmd.args(["-o", "2", "--strip", "safe", "--quiet", "-t", &threads])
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

pub(super) fn write_atomic_with_post_with_policy<F>(
    output_path: &Path,
    optimize_png: bool,
    policy: OutputPolicy,
    ctrl: &crate::process::JobControl,
    write: F,
) -> Result<PathBuf>
where
    F: FnOnce(&mut std::io::BufWriter<File>) -> Result<()>,
{
    use std::io::Write;

    let pending = crate::converter::PendingOutput::new(output_path);
    {
        let file = File::create(pending.path()).with_context(|| {
            format!(
                "{}: {}",
                crate::i18n::t("err_file_create"),
                pending.path().display()
            )
        })?;
        let mut writer = std::io::BufWriter::with_capacity(64 * 1024, file);
        write(&mut writer)?;
        writer.flush().context(crate::i18n::t("err_flush_buffer"))?;
    }
    if optimize_png {
        optimize_png_with_oxipng_with(pending.path(), ctrl)?;
    }
    pending.commit_with_policy(policy)
}

#[cfg(test)]
pub(super) fn write_atomic_with_post_with<F>(
    output_path: &Path,
    optimize_png: bool,
    ctrl: &crate::process::JobControl,
    write: F,
) -> Result<PathBuf>
where
    F: FnOnce(&mut std::io::BufWriter<File>) -> Result<()>,
{
    write_atomic_with_post_with_policy(
        output_path,
        optimize_png,
        OutputPolicy::default(),
        ctrl,
        write,
    )
}
