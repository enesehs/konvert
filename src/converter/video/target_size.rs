use super::VideoProgressFn;
use super::hwaccel::{HwAccel, active_vaapi_device_path, resolve_hwaccel};
use super::run_ffmpeg_command;

static TWO_PASS_COUNTER: AtomicUsize = AtomicUsize::new(0);
use anyhow::{Context, Result, bail};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

pub(super) fn build_ffprobe_duration_command(input_path: &Path) -> Command {
    let mut cmd = crate::converter::ffprobe_cmd(input_path);
    cmd.args([
        "-show_entries",
        "format=duration",
        "-of",
        "default=noprint_wrappers=1:nokey=1",
    ]);
    cmd
}

pub fn get_video_duration(input_path: &Path) -> Result<f64> {
    let mut cmd = build_ffprobe_duration_command(input_path);
    let output = crate::process::run_tracked_output(&mut cmd)
        .with_context(|| crate::i18n::t("err_ffprobe_spawn"))?;

    if !output.status.success() {
        bail!(
            "{}: {}",
            crate::i18n::t("err_video_duration"),
            input_path.display()
        );
    }

    let s = String::from_utf8_lossy(&output.stdout);
    let duration: f64 = s
        .trim()
        .parse()
        .with_context(|| crate::i18n::t("err_video_duration_parse"))?;
    if !duration.is_finite() || duration <= 0.0 {
        bail!("{}: {}", crate::i18n::t("err_invalid_duration"), duration);
    }
    Ok(duration)
}

#[cfg(test)]
pub fn calculate_video_bitrates(
    target_bytes: u64,
    duration: f64,
) -> Result<(u32, u32, &'static str)> {
    calculate_video_bitrates_with_options(target_bytes, duration, false, None)
}

/// Computes `(video_kbps, audio_kbps, suffix)` for target-size encoding.
///
/// When `margin_already_applied` is `false` (generic `--target-size`), a 5% container/muxing
/// margin (`* 0.95`) is applied to `target_bytes` for initial bitrate sizing.
/// When `margin_already_applied` is `true` (e.g. `-t discord` after `apply_discord_headroom`),
/// `target_bytes` already includes the 5% headroom so no second `* 0.95` reduction is applied.
pub fn calculate_video_bitrates_with_options(
    target_bytes: u64,
    duration: f64,
    margin_already_applied: bool,
    suffix_override: Option<&'static str>,
) -> Result<(u32, u32, &'static str)> {
    if target_bytes == 0 {
        bail!("{}", crate::i18n::t("err_target_size_zero"));
    }
    if !duration.is_finite() || duration <= 0.0 {
        bail!("{}: {}", crate::i18n::t("err_invalid_duration"), duration);
    }

    let target_mb = (target_bytes as f64) / (1024.0 * 1024.0);
    let headroom_factor = if margin_already_applied { 1.0 } else { 0.95 };
    let available_bits = (target_bytes as f64) * 8.0 * headroom_factor;
    let total_kbps = ((available_bits / duration) / 1000.0) as u32;

    // Minimum 114 kbps (50 video + 64 audio) is required; lower cannot guarantee target size.
    if total_kbps < 114 {
        bail!(
            "{}: {:.0}s -> {:.1} MB",
            crate::i18n::t("err_target_size_not_reached"),
            duration,
            target_mb
        );
    }

    let audio_kbps: u32 = if total_kbps < 300 {
        64
    } else if total_kbps < 800 {
        96
    } else {
        128
    };

    let video_kbps = if total_kbps > audio_kbps + 50 {
        total_kbps - audio_kbps
    } else {
        50
    };

    // Fixed suffix only for exact preset targets; custom sizes use `target_size`.
    let suffix = suffix_override.unwrap_or(if target_bytes == 20 * 1024 * 1024 {
        "discord_20mb"
    } else if target_bytes == 8 * 1024 * 1024 {
        "discord_8mb"
    } else if target_bytes == 25 * 1024 * 1024 {
        "email_25mb"
    } else {
        "target_size"
    });

    Ok((video_kbps, audio_kbps, suffix))
}

pub(super) fn target_size_scale_filter(video_kbps: u32) -> Option<&'static str> {
    if video_kbps < 400 {
        Some(
            "scale=w='min(iw,854)':h='min(ih,480)':force_original_aspect_ratio=decrease:force_divisible_by=2",
        )
    } else if video_kbps < 900 {
        Some(
            "scale=w='min(iw,1280)':h='min(ih,720)':force_original_aspect_ratio=decrease:force_divisible_by=2",
        )
    } else {
        None
    }
}

struct PassLogGuard {
    dir: PathBuf,
    prefix: PathBuf,
}

impl PassLogGuard {
    fn create(pass_id: usize, attempt: usize) -> Result<Self> {
        let base_tmp = std::env::temp_dir();
        let pid = std::process::id();
        for salt in 0..64u32 {
            let dir = base_tmp.join(format!(
                "konvert_2pass_{}_{}_{}_{}",
                pid, pass_id, attempt, salt
            ));
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&dir) {
                Ok(()) => {
                    let prefix = dir.join("passlog");
                    return Ok(Self { dir, prefix });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    return Err(anyhow::anyhow!(
                        "Failed to create private 2-pass log directory {}: {}",
                        dir.display(),
                        e
                    ));
                }
            }
        }
        bail!("{}", crate::i18n::t("err_twopass_log_dir"));
    }

    fn prefix(&self) -> &Path {
        &self.prefix
    }
}

impl Drop for PassLogGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn configure_cpu_target_size_base(input_path: &Path, video_kbps: u32) -> Command {
    let maxrate_kbps = (f64::from(video_kbps) * 1.25).round() as u64;
    let bufsize_kbps = u64::from(video_kbps) * 2;
    let vf = target_size_scale_filter(video_kbps).unwrap_or(super::EVEN_DIMENSIONS_VF);

    let mut cmd = crate::converter::ffmpeg_cmd(input_path);
    cmd.arg("-threads")
        .arg(crate::converter::ffmpeg_threads().to_string())
        .arg("-c:v")
        .arg("libx264")
        .arg("-b:v")
        .arg(format!("{}k", video_kbps))
        .arg("-maxrate")
        .arg(format!("{}k", maxrate_kbps))
        .arg("-bufsize")
        .arg(format!("{}k", bufsize_kbps))
        .arg("-preset")
        .arg("medium")
        .arg("-pix_fmt")
        .arg("yuv420p")
        .arg("-vf")
        .arg(vf);
    cmd
}

pub(super) fn build_target_size_pass1_command(
    input_path: &Path,
    pass_log_prefix: &Path,
    video_kbps: u32,
) -> Command {
    let mut cmd = configure_cpu_target_size_base(input_path, video_kbps);
    cmd.args(["-pass", "1", "-passlogfile"])
        .arg(pass_log_prefix)
        .args(["-an", "-f", "null", "/dev/null"]);
    cmd
}

#[cfg(test)]
pub(super) fn build_target_size_pass2_command(
    input_path: &Path,
    output_path: &Path,
    pass_log_prefix: &Path,
    video_kbps: u32,
    audio_kbps: u32,
) -> Command {
    build_target_size_pass2_command_with_strip(
        input_path,
        output_path,
        pass_log_prefix,
        video_kbps,
        audio_kbps,
        false,
    )
}

pub(super) fn build_target_size_pass2_command_with_strip(
    input_path: &Path,
    output_path: &Path,
    pass_log_prefix: &Path,
    video_kbps: u32,
    audio_kbps: u32,
    strip_metadata: bool,
) -> Command {
    let mut cmd = configure_cpu_target_size_base(input_path, video_kbps);
    cmd.args(["-pass", "2", "-passlogfile"])
        .arg(pass_log_prefix)
        .args(["-movflags", "+faststart", "-c:a", "aac", "-b:a"])
        .arg(format!("{}k", audio_kbps));
    if strip_metadata {
        super::apply_strip_metadata_args(&mut cmd);
    }
    cmd.arg(output_path);
    cmd
}

#[cfg(test)]
pub(super) fn build_target_size_command(
    input_path: &Path,
    output_path: &Path,
    video_kbps: u32,
    audio_kbps: u32,
    hwaccel: HwAccel,
) -> Command {
    build_target_size_command_with_strip(
        input_path,
        output_path,
        video_kbps,
        audio_kbps,
        hwaccel,
        false,
    )
}

pub(super) fn build_target_size_command_with_strip(
    input_path: &Path,
    output_path: &Path,
    video_kbps: u32,
    audio_kbps: u32,
    hwaccel: HwAccel,
    strip_metadata: bool,
) -> Command {
    let scale_filter = target_size_scale_filter(video_kbps);
    if hwaccel == HwAccel::None {
        let mut cmd = configure_cpu_target_size_base(input_path, video_kbps);
        cmd.args(["-movflags", "+faststart", "-c:a", "aac", "-b:a"])
            .arg(format!("{}k", audio_kbps));
        if strip_metadata {
            super::apply_strip_metadata_args(&mut cmd);
        }
        cmd.arg(output_path);
        return cmd;
    }

    let maxrate_kbps = (f64::from(video_kbps) * 1.25).round() as u64;
    let bufsize_kbps = u64::from(video_kbps) * 2;

    let mut cmd = if hwaccel == HwAccel::Vaapi {
        crate::converter::ffmpeg_cmd_with_pre_args(
            input_path,
            [
                OsStr::new("-vaapi_device"),
                active_vaapi_device_path().as_os_str(),
            ],
        )
    } else {
        crate::converter::ffmpeg_cmd(input_path)
    };
    cmd.arg("-threads")
        .arg(crate::converter::ffmpeg_threads().to_string());

    match hwaccel {
        HwAccel::Nvenc => {
            cmd.arg("-vf")
                .arg(scale_filter.unwrap_or(super::EVEN_DIMENSIONS_VF));
            cmd.arg("-c:v")
                .arg("h264_nvenc")
                .arg("-preset")
                .arg("p4")
                .arg("-b:v")
                .arg(format!("{}k", video_kbps))
                .arg("-maxrate")
                .arg(format!("{}k", maxrate_kbps))
                .arg("-bufsize")
                .arg(format!("{}k", bufsize_kbps))
                .arg("-pix_fmt")
                .arg("yuv420p");
        }
        HwAccel::Vaapi => {
            let vf = format!(
                "{},format=nv12,hwupload",
                scale_filter.unwrap_or(super::EVEN_DIMENSIONS_VF)
            );
            cmd.arg("-vf")
                .arg(vf)
                .arg("-c:v")
                .arg("h264_vaapi")
                .arg("-rc_mode")
                .arg("VBR")
                .arg("-b:v")
                .arg(format!("{}k", video_kbps))
                .arg("-maxrate")
                .arg(format!("{}k", maxrate_kbps))
                .arg("-bufsize")
                .arg(format!("{}k", bufsize_kbps));
        }
        HwAccel::None => unreachable!(),
    }

    cmd.args(["-movflags", "+faststart"])
        .arg("-c:a")
        .arg("aac")
        .arg("-b:a")
        .arg(format!("{}k", audio_kbps));
    if strip_metadata {
        super::apply_strip_metadata_args(&mut cmd);
    }
    cmd.arg(output_path);
    cmd
}

pub(super) fn next_backoff_video_kbps(
    current_video_kbps: u32,
    audio_kbps: u32,
    last_output_bytes: Option<u64>,
    target_bytes: u64,
) -> Option<u32> {
    if current_video_kbps <= 50 {
        return None;
    }
    let fallback = ((f64::from(current_video_kbps)) * 0.8).round() as u32;
    let next = match last_output_bytes {
        Some(last_bytes) if last_bytes > target_bytes && target_bytes > 0 => {
            let ratio = (target_bytes as f64) / (last_bytes as f64);
            let current_total = (u64::from(current_video_kbps) + u64::from(audio_kbps)) as f64;
            let target_total = current_total * ratio * 0.95;
            let proportional = (target_total - f64::from(audio_kbps)).round();
            let max_step = (f64::from(current_video_kbps) * 0.9).floor();
            let capped = proportional.min(max_step);
            if !capped.is_finite() || capped < 50.0 {
                return None;
            }
            (capped as u32).min(current_video_kbps.saturating_sub(1))
        }
        _ => fallback,
    };
    if next < 50 { None } else { Some(next) }
}

pub fn compress_video_to_size(
    input_path: &Path,
    target_bytes: u64,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    compress_video_to_size_with_progress(input_path, target_bytes, custom_output_dir, None, None)
}

/// Compresses a video to fit within `target_bytes` using 2-pass libx264 (CPU) or hardware VBR.
/// Outputs H.264 video + AAC audio in an `.mp4` container (`+faststart`) for universal playback
/// across Discord, email clients, and browsers.
pub fn compress_video_to_size_with_progress(
    input_path: &Path,
    target_bytes: u64,
    custom_output_dir: Option<&Path>,
    hwaccel_mode: Option<&str>,
    on_progress: Option<VideoProgressFn<'_>>,
) -> Result<PathBuf> {
    compress_video_to_size_with_progress_and_policy(
        input_path,
        target_bytes,
        custom_output_dir,
        hwaccel_mode,
        crate::converter::OutputPolicy::default(),
        on_progress,
    )
}

pub fn compress_video_to_size_with_progress_and_policy(
    input_path: &Path,
    target_bytes: u64,
    custom_output_dir: Option<&Path>,
    hwaccel_mode: Option<&str>,
    policy: crate::converter::OutputPolicy,
    on_progress: Option<VideoProgressFn<'_>>,
) -> Result<PathBuf> {
    compress_video_to_target_with_progress_and_policy(
        input_path,
        target_bytes,
        false,
        None,
        false,
        custom_output_dir,
        hwaccel_mode,
        policy,
        on_progress,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn compress_video_to_target_with_progress_and_policy(
    input_path: &Path,
    target_bytes: u64,
    margin_already_applied: bool,
    suffix_override: Option<&'static str>,
    strip_metadata: bool,
    custom_output_dir: Option<&Path>,
    hwaccel_mode: Option<&str>,
    policy: crate::converter::OutputPolicy,
    mut on_progress: Option<VideoProgressFn<'_>>,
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

    let duration = get_video_duration(input_path)?;
    let (initial_video_kbps, audio_kbps, suffix) = calculate_video_bitrates_with_options(
        target_bytes,
        duration,
        margin_already_applied,
        suffix_override,
    )?;

    let output_path = crate::converter::claim_output_path_with_policy(
        crate::converter::determine_suffixed_output_path(
            input_path,
            suffix,
            "mp4",
            custom_output_dir,
        ),
        policy,
    )?;
    crate::converter::ensure_parent_dir(&output_path)?;
    let pending = crate::converter::PendingOutput::new(&output_path);

    let mut effective_hwaccel = resolve_hwaccel(hwaccel_mode);

    // Single-pass can overshoot target: measure output and retry with proportional backoff
    // up to 3 times (target size contract).
    let mut video_kbps = initial_video_kbps;
    let mut last_size: Option<u64> = None;
    let mut best_size: Option<u64> = None;

    for attempt in 0..3 {
        if attempt > 0 {
            let Some(next_kbps) =
                next_backoff_video_kbps(video_kbps, audio_kbps, last_size, target_bytes)
            else {
                break;
            };
            video_kbps = next_kbps;
            last_size = None;
        }

        if effective_hwaccel == HwAccel::None {
            let pass_id = TWO_PASS_COUNTER.fetch_add(1, Ordering::Relaxed);
            let guard = PassLogGuard::create(pass_id, attempt)?;
            let pass_log_prefix = guard.prefix().to_path_buf();
            let pass1_cmd =
                build_target_size_pass1_command(input_path, &pass_log_prefix, video_kbps);
            match run_ffmpeg_command::<fn(i32, &str)>(pass1_cmd, Some(duration), None) {
                Ok(()) => {
                    let pass2_cmd = build_target_size_pass2_command_with_strip(
                        input_path,
                        pending.path(),
                        &pass_log_prefix,
                        video_kbps,
                        audio_kbps,
                        strip_metadata,
                    );
                    let prog_cb = on_progress.as_deref_mut();
                    run_ffmpeg_command(pass2_cmd, Some(duration), prog_cb)?;
                }
                Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
                Err(_) => {
                    crate::logger::warn(
                        "Two-pass analysis failed, falling back to single-pass CPU bitrate encoding...",
                    );
                    let single_cmd = build_target_size_command_with_strip(
                        input_path,
                        pending.path(),
                        video_kbps,
                        audio_kbps,
                        HwAccel::None,
                        strip_metadata,
                    );
                    let prog_cb = on_progress.as_deref_mut();
                    run_ffmpeg_command(single_cmd, Some(duration), prog_cb)?;
                }
            }
        } else {
            let cmd = build_target_size_command_with_strip(
                input_path,
                pending.path(),
                video_kbps,
                audio_kbps,
                effective_hwaccel,
                strip_metadata,
            );
            let prog_cb = on_progress.as_deref_mut();
            let res = run_ffmpeg_command(cmd, Some(duration), prog_cb);
            if let Err(err) = res {
                if crate::process::is_cancelled_error(&err) {
                    return Err(err);
                }
                crate::logger::warn(
                    "Hardware acceleration failed for target size compression, falling back to CPU encoder...",
                );
                effective_hwaccel = HwAccel::None;
                let fallback_cmd = build_target_size_command_with_strip(
                    input_path,
                    pending.path(),
                    video_kbps,
                    audio_kbps,
                    HwAccel::None,
                    strip_metadata,
                );
                let prog_cb2 = on_progress.as_deref_mut();
                run_ffmpeg_command(fallback_cmd, Some(duration), prog_cb2)?;
            }
        }

        let Ok(meta) = fs::metadata(pending.path()) else {
            continue;
        };
        let size = meta.len();
        if size == 0 {
            let _ = fs::remove_file(pending.path());
            continue;
        }
        if size <= target_bytes {
            return pending.commit_with_policy(policy);
        }
        last_size = Some(size);
        best_size = Some(best_size.map_or(size, |best| best.min(size)));
    }

    drop(pending);
    if let Some(size) = best_size {
        bail!(
            "{}: {} -> {}",
            crate::i18n::t("err_target_size_not_reached"),
            crate::history::format_bytes(target_bytes),
            crate::history::format_bytes(size)
        );
    }
    bail!("{}", crate::i18n::t("err_video_target_size_failed"))
}
