mod hwaccel;
mod target_size;

pub use hwaccel::{
    HwAccel, detect_hardware_acceleration, probe_av1_nvenc, probe_av1_vaapi,
    probe_av1_vaapi_device, probe_nvenc, probe_vaapi, probe_vaapi_device, probe_vp9_vaapi,
    probe_vp9_vaapi_device, resolve_hwaccel,
};
use hwaccel::{active_vaapi_device_path, map_crf_to_63, map_crf_to_vaapi_255, map_svtav1_preset};
#[cfg(test)]
use target_size::{
    build_ffprobe_duration_command, build_target_size_command, build_target_size_pass1_command,
    build_target_size_pass2_command, calculate_video_bitrates, next_backoff_video_kbps,
};
pub use target_size::{
    calculate_video_bitrates_with_options, compress_video_to_size,
    compress_video_to_size_with_progress, compress_video_to_size_with_progress_and_policy,
    compress_video_to_target_with_progress_and_policy, get_video_duration,
};

pub(super) fn apply_strip_metadata_args(cmd: &mut Command) {
    cmd.args([
        "-map_metadata",
        "-1",
        "-map_metadata:s",
        "-1",
        "-map_chapters",
        "-1",
        "-fflags",
        "+bitexact",
    ]);
}

pub(super) const EVEN_DIMENSIONS_VF: &str =
    "scale=iw:ih:force_original_aspect_ratio=decrease:force_divisible_by=2";
const VAAPI_EVEN_DIMENSIONS_VF: &str =
    "scale=iw:ih:force_original_aspect_ratio=decrease:force_divisible_by=2,format=nv12,hwupload";

use crate::converter::{OutputPolicy, TempDirGuard};
use anyhow::{Context, Result, bail};
use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};
use std::process::{ChildStderr, Command, Stdio};

pub fn is_supported_video_target(target: &str) -> bool {
    matches!(
        target.to_lowercase().as_str(),
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "flv" | "av1" | "3gp"
    )
}

pub type VideoProgressFn<'a> = &'a mut (dyn FnMut(i32, &str) + 'a);

fn spawn_stderr_collector(mut stderr: ChildStderr) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        const MAX_STDERR_BYTES: usize = 4096;
        let mut ring: std::collections::VecDeque<u8> =
            std::collections::VecDeque::with_capacity(MAX_STDERR_BYTES);
        let mut chunk = [0u8; 1024];
        while let Ok(n) = stderr.read(&mut chunk) {
            if n == 0 {
                break;
            }
            let take_from = n.saturating_sub(MAX_STDERR_BYTES);
            let slice = &chunk[take_from..n];
            let overflow = (ring.len() + slice.len()).saturating_sub(MAX_STDERR_BYTES);
            for _ in 0..overflow {
                ring.pop_front();
            }
            ring.extend(slice);
        }
        let contiguous = ring.make_contiguous();
        String::from_utf8_lossy(contiguous).into_owned()
    })
}

fn summarize_ffmpeg_stderr(stderr_tail: &str) -> String {
    let lines: Vec<&str> = stderr_tail
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return String::new();
    }
    let start = lines.len().saturating_sub(4);
    let joined = lines[start..].join(" | ");
    let mut clipped: String = joined.chars().take(500).collect();
    if joined.chars().count() > 500 {
        clipped.push_str("...");
    }
    crate::logger::error(&format!("FFmpeg stderr: {}", clipped));
    clipped
}

pub fn run_ffmpeg_command<F>(
    mut cmd: Command,
    duration_secs: Option<f64>,
    on_progress: Option<&mut F>,
) -> Result<()>
where
    F: FnMut(i32, &str) + ?Sized,
{
    crate::process::wait_if_paused_or_cancelled()?;

    if let Some(cb) = on_progress {
        cmd.arg("-nostdin")
            .arg("-progress")
            .arg("pipe:1")
            .arg("-nostats");
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        crate::process::configure_tracked_command(&mut cmd);

        let mut child = cmd
            .spawn()
            .with_context(|| crate::i18n::t("err_ffmpeg_spawn"))?;
        let child_guard = crate::process::register_running_child(child.id());
        let stderr_handle = child.stderr.take().map(spawn_stderr_collector);

        if let Some(stdout) = child.stdout.take() {
            let mut reader = std::io::BufReader::new(stdout);
            let mut last_emit = std::time::Instant::now();
            let mut current_speed = 1.0f64;
            let mut line = String::with_capacity(128);

            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                if let Some((k, v)) = line.split_once('=') {
                    let k = k.trim();
                    let v = v.trim();
                    if k == "speed"
                        && let Some(s) = v.strip_suffix('x')
                        && let Ok(sp) = s.parse::<f64>()
                        && sp > 0.05
                    {
                        current_speed = sp;
                    } else if (k == "out_time_us" || k == "out_time_ms")
                        && let Ok(us) = v.parse::<i64>()
                    {
                        if us < 0 {
                            line.clear();
                            continue;
                        }
                        let cur_secs = (us as f64) / 1_000_000.0;
                        if let Some(total_dur) = duration_secs
                            && total_dur > 0.0
                        {
                            let pct = ((cur_secs / total_dur) * 100.0).clamp(0.0, 99.0) as i32;
                            let remaining = ((total_dur - cur_secs) / current_speed).max(0.0);
                            if last_emit.elapsed().as_millis() >= 250 {
                                let rem_secs = remaining.round() as u64;
                                let eta_str = if rem_secs < 60 {
                                    format!(" (ETA: {}s)", rem_secs)
                                } else {
                                    format!(" (ETA: {}m {}s)", rem_secs / 60, rem_secs % 60)
                                };
                                let detail = format!("{}%{}", pct, eta_str);
                                cb(pct, &detail);
                                last_emit = std::time::Instant::now();
                            }
                        }
                    }
                }
                line.clear();
            }
        }

        let status = child
            .wait()
            .with_context(|| crate::i18n::t("err_ffmpeg_wait"))?;
        drop(child_guard);
        let stderr_tail = stderr_handle
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        if crate::process::is_job_cancelled() {
            return Err(crate::process::cancelled_error());
        }
        if !status.success() {
            let summary = summarize_ffmpeg_stderr(&stderr_tail);
            if summary.is_empty() {
                bail!("{}", crate::i18n::t("err_ffmpeg_failed"));
            }
            bail!("{}: {}", crate::i18n::t("err_ffmpeg_failed"), summary);
        }
    } else {
        cmd.arg("-nostdin");
        cmd.stdout(Stdio::null());
        cmd.stderr(Stdio::piped());
        crate::process::configure_tracked_command(&mut cmd);

        let mut child = cmd
            .spawn()
            .with_context(|| crate::i18n::t("err_ffmpeg_spawn"))?;
        let child_guard = crate::process::register_running_child(child.id());
        let stderr_handle = child.stderr.take().map(spawn_stderr_collector);
        let status = child
            .wait()
            .with_context(|| crate::i18n::t("err_ffmpeg_wait"))?;
        drop(child_guard);
        let stderr_tail = stderr_handle
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        if crate::process::is_job_cancelled() {
            return Err(crate::process::cancelled_error());
        }
        if !status.success() {
            let summary = summarize_ffmpeg_stderr(&stderr_tail);
            if summary.is_empty() {
                bail!("{}", crate::i18n::t("err_ffmpeg_failed"));
            }
            bail!("{}: {}", crate::i18n::t("err_ffmpeg_failed"), summary);
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn build_convert_command(
    input_path: &Path,
    output_path: &Path,
    target: &str,
    crf: Option<u8>,
    preset: Option<&str>,
    lossless: bool,
    hwaccel: HwAccel,
) -> Command {
    build_convert_command_with_strip(
        input_path,
        output_path,
        target,
        crf,
        preset,
        lossless,
        hwaccel,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_convert_command_with_strip(
    input_path: &Path,
    output_path: &Path,
    target: &str,
    crf: Option<u8>,
    preset: Option<&str>,
    lossless: bool,
    hwaccel: HwAccel,
    strip_metadata: bool,
) -> Command {
    let vaapi_device = if !lossless && hwaccel == HwAccel::Vaapi {
        match target {
            "webm" => probe_vp9_vaapi_device(),
            "av1" => probe_av1_vaapi_device(),
            "avi" | "flv" | "3gp" => None,
            _ => probe_vaapi_device(),
        }
    } else {
        None
    };

    let mut cmd = if let Some(dev) = vaapi_device {
        crate::converter::ffmpeg_cmd_with_pre_args(
            input_path,
            [OsStr::new("-vaapi_device"), dev.as_os_str()],
        )
    } else {
        crate::converter::ffmpeg_cmd(input_path)
    };

    cmd.arg("-threads")
        .arg(crate::converter::ffmpeg_threads().to_string());

    if lossless {
        match target {
            "webm" => {
                cmd.args([
                    "-c:v",
                    "libvpx-vp9",
                    "-lossless",
                    "1",
                    "-deadline",
                    "good",
                    "-cpu-used",
                    "2",
                    "-row-mt",
                    "1",
                    "-c:a",
                    "libopus",
                ]);
            }
            "av1" => {
                cmd.args([
                    "-vf",
                    EVEN_DIMENSIONS_VF,
                    "-c:v",
                    "libsvtav1",
                    "-svtav1-params",
                    "lossless=1",
                    "-preset",
                    "6",
                    "-pix_fmt",
                    "yuv420p",
                    "-movflags",
                    "+faststart",
                    "-c:a",
                    "aac",
                ]);
            }
            "3gp" => {
                cmd.args([
                    "-vf",
                    EVEN_DIMENSIONS_VF,
                    "-c:v",
                    "libx264",
                    "-pix_fmt",
                    "yuv420p",
                    "-crf",
                    "0",
                    "-c:a",
                    "aac",
                    "-ar",
                    "44100",
                    "-ac",
                    "2",
                    "-movflags",
                    "+faststart",
                ]);
            }
            "avi" => {
                cmd.args(["-c:v", "ffv1", "-c:a", "pcm_s16le"]);
            }
            "flv" => {
                cmd.args([
                    "-vf",
                    EVEN_DIMENSIONS_VF,
                    "-c:v",
                    "libx264",
                    "-crf",
                    "0",
                    "-pix_fmt",
                    "yuv420p",
                    "-c:a",
                    "aac",
                ]);
            }
            _ => {
                cmd.args(["-vf", EVEN_DIMENSIONS_VF]);
                match hwaccel {
                    HwAccel::Nvenc => {
                        cmd.args([
                            "-c:v",
                            "h264_nvenc",
                            "-preset",
                            "p7",
                            "-tune",
                            "lossless",
                            "-pix_fmt",
                            "yuv420p",
                            "-c:a",
                            "aac",
                        ]);
                    }
                    _ => {
                        cmd.args([
                            "-c:v", "libx264", "-crf", "0", "-pix_fmt", "yuv420p", "-c:a", "aac",
                        ]);
                    }
                }
                if target == "mp4" || target == "mov" {
                    cmd.args(["-movflags", "+faststart"]);
                }
            }
        }
    } else {
        match target {
            "av1" => {
                let raw_crf = crf.unwrap_or(28).min(51);
                match hwaccel {
                    HwAccel::Nvenc if probe_av1_nvenc() => {
                        cmd.args([
                            "-vf",
                            EVEN_DIMENSIONS_VF,
                            "-c:v",
                            "av1_nvenc",
                            "-preset",
                            "p4",
                            "-rc",
                            "vbr",
                            "-b:v",
                            "0",
                            "-cq:v",
                            &raw_crf.to_string(),
                            "-pix_fmt",
                            "yuv420p",
                            "-movflags",
                            "+faststart",
                            "-c:a",
                            "aac",
                        ]);
                    }
                    HwAccel::Vaapi if probe_av1_vaapi() => {
                        let q = map_crf_to_vaapi_255(raw_crf).to_string();
                        cmd.args([
                            "-vf",
                            VAAPI_EVEN_DIMENSIONS_VF,
                            "-c:v",
                            "av1_vaapi",
                            "-rc_mode",
                            "CQP",
                            "-global_quality",
                            &q,
                            "-movflags",
                            "+faststart",
                            "-c:a",
                            "aac",
                        ]);
                    }
                    _ => {
                        let crf_63 = map_crf_to_63(raw_crf).to_string();
                        let svt_preset = map_svtav1_preset(preset);
                        cmd.args([
                            "-vf",
                            EVEN_DIMENSIONS_VF,
                            "-c:v",
                            "libsvtav1",
                            "-crf",
                            &crf_63,
                            "-preset",
                            &svt_preset,
                            "-pix_fmt",
                            "yuv420p",
                            "-movflags",
                            "+faststart",
                            "-c:a",
                            "aac",
                        ]);
                    }
                }
            }
            "webm" => {
                let raw_crf = crf.unwrap_or(26).min(51);
                match hwaccel {
                    HwAccel::Vaapi if probe_vp9_vaapi() => {
                        let q = map_crf_to_vaapi_255(raw_crf).to_string();
                        cmd.args([
                            "-vf",
                            VAAPI_EVEN_DIMENSIONS_VF,
                            "-c:v",
                            "vp9_vaapi",
                            "-rc_mode",
                            "CQP",
                            "-global_quality",
                            &q,
                            "-c:a",
                            "libopus",
                            "-b:a",
                            "128k",
                        ]);
                    }
                    _ => {
                        let crf_63 = map_crf_to_63(raw_crf).to_string();
                        cmd.args([
                            "-vf",
                            EVEN_DIMENSIONS_VF,
                            "-c:v",
                            "libvpx-vp9",
                            "-b:v",
                            "0",
                            "-crf",
                            &crf_63,
                            "-deadline",
                            "good",
                            "-cpu-used",
                            "2",
                            "-row-mt",
                            "1",
                            "-pix_fmt",
                            "yuv420p",
                            "-c:a",
                            "libopus",
                            "-b:a",
                            "128k",
                        ]);
                    }
                }
            }
            "avi" => {
                cmd.args(["-c:v", "mpeg4", "-qscale:v", "3", "-c:a", "mp3"]);
            }
            "flv" => {
                cmd.args(["-c:v", "flv1", "-qscale:v", "3", "-c:a", "mp3"]);
            }
            "3gp" => {
                let crf_val = crf.unwrap_or(23).min(51);
                cmd.args([
                    "-vf",
                    EVEN_DIMENSIONS_VF,
                    "-c:v",
                    "libx264",
                    "-profile:v",
                    "baseline",
                    "-level",
                    "3.0",
                    "-pix_fmt",
                    "yuv420p",
                    "-crf",
                    &crf_val.to_string(),
                    "-c:a",
                    "aac",
                    "-ar",
                    "44100",
                    "-ac",
                    "2",
                    "-movflags",
                    "+faststart",
                ]);
            }
            _ => {
                let crf_val = crf.unwrap_or(23).min(51);
                match hwaccel {
                    HwAccel::Nvenc => {
                        cmd.args([
                            "-vf",
                            EVEN_DIMENSIONS_VF,
                            "-c:v",
                            "h264_nvenc",
                            "-preset",
                            "p4",
                            "-rc",
                            "vbr",
                            "-b:v",
                            "0",
                            "-cq:v",
                            &crf_val.to_string(),
                            "-pix_fmt",
                            "yuv420p",
                            "-c:a",
                            "aac",
                        ]);
                    }
                    HwAccel::Vaapi => {
                        cmd.args([
                            "-vf",
                            VAAPI_EVEN_DIMENSIONS_VF,
                            "-c:v",
                            "h264_vaapi",
                            "-qp",
                            &crf_val.to_string(),
                            "-c:a",
                            "aac",
                        ]);
                    }
                    HwAccel::None => {
                        cmd.args([
                            "-vf",
                            EVEN_DIMENSIONS_VF,
                            "-c:v",
                            "libx264",
                            "-crf",
                            &crf_val.to_string(),
                            "-pix_fmt",
                            "yuv420p",
                            "-c:a",
                            "aac",
                        ]);
                        if let Some(p) = preset {
                            cmd.arg("-preset").arg(p);
                        }
                    }
                }
                if target == "mp4" || target == "mov" {
                    cmd.args(["-movflags", "+faststart"]);
                }
            }
        }
    }

    if strip_metadata {
        apply_strip_metadata_args(&mut cmd);
    }

    cmd.arg(output_path);
    cmd
}

pub fn convert_video(
    input_path: &Path,
    target_ext: &str,
    crf: Option<u8>,
    preset: Option<&str>,
    lossless: bool,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    convert_video_with_progress(
        input_path,
        target_ext,
        crf,
        preset,
        lossless,
        None,
        custom_output_dir,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn convert_video_with_progress(
    input_path: &Path,
    target_ext: &str,
    crf: Option<u8>,
    preset: Option<&str>,
    lossless: bool,
    hwaccel_mode: Option<&str>,
    custom_output_dir: Option<&Path>,
    on_progress: Option<VideoProgressFn<'_>>,
) -> Result<PathBuf> {
    convert_video_with_progress_and_policy(
        input_path,
        target_ext,
        crf,
        preset,
        lossless,
        hwaccel_mode,
        custom_output_dir,
        OutputPolicy::default(),
        on_progress,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn convert_video_with_progress_and_policy(
    input_path: &Path,
    target_ext: &str,
    crf: Option<u8>,
    preset: Option<&str>,
    lossless: bool,
    hwaccel_mode: Option<&str>,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
    on_progress: Option<VideoProgressFn<'_>>,
) -> Result<PathBuf> {
    convert_video_with_progress_policy_and_strip(
        input_path,
        target_ext,
        crf,
        preset,
        lossless,
        hwaccel_mode,
        custom_output_dir,
        policy,
        false,
        on_progress,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn convert_video_with_progress_policy_and_strip(
    input_path: &Path,
    target_ext: &str,
    crf: Option<u8>,
    preset: Option<&str>,
    lossless: bool,
    hwaccel_mode: Option<&str>,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
    strip_metadata: bool,
    mut on_progress: Option<VideoProgressFn<'_>>,
) -> Result<PathBuf> {
    let target = target_ext.to_lowercase();
    let output_path = if target == "av1" {
        crate::converter::claim_output_path_with_policy(
            crate::converter::determine_suffixed_output_path(
                input_path,
                "av1",
                "mp4",
                custom_output_dir,
            ),
            policy,
        )?
    } else {
        crate::converter::claim_output_path_with_policy(
            crate::converter::determine_output_path_with_policy(
                input_path,
                &target,
                custom_output_dir,
                policy,
            ),
            policy,
        )?
    };
    crate::converter::ensure_parent_dir(&output_path)?;
    let pending = crate::converter::PendingOutput::new(&output_path);

    let duration = if on_progress.is_some() {
        get_video_duration(input_path).ok()
    } else {
        None
    };

    let effective_hwaccel = resolve_hwaccel(hwaccel_mode);
    let cmd = build_convert_command_with_strip(
        input_path,
        pending.path(),
        &target,
        crf,
        preset,
        lossless,
        effective_hwaccel,
        strip_metadata,
    );

    let res = run_ffmpeg_command(cmd, duration, on_progress.as_deref_mut());
    match res {
        Ok(()) => {}
        Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
        Err(err) => {
            if effective_hwaccel != HwAccel::None {
                crate::logger::warn(
                    "Hardware acceleration conversion failed, falling back to CPU encoder...",
                );
                let fallback_cmd = build_convert_command_with_strip(
                    input_path,
                    pending.path(),
                    &target,
                    crf,
                    preset,
                    lossless,
                    HwAccel::None,
                    strip_metadata,
                );
                run_ffmpeg_command(fallback_cmd, duration, on_progress)?;
            } else {
                return Err(err);
            }
        }
    }

    pending.commit_with_policy(policy)
}

pub fn convert_to_gif(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    duration_secs: f64,
    fps: u32,
) -> Result<PathBuf> {
    convert_to_gif_with_progress(input_path, custom_output_dir, duration_secs, fps, None)
}

fn build_gif_command(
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

fn build_extract_frames_command(input_path: &Path, output_pattern: &Path) -> Command {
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

fn commit_frames_dir(staging_dir: &Path, frames_dir: &Path, policy: OutputPolicy) -> Result<()> {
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

pub fn compress_video(input_path: &Path, custom_output_dir: Option<&Path>) -> Result<PathBuf> {
    compress_video_with_progress(input_path, custom_output_dir, None, None)
}

fn build_compress_command(
    input_path: &Path,
    output_path: &Path,
    hw: HwAccel,
    strip_metadata: bool,
) -> Command {
    let mut cmd = if hw == HwAccel::Vaapi {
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

    match hw {
        HwAccel::Nvenc => {
            cmd.args([
                "-vf",
                EVEN_DIMENSIONS_VF,
                "-c:v",
                "h264_nvenc",
                "-preset",
                "p4",
                "-rc",
                "vbr",
                "-b:v",
                "0",
                "-cq:v",
                "28",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
                "-c:a",
                "aac",
                "-b:a",
                "128k",
            ]);
        }
        HwAccel::Vaapi => {
            cmd.args([
                "-vf",
                VAAPI_EVEN_DIMENSIONS_VF,
                "-c:v",
                "h264_vaapi",
                "-qp",
                "28",
                "-movflags",
                "+faststart",
                "-c:a",
                "aac",
                "-b:a",
                "128k",
            ]);
        }
        HwAccel::None => {
            cmd.args([
                "-vf",
                EVEN_DIMENSIONS_VF,
                "-c:v",
                "libx264",
                "-crf",
                "28",
                "-preset",
                "slow",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
                "-c:a",
                "aac",
                "-b:a",
                "128k",
            ]);
        }
    }
    if strip_metadata {
        apply_strip_metadata_args(&mut cmd);
    }
    cmd.arg(output_path);
    cmd
}

pub fn compress_video_with_progress(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    hwaccel_mode: Option<&str>,
    on_progress: Option<VideoProgressFn<'_>>,
) -> Result<PathBuf> {
    compress_video_with_progress_and_policy(
        input_path,
        custom_output_dir,
        hwaccel_mode,
        OutputPolicy::default(),
        on_progress,
    )
}

pub fn compress_video_with_progress_and_policy(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    hwaccel_mode: Option<&str>,
    policy: OutputPolicy,
    on_progress: Option<VideoProgressFn<'_>>,
) -> Result<PathBuf> {
    compress_video_with_progress_policy_and_strip(
        input_path,
        custom_output_dir,
        hwaccel_mode,
        policy,
        false,
        on_progress,
    )
}

pub fn compress_video_with_progress_policy_and_strip(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    hwaccel_mode: Option<&str>,
    policy: OutputPolicy,
    strip_metadata: bool,
    mut on_progress: Option<VideoProgressFn<'_>>,
) -> Result<PathBuf> {
    let output_path = crate::converter::claim_output_path_with_policy(
        crate::converter::determine_suffixed_output_path(
            input_path,
            "compressed",
            "mp4",
            custom_output_dir,
        ),
        policy,
    )?;
    crate::converter::ensure_parent_dir(&output_path)?;
    let pending = crate::converter::PendingOutput::new(&output_path);

    let duration = if on_progress.is_some() {
        get_video_duration(input_path).ok()
    } else {
        None
    };

    let effective_hwaccel = resolve_hwaccel(hwaccel_mode);

    let res = run_ffmpeg_command(
        build_compress_command(
            input_path,
            pending.path(),
            effective_hwaccel,
            strip_metadata,
        ),
        duration,
        on_progress.as_deref_mut(),
    );
    match res {
        Ok(()) => {}
        Err(err) if crate::process::is_cancelled_error(&err) => return Err(err),
        Err(err) => {
            if effective_hwaccel != HwAccel::None {
                crate::logger::warn(
                    "Hardware accelerated compression failed, falling back to CPU encoder...",
                );
                run_ffmpeg_command(
                    build_compress_command(
                        input_path,
                        pending.path(),
                        HwAccel::None,
                        strip_metadata,
                    ),
                    duration,
                    on_progress,
                )?;
            } else {
                return Err(err);
            }
        }
    }

    pending.commit_with_policy(policy)
}

fn build_strip_metadata_command(input_path: &Path, output_path: &Path, ext: &str) -> Command {
    let mut cmd = crate::converter::ffmpeg_cmd(input_path);
    cmd.args([
        "-threads",
        &crate::converter::ffmpeg_threads().to_string(),
        "-map",
        "0",
        "-map",
        "-0:d",
        "-map_metadata",
        "-1",
        "-map_metadata:s",
        "-1",
        "-map_chapters",
        "-1",
        "-fflags",
        "+bitexact",
        "-c",
        "copy",
    ]);
    if matches!(ext, "mp4" | "mov" | "m4v") {
        cmd.args(["-movflags", "+faststart"]);
    }
    cmd.arg(output_path);
    cmd
}

pub fn strip_video_metadata(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    strip_video_metadata_with_policy(input_path, custom_output_dir, OutputPolicy::default())
}

pub fn strip_video_metadata_with_policy(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4")
        .to_lowercase();
    let output_path = crate::converter::claim_output_path_with_policy(
        crate::converter::determine_suffixed_output_path(
            input_path,
            "clean",
            &ext,
            custom_output_dir,
        ),
        policy,
    )?;
    crate::converter::ensure_parent_dir(&output_path)?;
    let pending = crate::converter::PendingOutput::new(&output_path);

    let mut cmd = build_strip_metadata_command(input_path, pending.path(), &ext);
    let output = crate::process::run_tracked_output(&mut cmd)
        .with_context(|| crate::i18n::t("err_ffmpeg_strip_meta_spawn"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr.trim();
        if detail.is_empty() {
            bail!("{}", crate::i18n::t("err_video_strip_metadata"));
        }
        bail!("{}: {}", crate::i18n::t("err_video_strip_metadata"), detail);
    }

    pending.commit_with_policy(policy)
}

fn build_web_optimize_command(
    input_path: &Path,
    output_path: &Path,
    strip_metadata: bool,
) -> Command {
    let mut cmd = crate::converter::ffmpeg_cmd(input_path);
    cmd.arg("-threads")
        .arg(crate::converter::ffmpeg_threads().to_string())
        .arg("-vf")
        .arg(EVEN_DIMENSIONS_VF)
        .arg("-c:v")
        .arg("libx264")
        .arg("-crf")
        .arg("23")
        .arg("-preset")
        .arg("medium")
        .arg("-pix_fmt")
        .arg("yuv420p")
        .arg("-c:a")
        .arg("aac")
        .arg("-b:a")
        .arg("128k")
        .arg("-movflags")
        .arg("+faststart");
    if strip_metadata {
        apply_strip_metadata_args(&mut cmd);
    }
    cmd.arg(output_path);
    cmd
}

pub fn web_optimize_video(input_path: &Path, custom_output_dir: Option<&Path>) -> Result<PathBuf> {
    web_optimize_video_with_policy(input_path, custom_output_dir, OutputPolicy::default())
}

pub fn web_optimize_video_with_policy(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    web_optimize_video_with_policy_and_strip(input_path, custom_output_dir, policy, false)
}

pub fn web_optimize_video_with_policy_and_strip(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
    strip_metadata: bool,
) -> Result<PathBuf> {
    let output_path = crate::converter::claim_output_path_with_policy(
        crate::converter::determine_suffixed_output_path(
            input_path,
            "web",
            "mp4",
            custom_output_dir,
        ),
        policy,
    )?;
    crate::converter::ensure_parent_dir(&output_path)?;
    let pending = crate::converter::PendingOutput::new(&output_path);

    let cmd = build_web_optimize_command(input_path, pending.path(), strip_metadata);

    run_ffmpeg_command::<fn(i32, &str)>(cmd, None, None)
        .with_context(|| crate::i18n::t("err_web_video_opt"))?;

    pending.commit_with_policy(policy)
}

fn build_remove_audio_command(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_calculate_video_bitrates_8mb() {
        let (video_k, audio_k, suffix) = calculate_video_bitrates(8 * 1024 * 1024, 60.0).unwrap();
        assert_eq!(suffix, "discord_8mb");
        assert!(video_k > 0);
        assert!(audio_k >= 64);
    }

    #[test]
    fn test_calculate_video_bitrates_25mb() {
        let (video_k, audio_k, suffix) = calculate_video_bitrates(25 * 1024 * 1024, 120.0).unwrap();
        assert_eq!(suffix, "email_25mb");
        assert!(video_k > 0);
        assert!(audio_k >= 96);
    }

    #[test]
    fn test_calculate_video_bitrates_invalid() {
        assert!(calculate_video_bitrates(0, 60.0).is_err());
        assert!(calculate_video_bitrates(8 * 1024 * 1024, 0.0).is_err());
        assert!(calculate_video_bitrates(8 * 1024 * 1024, -10.0).is_err());
        assert!(calculate_video_bitrates(8 * 1024 * 1024, f64::NAN).is_err());
        assert!(calculate_video_bitrates(8 * 1024 * 1024, f64::INFINITY).is_err());
        // Very long video, tiny target -> impossible bitrate error
        assert!(calculate_video_bitrates(1024 * 1024, 3600.0).is_err());
    }

    #[test]
    fn test_is_supported_video_target() {
        assert!(is_supported_video_target("mp4"));
        assert!(is_supported_video_target("mkv"));
        assert!(is_supported_video_target("webm"));
        assert!(is_supported_video_target("av1"));
        assert!(!is_supported_video_target("compress"));
        assert!(!is_supported_video_target("discord_8mb"));
    }

    #[test]
    fn test_hwaccel_resolve() {
        assert_eq!(resolve_hwaccel(Some("none")), HwAccel::None);
        assert_eq!(resolve_hwaccel(Some("cpu")), HwAccel::None);
    }

    #[test]
    fn test_compress_video_to_size_size_guards() {
        let temp_dir = std::env::temp_dir().join(format!(
            "konvert_vid_size_test_{}_{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let test_file = temp_dir.join("small.mp4");
        std::fs::write(&test_file, b"fake video bytes").unwrap();

        // 8MB target size, file too small -> should return an error
        let res = compress_video_to_size(&test_file, 8 * 1024 * 1024, None);
        assert!(res.is_err());
        let err_msg = res.unwrap_err().to_string();
        assert!(
            err_msg.contains(crate::i18n::t("err_file_already_smaller"))
                || err_msg.contains("already smaller")
        );

        // 0 target size -> should return an error
        assert!(compress_video_to_size(&test_file, 0, None).is_err());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_crf_and_svtav1_preset_mappers() {
        assert_eq!(map_crf_to_63(23), 28);
        assert_eq!(map_crf_to_63(51), 63);
        assert_eq!(map_crf_to_63(0), 0);

        assert_eq!(map_crf_to_vaapi_255(0), 1);
        assert_eq!(map_crf_to_vaapi_255(23), 115);
        assert_eq!(map_crf_to_vaapi_255(51), 255);

        assert_eq!(map_svtav1_preset(Some("medium")), "6");
        assert_eq!(map_svtav1_preset(Some("slow")), "4");
        assert_eq!(map_svtav1_preset(Some("ultrafast")), "12");
        assert_eq!(map_svtav1_preset(Some("9")), "9");
        assert_eq!(map_svtav1_preset(None), "6");
    }

    #[test]
    fn test_build_convert_command_webm_av1_mp4_args() {
        let webm_cmd = build_convert_command(
            Path::new("in.mp4"),
            Path::new("out.webm"),
            "webm",
            Some(23),
            Some("medium"),
            false,
            HwAccel::None,
        );
        let webm_args: Vec<String> = webm_cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(webm_args.windows(2).any(|w| w == ["-b:v", "0"]));
        assert!(webm_args.windows(2).any(|w| w == ["-crf", "28"]));
        assert!(webm_args.windows(2).any(|w| w == ["-row-mt", "1"]));
        assert!(webm_args.windows(2).any(|w| w == ["-cpu-used", "2"]));
        assert!(webm_args.windows(2).any(|w| w == ["-deadline", "good"]));
        assert!(webm_args.windows(2).any(|w| w == ["-pix_fmt", "yuv420p"]));

        let av1_cmd = build_convert_command(
            Path::new("in.mp4"),
            Path::new("out.mp4"),
            "av1",
            Some(28),
            Some("medium"),
            false,
            HwAccel::None,
        );
        let av1_args: Vec<String> = av1_cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(av1_args.windows(2).any(|w| w == ["-c:v", "libsvtav1"]));
        assert!(av1_args.windows(2).any(|w| w == ["-preset", "6"]));
        assert!(
            av1_args
                .windows(2)
                .any(|w| w == ["-movflags", "+faststart"])
        );

        let mp4_cmd = build_convert_command(
            Path::new("in.mkv"),
            Path::new("out.mp4"),
            "mp4",
            Some(23),
            Some("medium"),
            false,
            HwAccel::None,
        );
        let mp4_args: Vec<String> = mp4_cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(
            mp4_args
                .windows(2)
                .any(|w| w == ["-movflags", "+faststart"])
        );
    }

    #[test]
    fn test_build_strip_metadata_command_preserves_streams_and_faststart() {
        let cmd = build_strip_metadata_command(Path::new("in.mp4"), Path::new("out.mp4"), "mp4");
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.windows(2).any(|w| w == ["-map", "0"]));
        assert!(args.windows(2).any(|w| w == ["-map", "-0:d"]));
        assert!(args.windows(2).any(|w| w == ["-map_metadata", "-1"]));
        assert!(args.windows(2).any(|w| w == ["-map_metadata:s", "-1"]));
        assert!(args.windows(2).any(|w| w == ["-map_chapters", "-1"]));
        assert!(args.windows(2).any(|w| w == ["-fflags", "+bitexact"]));
        assert!(args.windows(2).any(|w| w == ["-c", "copy"]));
        assert!(args.windows(2).any(|w| w == ["-movflags", "+faststart"]));
    }

    #[test]
    fn test_build_target_size_commands_aspect_ratio_faststart_and_2pass() {
        let low_cpu = build_target_size_command(
            Path::new("portrait.mp4"),
            Path::new("out.mp4"),
            300,
            64,
            HwAccel::None,
        );
        let low_cpu_args: Vec<String> = low_cpu
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(
            low_cpu_args
                .windows(2)
                .any(|w| w == ["-pix_fmt", "yuv420p"])
        );
        assert!(
            low_cpu_args
                .windows(2)
                .any(|w| w == ["-movflags", "+faststart"])
        );
        assert!(low_cpu_args.iter().any(|a| {
            a.contains("min(iw,854)")
                && a.contains("force_original_aspect_ratio=decrease:force_divisible_by=2")
        }));

        let mid_vaapi = build_target_size_command(
            Path::new("portrait.mp4"),
            Path::new("out.mp4"),
            700,
            96,
            HwAccel::Vaapi,
        );
        let mid_vaapi_args: Vec<String> = mid_vaapi
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(mid_vaapi_args.iter().any(|a| {
            a.contains("min(iw,1280)")
                && a.contains("force_original_aspect_ratio=decrease:force_divisible_by=2,format=nv12,hwupload")
        }));
        assert!(
            mid_vaapi_args
                .windows(2)
                .any(|w| w == ["-movflags", "+faststart"])
        );

        let mid_nvenc = build_target_size_command(
            Path::new("portrait.mp4"),
            Path::new("out.mp4"),
            700,
            96,
            HwAccel::Nvenc,
        );
        let mid_nvenc_args: Vec<String> = mid_nvenc
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(mid_nvenc_args.iter().any(|a| {
            a.contains("min(iw,1280)")
                && a.contains("force_original_aspect_ratio=decrease:force_divisible_by=2")
        }));
        assert!(
            mid_nvenc_args
                .windows(2)
                .any(|w| w == ["-pix_fmt", "yuv420p"])
        );

        let p1 = build_target_size_pass1_command(
            Path::new("in.mp4"),
            Path::new("/tmp/test_passlog"),
            650,
        );
        let p1_args: Vec<String> = p1
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(p1_args.windows(2).any(|w| w == ["-pass", "1"]));
        assert!(
            p1_args
                .windows(2)
                .any(|w| w == ["-passlogfile", "/tmp/test_passlog"])
        );
        assert!(p1_args.windows(2).any(|w| w == ["-pix_fmt", "yuv420p"]));

        let p2 = build_target_size_pass2_command(
            Path::new("in.mp4"),
            Path::new("out.mp4"),
            Path::new("/tmp/test_passlog"),
            650,
            96,
        );
        let p2_args: Vec<String> = p2
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(p2_args.windows(2).any(|w| w == ["-pass", "2"]));
        assert!(p2_args.windows(2).any(|w| w == ["-movflags", "+faststart"]));

        let nv_mp4 = build_convert_command(
            Path::new("in.mkv"),
            Path::new("out.mp4"),
            "mp4",
            Some(23),
            Some("p4"),
            false,
            HwAccel::Nvenc,
        );
        let nv_args: Vec<String> = nv_mp4
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(nv_args.windows(2).any(|w| w == ["-rc", "vbr"]));
        assert!(nv_args.windows(2).any(|w| w == ["-b:v", "0"]));
        assert!(nv_args.windows(2).any(|w| w == ["-cq:v", "23"]));
    }

    #[test]
    fn test_video_real_e2e_transcode_gif_extract_audio_and_strip() {
        if !crate::deps::command_exists("ffmpeg") || !crate::deps::command_exists("ffprobe") {
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "konvert_video_e2e_{}_{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let src_mp4 = dir.join("clip.mp4");

        let synth = Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=duration=1:size=64x64:rate=10",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&src_mp4)
            .output()
            .unwrap();
        if !synth.status.success() {
            let _ = fs::remove_dir_all(&dir);
            return;
        }

        let dur = get_video_duration(&src_mp4).unwrap();
        assert!((0.5..=2.0).contains(&dur), "unexpected duration: {}", dur);

        let mkv = convert_video_with_progress(
            &src_mp4,
            "mkv",
            Some(28),
            Some("ultrafast"),
            false,
            Some("cpu"),
            Some(&dir),
            None,
        )
        .unwrap();
        assert!(mkv.exists() && fs::metadata(&mkv).unwrap().len() > 0);

        let gif = convert_to_gif(&src_mp4, Some(&dir), 1.0, 8).unwrap();
        assert!(gif.exists() && fs::metadata(&gif).unwrap().len() > 0);

        let mp3 = extract_audio(&src_mp4, Some(&dir)).unwrap();
        assert!(mp3.exists() && fs::metadata(&mp3).unwrap().len() > 0);

        let clean = strip_video_metadata(&src_mp4, Some(&dir)).unwrap();
        assert!(clean.exists() && fs::metadata(&clean).unwrap().len() > 0);

        let gp3 = convert_video_with_progress(
            &src_mp4,
            "3gp",
            Some(28),
            Some("ultrafast"),
            false,
            Some("cpu"),
            Some(&dir),
            None,
        )
        .unwrap();
        assert_eq!(gp3.extension().and_then(|e| e.to_str()), Some("3gp"));
        assert!(gp3.exists() && fs::metadata(&gp3).unwrap().len() > 0);

        let muted = remove_audio(&src_mp4, Some(&dir)).unwrap();
        assert_eq!(
            muted.file_name().and_then(|n| n.to_str()),
            Some("clip_muted.mp4")
        );
        assert!(muted.exists() && fs::metadata(&muted).unwrap().len() > 0);
        let probe = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "a",
                "-show_entries",
                "stream=index",
                "-of",
                "csv=p=0",
            ])
            .arg(&muted)
            .output()
            .unwrap();
        assert!(
            String::from_utf8_lossy(&probe.stdout).trim().is_empty(),
            "muted video must have 0 audio streams"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_is_supported_video_target_includes_3gp_and_command_flags() {
        assert!(is_supported_video_target("3gp"));
        let cmd = build_convert_command(
            Path::new("in.mp4"),
            Path::new("out.3gp"),
            "3gp",
            Some(26),
            None,
            false,
            HwAccel::Vaapi,
        );
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(!args.contains(&"-vaapi_device".to_string()));
        assert!(args.windows(2).any(|w| w == ["-c:v", "libx264"]));
        assert!(args.windows(2).any(|w| w == ["-profile:v", "baseline"]));
        assert!(args.windows(2).any(|w| w == ["-level", "3.0"]));
        assert!(args.windows(2).any(|w| w == ["-ar", "44100"]));
        assert!(args.windows(2).any(|w| w == ["-movflags", "+faststart"]));
    }

    #[test]
    fn test_video_and_ffprobe_command_builders_sanitize_and_whitelist() {
        for raw in [
            "-dosya.mp4",
            "out:2026.mp4",
            "file:evil.mp4",
            "http://evil.mp4",
        ] {
            let expected = format!("./{}", raw);
            let cmds = [
                build_convert_command(
                    Path::new(raw),
                    Path::new("out.mp4"),
                    "mp4",
                    Some(23),
                    None,
                    false,
                    HwAccel::None,
                ),
                build_gif_command(Path::new(raw), Path::new("out.gif"), 2.0, 10, false),
                build_extract_frames_command(Path::new(raw), Path::new("out/frame_%04d.png")),
                build_compress_command(Path::new(raw), Path::new("out.mp4"), HwAccel::None, false),
                build_strip_metadata_command(Path::new(raw), Path::new("out.mp4"), "mp4"),
                build_web_optimize_command(Path::new(raw), Path::new("out.mp4"), false),
                build_remove_audio_command(Path::new(raw), Path::new("out.mp4"), "mp4", false),
                build_target_size_command(
                    Path::new(raw),
                    Path::new("out.mp4"),
                    500,
                    96,
                    HwAccel::None,
                ),
                build_target_size_command(
                    Path::new(raw),
                    Path::new("out.mp4"),
                    500,
                    96,
                    HwAccel::Nvenc,
                ),
                build_target_size_command(
                    Path::new(raw),
                    Path::new("out.mp4"),
                    500,
                    96,
                    HwAccel::Vaapi,
                ),
                build_target_size_pass1_command(Path::new(raw), Path::new("/tmp/p"), 500),
                build_target_size_pass2_command(
                    Path::new(raw),
                    Path::new("out.mp4"),
                    Path::new("/tmp/p"),
                    500,
                    96,
                ),
            ];
            for cmd in cmds {
                let args: Vec<String> = cmd
                    .get_args()
                    .map(|a| a.to_string_lossy().into_owned())
                    .collect();
                assert!(
                    args.windows(4).any(|w| {
                        w[0] == "-protocol_whitelist"
                            && w[1] == "file,pipe"
                            && w[2] == "-i"
                            && w[3] == expected
                    }),
                    "missing sanitized whitelist+input for {} in {:?}",
                    raw,
                    args
                );
            }

            let probe_cmd = build_ffprobe_duration_command(Path::new(raw));
            let probe_args: Vec<String> = probe_cmd
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let wl_pos = probe_args
                .windows(2)
                .position(|w| w == ["-protocol_whitelist", "file,pipe"])
                .expect("ffprobe must include -protocol_whitelist file,pipe");
            let i_pos = probe_args
                .windows(2)
                .position(|w| w == ["-i", &expected])
                .expect("ffprobe must sanitize input after -i");
            assert!(
                wl_pos < i_pos,
                "ffprobe -protocol_whitelist must appear before -i: {:?}",
                probe_args
            );
        }
    }

    #[test]
    fn test_video_and_ffprobe_reject_fake_extm3u_ssrf_and_handle_special_filenames() {
        if !crate::deps::command_exists("ffmpeg") || !crate::deps::command_exists("ffprobe") {
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "konvert_video_ssrf_{}_{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let fake_http = dir.join("ssrf_http.mp4");
        std::fs::write(
            &fake_http,
            "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\nhttp://127.0.0.1:9/evil.ts\n#EXT-X-ENDLIST\n",
        )
        .unwrap();
        let fake_file = dir.join("ssrf_file.mp4");
        std::fs::write(
            &fake_file,
            "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\nfile:///etc/passwd\n#EXT-X-ENDLIST\n",
        )
        .unwrap();

        for bad in [&fake_http, &fake_file] {
            assert!(get_video_duration(bad).is_err());
            assert!(
                convert_video_with_progress(
                    bad,
                    "mkv",
                    Some(28),
                    Some("ultrafast"),
                    false,
                    Some("cpu"),
                    Some(&dir),
                    None
                )
                .is_err()
            );
            assert!(extract_frames(bad, Some(&dir)).is_err());
            assert!(strip_video_metadata(bad, Some(&dir)).is_err());
        }
        assert!(!dir.join("ssrf_http.mkv").exists());
        assert!(!dir.join("ssrf_file.mkv").exists());

        // Real clip with -dosya.mp4 and out:2026.mp4 filenames
        let src = dir.join("base.mp4");
        let synth = Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=duration=0.4:size=64x64:rate=10",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&src)
            .output()
            .unwrap();
        if synth.status.success() {
            for special in ["-dosya.mp4", "out:2026.mp4"] {
                let p = dir.join(special);
                fs::copy(&src, &p).unwrap();

                let mut probe = build_ffprobe_duration_command(Path::new(special));
                probe.current_dir(&dir);
                let probe_out = probe.output().unwrap();
                assert!(
                    probe_out.status.success(),
                    "ffprobe failed on {}: {}",
                    special,
                    String::from_utf8_lossy(&probe_out.stderr)
                );

                let out_name = format!("converted_{}.mkv", special.replace(':', "_"));
                let mut conv = build_convert_command(
                    Path::new(special),
                    Path::new(&out_name),
                    "mkv",
                    Some(28),
                    Some("ultrafast"),
                    false,
                    HwAccel::None,
                );
                conv.current_dir(&dir);
                let conv_out = conv.output().unwrap();
                assert!(
                    conv_out.status.success(),
                    "ffmpeg failed on {}: {}",
                    special,
                    String::from_utf8_lossy(&conv_out.stderr)
                );
                assert!(dir.join(&out_name).exists());
            }
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_lossless_3gp_avi_flv_vaapi_faststart_and_even_dimensions() {
        // 3gp --lossless must not emit baseline/level 3.0 with -crf 0
        let gp3_lossless = build_convert_command(
            Path::new("in.mp4"),
            Path::new("out.3gp"),
            "3gp",
            None,
            None,
            true,
            HwAccel::Vaapi,
        );
        let gp3_args: Vec<String> = gp3_lossless
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(!gp3_args.contains(&"-vaapi_device".to_string()));
        assert!(!gp3_args.windows(2).any(|w| w == ["-profile:v", "baseline"]));
        assert!(gp3_args.windows(2).any(|w| w == ["-crf", "0"]));
        assert!(
            gp3_args
                .windows(2)
                .any(|w| w == ["-movflags", "+faststart"])
        );
        assert!(gp3_args.iter().any(|a| a.contains("force_divisible_by=2")));

        // lossless must NEVER set -vaapi_device even on mp4/mkv/webm/av1
        for (t, out) in [
            ("mp4", "out.mp4"),
            ("mov", "out.mov"),
            ("mkv", "out.mkv"),
            ("webm", "out.webm"),
            ("av1", "out.mp4"),
        ] {
            let cmd = build_convert_command(
                Path::new("in.mp4"),
                Path::new(out),
                t,
                None,
                None,
                true,
                HwAccel::Vaapi,
            );
            let args: Vec<String> = cmd
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            assert!(
                !args.contains(&"-vaapi_device".to_string()),
                "lossless {} must not pass -vaapi_device: {:?}",
                t,
                args
            );
            let has_faststart = args.windows(2).any(|w| w == ["-movflags", "+faststart"]);
            if matches!(t, "mp4" | "mov" | "av1") {
                assert!(has_faststart, "lossless {} should set faststart", t);
            } else {
                assert!(!has_faststart, "lossless {} must not set faststart", t);
            }
        }

        // avi/flv lossless even under Nvenc
        let avi_cmd = build_convert_command(
            Path::new("in.mp4"),
            Path::new("out.avi"),
            "avi",
            None,
            None,
            true,
            HwAccel::Nvenc,
        );
        let avi_args: Vec<String> = avi_cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(avi_args.windows(2).any(|w| w == ["-c:v", "ffv1"]));
        assert!(avi_args.windows(2).any(|w| w == ["-c:a", "pcm_s16le"]));
        assert!(
            !avi_args
                .windows(2)
                .any(|w| w == ["-movflags", "+faststart"])
        );

        let flv_cmd = build_convert_command(
            Path::new("in.mp4"),
            Path::new("out.flv"),
            "flv",
            None,
            None,
            true,
            HwAccel::Nvenc,
        );
        let flv_args: Vec<String> = flv_cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(flv_args.windows(2).any(|w| w == ["-c:v", "libx264"]));
        assert!(flv_args.windows(2).any(|w| w == ["-crf", "0"]));
        assert!(flv_args.windows(2).any(|w| w == ["-c:a", "aac"]));
        assert!(
            !flv_args
                .windows(2)
                .any(|w| w == ["-movflags", "+faststart"])
        );

        // force_divisible_by=2 in lossy convert, compress, and web_optimize
        let lossy_mp4 = build_convert_command(
            Path::new("in.mp4"),
            Path::new("out.mp4"),
            "mp4",
            Some(23),
            None,
            false,
            HwAccel::None,
        );
        let lossy_args: Vec<String> = lossy_mp4
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(
            lossy_args
                .iter()
                .any(|a| a.contains("force_divisible_by=2"))
        );

        let comp_args: Vec<String> = build_compress_command(
            Path::new("in.mp4"),
            Path::new("out.mp4"),
            HwAccel::None,
            false,
        )
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
        assert!(comp_args.iter().any(|a| a.contains("force_divisible_by=2")));

        let web_args: Vec<String> =
            build_web_optimize_command(Path::new("in.mp4"), Path::new("out.mp4"), false)
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
        assert!(web_args.iter().any(|a| a.contains("force_divisible_by=2")));

        // Real E2E for 3gp/avi/flv lossless + odd dimensions (65x65)
        if !crate::deps::command_exists("ffmpeg") {
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "konvert_lossless_odd_{}_{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        let src_odd = dir.join("odd.mkv");
        let synth = Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=duration=0.4:size=65x65:rate=10",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.4",
                "-c:v",
                "libx264rgb",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&src_odd)
            .output()
            .unwrap();
        if synth.status.success() {
            for target in ["3gp", "avi", "flv"] {
                let out = convert_video_with_progress(
                    &src_odd,
                    target,
                    None,
                    None,
                    true,
                    Some("cpu"),
                    Some(&dir),
                    None,
                )
                .unwrap();
                assert!(
                    out.exists() && fs::metadata(&out).unwrap().len() > 0,
                    "lossless {} failed",
                    target
                );
            }
            let comp =
                compress_video_with_progress(&src_odd, Some(&dir), Some("cpu"), None).unwrap();
            assert!(comp.exists() && fs::metadata(&comp).unwrap().len() > 0);
            let web = web_optimize_video(&src_odd, Some(&dir)).unwrap();
            assert!(web.exists() && fs::metadata(&web).unwrap().len() > 0);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_extract_frames_percent_dir_and_atomic_backup_swap() {
        if !crate::deps::command_exists("ffmpeg") {
            return;
        }
        let root = std::env::temp_dir().join(format!(
            "konvert_frames_test_{}_{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let pct_dir = root.join("50% off %04d");
        fs::create_dir_all(&pct_dir).unwrap();
        let src = root.join("clip.mp4");
        let synth = Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=duration=1.2:size=64x64:rate=5",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&src)
            .output()
            .unwrap();
        if !synth.status.success() {
            let _ = fs::remove_dir_all(&root);
            return;
        }

        // 1. Extract into a directory containing '%'
        let frames_dir = extract_frames(&src, Some(&pct_dir)).unwrap();
        assert_eq!(frames_dir, pct_dir.join("clip_frames"));
        assert!(frames_dir.join("frame_0001.png").exists());

        // 2. Existing frames_dir must NOT be destroyed if extraction fails (--force)
        let sentinel = frames_dir.join("keep_me.txt");
        fs::write(&sentinel, b"important").unwrap();
        let bad_video = root.join("corrupt.mp4");
        fs::write(&bad_video, b"not a real video").unwrap();
        // Copy corrupt.mp4 as clip.mp4 in a sub-dir to collide with existing clip_frames under --force
        let collide_dir = root.join("collide");
        fs::create_dir_all(&collide_dir).unwrap();
        let existing_frames = collide_dir.join("clip_frames");
        fs::create_dir_all(&existing_frames).unwrap();
        fs::write(existing_frames.join("keep_me.txt"), b"important").unwrap();
        {
            let policy = crate::converter::OutputPolicy {
                force: true,
                backup: false,
                ..Default::default()
            };
            assert!(extract_frames_with_policy(&bad_video, Some(&collide_dir), policy).is_err());
            let bad_frames = collide_dir.join("corrupt_frames");
            assert!(!bad_frames.exists());
            // Also collide with exact stem `clip`
            let bad_clip = collide_dir.join("clip.mp4");
            fs::write(&bad_clip, b"not a real video").unwrap();
            assert!(extract_frames_with_policy(&bad_clip, Some(&collide_dir), policy).is_err());
            assert_eq!(
                fs::read(existing_frames.join("keep_me.txt")).unwrap(),
                b"important"
            );
        }

        // 3. --force + --backup swaps atomically and creates <frames_dir>.bak
        let backup_root = root.join("backup_swap");
        fs::create_dir_all(&backup_root).unwrap();
        let backup_target = backup_root.join("clip_frames");
        fs::create_dir_all(&backup_target).unwrap();
        fs::write(backup_target.join("keep_me.txt"), b"important").unwrap();
        {
            let policy = crate::converter::OutputPolicy {
                force: true,
                backup: true,
                ..Default::default()
            };
            let updated = extract_frames_with_policy(&src, Some(&backup_root), policy).unwrap();
            assert_eq!(updated, backup_target);
            assert!(updated.join("frame_0001.png").exists());
            assert!(!updated.join("keep_me.txt").exists());
            let bak = PathBuf::from(format!("{}.bak", backup_target.to_string_lossy()));
            assert_eq!(fs::read(bak.join("keep_me.txt")).unwrap(), b"important");
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_target_size_u64_bufsize_vaapi_rc_mode_and_proportional_backoff() {
        let huge_kbps = (u32::MAX / 2) + 100;
        let cpu_cmd = build_target_size_command(
            Path::new("in.mp4"),
            Path::new("out.mp4"),
            huge_kbps,
            128,
            HwAccel::None,
        );
        let cpu_args: Vec<String> = cpu_cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let expected_buf = format!("{}k", u64::from(huge_kbps) * 2);
        assert!(
            cpu_args
                .windows(2)
                .any(|w| w == ["-bufsize", expected_buf.as_str()])
        );

        let vaapi_cmd = build_target_size_command(
            Path::new("in.mp4"),
            Path::new("out.mp4"),
            1200,
            128,
            HwAccel::Vaapi,
        );
        let vaapi_args: Vec<String> = vaapi_cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(vaapi_args.windows(2).any(|w| w == ["-rc_mode", "VBR"]));
        assert!(vaapi_args.windows(2).any(|w| w == ["-bufsize", "2400k"]));
        assert!(
            vaapi_args
                .iter()
                .any(|a| a.contains("force_divisible_by=2,format=nv12,hwupload"))
        );

        // Proportional backoff checks
        // 2x oversize: 1000 kbps video + 128 kbps audio -> drops well below 800 kbps
        let dropped = next_backoff_video_kbps(1000, 128, Some(20_000_000), 10_000_000).unwrap();
        assert!(
            (350..500).contains(&dropped),
            "expected proportional drop around ~408, got {}",
            dropped
        );
        // Slight oversize: still steps down strictly below current
        let slight = next_backoff_video_kbps(1000, 128, Some(10_200_000), 10_000_000).unwrap();
        assert!((800..1000).contains(&slight), "got {}", slight);
        // Missing/0-byte previous attempt falls back to 0.8x
        assert_eq!(
            next_backoff_video_kbps(1000, 128, None, 10_000_000),
            Some(800)
        );
        // Below minimum floor returns None
        assert_eq!(
            next_backoff_video_kbps(60, 64, Some(20_000_000), 10_000_000),
            None
        );
    }

    #[test]
    fn test_discord_margin_is_not_double_applied_in_target_size() {
        let raw_10mib = 10 * 1024 * 1024;
        let safe_10mb = crate::converter::apply_discord_headroom(raw_10mib);
        assert_eq!(safe_10mb, 9_961_472);

        // Generic target_size applies 0.95 internally on raw_10mib
        let (v_generic, a_generic, suffix_generic) =
            calculate_video_bitrates_with_options(raw_10mib, 60.0, false, None).unwrap();
        assert_eq!(suffix_generic, "target_size");

        // Discord target already has 0.95 applied via apply_discord_headroom, so margin_already_applied=true
        // produces the exact same bitrate without double-applying 0.95!
        let (v_discord, a_discord, suffix_discord) =
            calculate_video_bitrates_with_options(safe_10mb, 60.0, true, Some("discord")).unwrap();
        assert_eq!(suffix_discord, "discord");
        assert_eq!(a_discord, a_generic);
        assert!((v_discord as i32 - v_generic as i32).abs() <= 1);
    }

    #[test]
    fn test_auto_strip_metadata_adds_map_metadata_minus_one_and_strips_real_streams() {
        let cmd = build_convert_command_with_strip(
            Path::new("in.mp4"),
            Path::new("out.mp4"),
            "mp4",
            Some(23),
            None,
            false,
            HwAccel::None,
            true,
        );
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.windows(2).any(|w| w == ["-map_metadata", "-1"]));
        assert!(args.windows(2).any(|w| w == ["-map_metadata:s", "-1"]));
        assert!(args.windows(2).any(|w| w == ["-map_chapters", "-1"]));

        if !crate::deps::command_exists("ffmpeg") || !crate::deps::command_exists("ffprobe") {
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "konvert_vid_auto_strip_{}_{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("tagged.mkv");
        let synth = Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=duration=0.4:size=64x64:rate=10",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.4",
                "-metadata",
                "title=SecretVideoTitle",
                "-metadata",
                "artist=SecretAuthor",
            ])
            .arg(&src)
            .output()
            .unwrap();
        if synth.status.success() {
            let out = convert_video_with_progress_policy_and_strip(
                &src,
                "mp4",
                Some(28),
                Some("ultrafast"),
                false,
                Some("none"),
                Some(&dir),
                OutputPolicy::default(),
                true,
                None,
            )
            .unwrap();
            let probe = crate::converter::ffprobe_cmd(&out)
                .args(["-show_entries", "format_tags", "-of", "json"])
                .output()
                .unwrap();
            let probe_out = String::from_utf8_lossy(&probe.stdout);
            assert!(!probe_out.contains("SecretVideoTitle"));
            assert!(!probe_out.contains("SecretAuthor"));
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
