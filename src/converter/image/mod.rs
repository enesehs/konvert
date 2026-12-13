mod formats;
mod pdf;
mod qr;
mod target_size;
#[cfg(test)]
mod tests;
mod transform;

pub use crate::converter::{
    claim_output_path, determine_output_path, determine_suffixed_output_path, ensure_parent_dir,
    get_output_dir,
};
pub use formats::{
    convert_image, is_supported_image_target, open_dynamic_image, parse_image_format,
};
#[cfg(test)]
use formats::{decode_with_orientation, image_needs_orientation_bake};
#[allow(unused_imports)]
pub(crate) use formats::{flatten_to_rgb8, jxl_quality_to_distance};
#[cfg(test)]
use pdf::build_gs_merge_command;
pub use pdf::{image_to_pdf, merge_images_to_pdf};
pub use qr::decode_qr_image;
pub use target_size::compress_image_to_size;
#[allow(unused_imports)]
pub(crate) use transform::compute_resize_dimensions;
pub use transform::{
    compress_image, encode_webp_optimized, flip_image, resize_image, rotate_image, strip_metadata,
    web_optimize_image,
};
#[cfg(test)]
use transform::{encode_webp_optimized_with, transform_image_with_im_runner};

use anyhow::{Context, Result};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub(super) struct TempFileGuard(pub(super) PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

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

pub(super) fn write_atomic_with_post<F>(
    output_path: &Path,
    optimize_png: bool,
    write: F,
) -> Result<PathBuf>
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

pub(super) fn write_atomic_with_post_with<F>(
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
