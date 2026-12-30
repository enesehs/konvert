use anyhow::{Context, Result, bail};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::hwaccel::{
    HwAccel, active_vaapi_device_path, map_crf_to_63, map_crf_to_vaapi_255, map_svtav1_preset,
    probe_av1_nvenc, probe_av1_vaapi, probe_av1_vaapi_device, probe_vaapi_device, probe_vp9_vaapi,
    probe_vp9_vaapi_device, resolve_hwaccel,
};
use super::runner::{
    EVEN_DIMENSIONS_VF, VAAPI_EVEN_DIMENSIONS_VF, VideoProgressFn, apply_strip_metadata_args,
    run_ffmpeg_command,
};
use super::target_size::get_video_duration;
use crate::converter::OutputPolicy;

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn build_convert_command(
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
pub(super) fn build_convert_command_with_strip(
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

pub fn compress_video(input_path: &Path, custom_output_dir: Option<&Path>) -> Result<PathBuf> {
    compress_video_with_progress(input_path, custom_output_dir, None, None)
}

pub(super) fn build_compress_command(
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

pub(super) fn build_strip_metadata_command(
    input_path: &Path,
    output_path: &Path,
    ext: &str,
) -> Command {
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

pub(super) fn build_web_optimize_command(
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
