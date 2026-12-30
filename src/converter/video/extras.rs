use anyhow::{Context, Result};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::runner::{VideoProgressFn, apply_strip_metadata_args, run_ffmpeg_command};
use super::target_size::get_video_duration;
use crate::converter::{OutputPolicy, TempDirGuard};

pub fn convert_to_gif(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    duration_secs: f64,
    fps: u32,
) -> Result<PathBuf> {
    convert_to_gif_with_progress(input_path, custom_output_dir, duration_secs, fps, None)
}

pub(super) fn build_gif_command(
    input_path: &Path,
    output_path: &Path,
    duration_secs: f64,
    fps: u32,
    strip_metadata: bool,
) -> Command {
    let mut cmd = if duration_secs > 0.0 {
        // If `--gif-duration 0` is given, convert the entire video.
        let dur_str = duration_secs.to_string();
        crate::converter::ffmpeg_cmd_with_pre_args(
            input_path,
            [OsStr::new("-t"), OsStr::new(&dur_str)],
        )
    } else {
        crate::converter::ffmpeg_cmd(input_path)
    };
    cmd.arg("-threads")
        .arg(crate::converter::ffmpeg_threads().to_string())
        .arg("-vf")
        .arg(format!(
            "fps={},scale='min(640,iw)':'min(640,ih)':force_original_aspect_ratio=decrease:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse",
            fps.max(1)
        ));
    if strip_metadata {
        apply_strip_metadata_args(&mut cmd);
    }
    cmd.arg(output_path);
    cmd
}

pub fn convert_to_gif_with_progress(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    duration_secs: f64,
    fps: u32,
    on_progress: Option<VideoProgressFn<'_>>,
) -> Result<PathBuf> {
    convert_to_gif_with_progress_and_policy(
        input_path,
        custom_output_dir,
        duration_secs,
        fps,
        OutputPolicy::default(),
        on_progress,
    )
}

pub fn convert_to_gif_with_progress_and_policy(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    duration_secs: f64,
    fps: u32,
    policy: OutputPolicy,
    on_progress: Option<VideoProgressFn<'_>>,
) -> Result<PathBuf> {
    convert_to_gif_with_progress_policy_and_strip(
        input_path,
        custom_output_dir,
        duration_secs,
        fps,
        policy,
        false,
        on_progress,
    )
}

pub fn convert_to_gif_with_progress_policy_and_strip(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    duration_secs: f64,
    fps: u32,
    policy: OutputPolicy,
    strip_metadata: bool,
    on_progress: Option<VideoProgressFn<'_>>,
) -> Result<PathBuf> {
    let output_path = crate::converter::claim_output_path_with_policy(
        crate::converter::determine_output_path_with_policy(
            input_path,
            "gif",
            custom_output_dir,
            policy,
        ),
        policy,
    )?;
    crate::converter::ensure_parent_dir(&output_path)?;
    let pending = crate::converter::PendingOutput::new(&output_path);

    let cmd = build_gif_command(
        input_path,
        pending.path(),
        duration_secs,
        fps,
        strip_metadata,
    );

    if duration_secs > 0.0 {
        eprintln!(
            "{} ({:.0}s)",
            crate::i18n::t("warn_gif_duration_limit"),
            duration_secs
        );
    }

    let actual_dur = get_video_duration(input_path).ok();
    let total_dur = if duration_secs > 0.0 {
        Some(actual_dur.map_or(duration_secs, |actual| actual.min(duration_secs)))
    } else {
        actual_dur
    };

    run_ffmpeg_command(cmd, total_dur, on_progress)?;

    pending.commit_with_policy(policy)
}

static FRAMES_TEMP_COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(super) fn build_extract_frames_command(input_path: &Path, output_pattern: &Path) -> Command {
    let mut cmd = crate::converter::ffmpeg_cmd(input_path);
    cmd.arg("-threads")
        .arg(crate::converter::ffmpeg_threads().to_string())
        .arg("-vf")
        .arg("fps=1")
        .arg(output_pattern);
    cmd
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn is_exdev(err: &std::io::Error) -> bool {
    #[cfg(unix)]
    {
        err.raw_os_error() == Some(libc::EXDEV)
    }
    #[cfg(not(unix))]
    {
        let _ = err;
        true
    }
}

pub(super) fn commit_frames_dir(
    staging_dir: &Path,
    frames_dir: &Path,
    policy: OutputPolicy,
) -> Result<()> {
    let dest_parent = frames_dir
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    let same_parent = staging_dir.parent() == Some(dest_parent);
    let _dest_stage_guard;
    let commit_src: PathBuf = if same_parent {
        _dest_stage_guard = None;
        staging_dir.to_path_buf()
    } else {
        let cnt = FRAMES_TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dest_stage = dest_parent.join(format!(
            ".konvert_commit_frames_{}_{}",
            std::process::id(),
            cnt
        ));
        _dest_stage_guard = Some(TempDirGuard::new(dest_stage.clone()));
        match fs::rename(staging_dir, &dest_stage) {
            Ok(()) => {}
            Err(e) if is_exdev(&e) => {
                copy_dir_recursive(staging_dir, &dest_stage)?;
            }
            Err(e) => {
                return Err(e).with_context(|| {
                    format!(
                        "{}: {}",
                        crate::i18n::t("err_frames_dir_prepare"),
                        frames_dir.display()
                    )
                });
            }
        }
        dest_stage
    };

    if fs::symlink_metadata(frames_dir).is_ok() {
        let cnt = FRAMES_TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if policy.backup {
            let backup_dir = PathBuf::from(format!("{}.bak", frames_dir.to_string_lossy()));
            let old_backup = if fs::symlink_metadata(&backup_dir).is_ok() {
                let tmp =
                    dest_parent.join(format!(".konvert_old_bak_{}_{}", std::process::id(), cnt));
                fs::rename(&backup_dir, &tmp).with_context(|| {
                    format!(
                        "{}: {}",
                        crate::i18n::t("err_move_backup_dir"),
                        backup_dir.display()
                    )
                })?;
                Some(tmp)
            } else {
                None
            };

            if let Err(e) = fs::rename(frames_dir, &backup_dir) {
                if let Some(ref tmp) = old_backup {
                    let _ = fs::rename(tmp, &backup_dir);
                }
                return Err(e).with_context(|| {
                    format!(
                        "{}: {}",
                        crate::i18n::t("err_create_backup"),
                        backup_dir.display()
                    )
                });
            }

            if let Err(e) = fs::rename(&commit_src, frames_dir) {
                let _ = fs::rename(&backup_dir, frames_dir);
                if let Some(ref tmp) = old_backup {
                    let _ = fs::rename(tmp, &backup_dir);
                }
                return Err(e).with_context(|| {
                    format!(
                        "{}: {}",
                        crate::i18n::t("err_frames_dir_move"),
                        frames_dir.display()
                    )
                });
            }

            if let Some(tmp) = old_backup {
                let _ = fs::remove_dir_all(tmp);
            }
        } else {
            let old_dir = dest_parent.join(format!(
                ".konvert_old_frames_{}_{}",
                std::process::id(),
                cnt
            ));
            fs::rename(frames_dir, &old_dir).with_context(|| {
                format!(
                    "{}: {}",
                    crate::i18n::t("err_frames_dir_move"),
                    frames_dir.display()
                )
            })?;
            if let Err(e) = fs::rename(&commit_src, frames_dir) {
                let _ = fs::rename(&old_dir, frames_dir);
                return Err(e).with_context(|| {
                    format!(
                        "{}: {}",
                        crate::i18n::t("err_frames_dir_move"),
                        frames_dir.display()
                    )
                });
            }
            let _ = fs::remove_dir_all(old_dir);
        }
    } else {
        fs::rename(&commit_src, frames_dir).with_context(|| {
            format!(
                "{}: {}",
                crate::i18n::t("err_frames_dir_move"),
                frames_dir.display()
            )
        })?;
    }

    Ok(())
}

pub fn extract_frames(input_path: &Path, custom_output_dir: Option<&Path>) -> Result<PathBuf> {
    extract_frames_with_policy(input_path, custom_output_dir, OutputPolicy::default())
}

pub fn extract_frames_with_policy(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    let file_stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video");

    let base_dir = crate::converter::get_output_dir(input_path, custom_output_dir);
    fs::create_dir_all(&base_dir)?;
    let frames_dir = crate::converter::claim_output_path_with_policy(
        base_dir.join(format!("{}_frames", file_stem)),
        policy,
    )?;

    let cnt = FRAMES_TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let safe_base = crate::converter::safe_dir_for_pattern(&base_dir);
    let staging_dir = if base_dir.to_string_lossy().contains('%') {
        safe_base
    } else {
        safe_base.join(format!(
            ".konvert_tmp_frames_{}_{}",
            std::process::id(),
            cnt
        ))
    };
    fs::create_dir_all(&staging_dir)?;
    let _staging_guard = TempDirGuard::new(staging_dir.clone());

    let output_pattern = staging_dir.join("frame_%04d.png");
    let cmd = build_extract_frames_command(input_path, &output_pattern);

    run_ffmpeg_command::<fn(i32, &str)>(cmd, None, None)
        .with_context(|| crate::i18n::t("err_extract_frames"))?;

    commit_frames_dir(&staging_dir, &frames_dir, policy)?;

    Ok(frames_dir)
}

pub fn extract_audio(input_path: &Path, custom_output_dir: Option<&Path>) -> Result<PathBuf> {
    extract_audio_with_policy(input_path, custom_output_dir, OutputPolicy::default())
}

pub fn extract_audio_with_policy(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    extract_audio_with_policy_and_strip(input_path, custom_output_dir, policy, false)
}

pub fn extract_audio_with_policy_and_strip(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
    strip_metadata: bool,
) -> Result<PathBuf> {
    crate::converter::audio::convert_audio_with_policy_and_strip(
        input_path,
        "mp3",
        Some("256k"),
        custom_output_dir,
        policy,
        strip_metadata,
    )
}

pub(super) fn build_remove_audio_command(
    input_path: &Path,
    output_path: &Path,
    ext: &str,
    strip_metadata: bool,
) -> Command {
    let mut cmd = crate::converter::ffmpeg_cmd(input_path);
    cmd.arg("-threads")
        .arg(crate::converter::ffmpeg_threads().to_string())
        .args(["-c:v", "copy", "-an"]);
    if matches!(ext, "mp4" | "mov" | "m4v") {
        cmd.args(["-movflags", "+faststart"]);
    }
    if strip_metadata {
        apply_strip_metadata_args(&mut cmd);
    }
    cmd.arg(output_path);
    cmd
}

/// Strips all audio streams from a video file without re-encoding video (`-c:v copy -an`)
/// into `<stem>_muted.<ext>`.
pub fn remove_audio(input_path: &Path, custom_output_dir: Option<&Path>) -> Result<PathBuf> {
    remove_audio_with_policy(input_path, custom_output_dir, OutputPolicy::default())
}

pub fn remove_audio_with_policy(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    remove_audio_with_policy_and_strip(input_path, custom_output_dir, policy, false)
}

pub fn remove_audio_with_policy_and_strip(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
    strip_metadata: bool,
) -> Result<PathBuf> {
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4")
        .to_lowercase();
    let output_path = crate::converter::claim_output_path_with_policy(
        crate::converter::determine_suffixed_output_path(
            input_path,
            "muted",
            &ext,
            custom_output_dir,
        ),
        policy,
    )?;
    crate::converter::ensure_parent_dir(&output_path)?;
    let pending = crate::converter::PendingOutput::new(&output_path);

    let cmd = build_remove_audio_command(input_path, pending.path(), &ext, strip_metadata);

    run_ffmpeg_command::<fn(i32, &str)>(cmd, None, None).with_context(|| {
        format!(
            "{}: {}",
            crate::i18n::t("err_ffmpeg_failed"),
            output_path.display()
        )
    })?;

    pending.commit_with_policy(policy)
}
