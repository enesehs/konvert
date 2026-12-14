use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::converter::OutputPolicy;

pub fn is_supported_audio_target(target: &str) -> bool {
    matches!(
        target.to_lowercase().as_str(),
        "mp3" | "wav" | "flac" | "ogg" | "opus" | "m4a" | "aac"
    )
}

fn apply_strip_audio_metadata_args(cmd: &mut Command) {
    cmd.args([
        "-map_metadata",
        "-1",
        "-map_metadata:s",
        "-1",
        "-fflags",
        "+bitexact",
    ]);
}

fn build_audio_to_video_command(
    input_path: &Path,
    output_path: &Path,
    strip_metadata: bool,
) -> Command {
    let mut cmd = crate::converter::ffmpeg_cmd(input_path);
    cmd.arg("-threads")
        .arg(crate::converter::ffmpeg_threads().to_string())
        .arg("-filter_complex")
        .arg("[0:a]showwaves=s=1280x720:mode=line:colors=0x3daee9[v]")
        .arg("-map")
        .arg("[v]")
        .arg("-map")
        .arg("0:a")
        .arg("-c:v")
        .arg("libx264")
        .arg("-pix_fmt")
        .arg("yuv420p")
        .arg("-c:a")
        .arg("aac")
        .arg("-b:a")
        .arg("192k")
        .arg("-movflags")
        .arg("+faststart")
        .arg("-shortest");
    if strip_metadata {
        apply_strip_audio_metadata_args(&mut cmd);
    }
    cmd.arg(output_path);
    cmd
}

pub fn convert_audio_to_video(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    convert_audio_to_video_with_policy(input_path, custom_output_dir, OutputPolicy::default())
}

pub fn convert_audio_to_video_with_policy(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    convert_audio_to_video_with_policy_and_strip(input_path, custom_output_dir, policy, false)
}

pub fn convert_audio_to_video_with_policy_and_strip(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
    strip_metadata: bool,
) -> Result<PathBuf> {
    let output_path = crate::converter::claim_output_path_with_policy(
        crate::converter::determine_output_path_with_policy(
            input_path,
            "mp4",
            custom_output_dir,
            policy,
        ),
        policy,
    )?;
    crate::converter::ensure_parent_dir(&output_path)?;
    let pending = crate::converter::PendingOutput::new(&output_path);

    let cmd = build_audio_to_video_command(input_path, pending.path(), strip_metadata);

    crate::converter::video::run_ffmpeg_command::<fn(i32, &str)>(cmd, None, None)
        .with_context(|| crate::i18n::t("err_audio_to_video"))?;

    pending.commit_with_policy(policy)
}

fn parse_audio_bitrate_kbps(raw: &str, default_kbps: u32) -> u32 {
    let trimmed = raw.trim().to_ascii_lowercase();
    if let Some(m_str) = trimmed
        .strip_suffix("mbps")
        .or_else(|| trimmed.strip_suffix('m'))
    {
        if let Ok(mbps) = m_str.trim().parse::<f64>()
            && mbps.is_finite()
            && mbps > 0.0
        {
            return (mbps * 1000.0).round() as u32;
        }
        return default_kbps;
    }
    let num_str = trimmed
        .strip_suffix("kbps")
        .or_else(|| trimmed.strip_suffix('k'))
        .unwrap_or(&trimmed)
        .trim();
    match num_str.parse::<u32>() {
        Ok(0) => default_kbps,
        Ok(val) if val >= 8000 => (val / 1000).max(1),
        Ok(val) => val,
        Err(_) => default_kbps,
    }
}

#[cfg(test)]
fn build_convert_audio_command(
    input_path: &Path,
    output_path: &Path,
    target: &str,
    bitrate: Option<&str>,
) -> Command {
    build_convert_audio_command_with_strip(input_path, output_path, target, bitrate, false)
}

fn build_convert_audio_command_with_strip(
    input_path: &Path,
    output_path: &Path,
    target: &str,
    bitrate: Option<&str>,
    strip_metadata: bool,
) -> Command {
    let mut cmd = crate::converter::ffmpeg_cmd(input_path);
    cmd.arg("-threads")
        .arg(crate::converter::ffmpeg_threads().to_string())
        .arg("-vn"); // Gömülü kapak resimlerini yoksay (ses codec hatalarını önler)

    let default_kbps = match target {
        "opus" | "ogg" | "aac" | "m4a" => 160,
        _ => 256,
    };
    let parsed_kbps = bitrate
        .map(|b| parse_audio_bitrate_kbps(b, default_kbps))
        .unwrap_or(default_kbps);

    let clamped_kbps = match target {
        "ogg" => parsed_kbps.clamp(32, 192),
        "opus" => parsed_kbps.clamp(6, 510),
        "mp3" => parsed_kbps.clamp(8, 320),
        "m4a" | "aac" => parsed_kbps.clamp(16, 320),
        _ => parsed_kbps,
    };
    let safe_bitrate = format!("{}k", clamped_kbps);

    match target {
        "mp3" => {
            cmd.args(["-c:a", "libmp3lame", "-b:a", &safe_bitrate]);
        }
        "ogg" => {
            cmd.args(["-c:a", "libvorbis", "-b:a", &safe_bitrate]);
        }
        "opus" => {
            cmd.args(["-c:a", "libopus", "-b:a", &safe_bitrate]);
        }
        "m4a" => {
            cmd.args([
                "-c:a",
                "aac",
                "-b:a",
                &safe_bitrate,
                "-movflags",
                "+faststart",
            ]);
        }
        "aac" => {
            cmd.args(["-c:a", "aac", "-b:a", &safe_bitrate]);
        }
        "flac" => {
            cmd.arg("-c:a")
                .arg("flac")
                .arg("-compression_level")
                .arg("8");
        }
        "wav" => {
            cmd.arg("-c:a").arg("pcm_s16le");
        }
        _ => {}
    }

    if strip_metadata {
        apply_strip_audio_metadata_args(&mut cmd);
    }

    cmd.arg(output_path);
    cmd
}

pub fn convert_audio(
    input_path: &Path,
    target_ext: &str,
    bitrate: Option<&str>,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    convert_audio_with_policy(
        input_path,
        target_ext,
        bitrate,
        custom_output_dir,
        OutputPolicy::default(),
    )
}

pub fn convert_audio_with_policy(
    input_path: &Path,
    target_ext: &str,
    bitrate: Option<&str>,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    convert_audio_with_policy_and_strip(
        input_path,
        target_ext,
        bitrate,
        custom_output_dir,
        policy,
        false,
    )
}

pub fn convert_audio_with_policy_and_strip(
    input_path: &Path,
    target_ext: &str,
    bitrate: Option<&str>,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
    strip_metadata: bool,
) -> Result<PathBuf> {
    let target = target_ext.to_lowercase();
    let output_path = crate::converter::claim_output_path_with_policy(
        crate::converter::determine_output_path_with_policy(
            input_path,
            &target,
            custom_output_dir,
            policy,
        ),
        policy,
    )?;
    crate::converter::ensure_parent_dir(&output_path)?;
    let pending = crate::converter::PendingOutput::new(&output_path);

    let cmd = build_convert_audio_command_with_strip(
        input_path,
        pending.path(),
        &target,
        bitrate,
        strip_metadata,
    );

    crate::converter::video::run_ffmpeg_command::<fn(i32, &str)>(cmd, None, None).with_context(
        || {
            format!(
                "{}: {}",
                crate::i18n::t("err_ffmpeg_failed"),
                output_path.display()
            )
        },
    )?;

    pending.commit_with_policy(policy)
}

fn build_strip_audio_metadata_command(input_path: &Path, output_path: &Path, ext: &str) -> Command {
    let mut cmd = crate::converter::ffmpeg_cmd(input_path);
    cmd.arg("-threads")
        .arg(crate::converter::ffmpeg_threads().to_string())
        .arg("-vn")
        .arg("-map_metadata")
        .arg("-1")
        .arg("-map_metadata:s")
        .arg("-1")
        .arg("-fflags")
        .arg("+bitexact")
        .arg("-c")
        .arg("copy");
    if ext == "m4a" {
        cmd.args(["-movflags", "+faststart"]);
    }
    cmd.arg(output_path);
    cmd
}

pub fn strip_audio_metadata(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    strip_audio_metadata_with_policy(input_path, custom_output_dir, OutputPolicy::default())
}

pub fn strip_audio_metadata_with_policy(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp3")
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

    let cmd = build_strip_audio_metadata_command(input_path, pending.path(), &ext);

    crate::converter::video::run_ffmpeg_command::<fn(i32, &str)>(cmd, None, None)
        .with_context(|| crate::i18n::t("err_audio_strip_metadata"))?;

    pending.commit_with_policy(policy)
}

fn build_normalize_audio_command(
    input_path: &Path,
    output_path: &Path,
    ext: &str,
    strip_metadata: bool,
) -> Command {
    let mut cmd = crate::converter::ffmpeg_cmd(input_path);
    cmd.arg("-threads")
        .arg(crate::converter::ffmpeg_threads().to_string())
        .arg("-vn")
        .arg("-af")
        .arg("loudnorm=I=-16:TP=-1.5:LRA=11");

    match ext {
        "mp3" => {
            cmd.args(["-c:a", "libmp3lame", "-b:a", "256k"]);
        }
        "ogg" => {
            cmd.args(["-c:a", "libvorbis", "-b:a", "192k"]);
        }
        "opus" => {
            cmd.args(["-c:a", "libopus", "-b:a", "160k"]);
        }
        "flac" => {
            cmd.args(["-c:a", "flac", "-compression_level", "8"]);
        }
        "wav" => {
            cmd.args(["-c:a", "pcm_s16le"]);
        }
        "m4a" => {
            cmd.args(["-c:a", "aac", "-b:a", "256k", "-movflags", "+faststart"]);
        }
        "aac" => {
            cmd.args(["-c:a", "aac", "-b:a", "256k"]);
        }
        "aiff" => {
            cmd.args(["-c:a", "pcm_s16be"]);
        }
        "wma" => {
            cmd.args(["-c:a", "wmav2", "-b:a", "192k"]);
        }
        _ => {}
    }

    if strip_metadata {
        apply_strip_audio_metadata_args(&mut cmd);
    }

    cmd.arg(output_path);
    cmd
}

/// Normalizes audio loudness using FFmpeg EBU R128 (`loudnorm=I=-16:TP=-1.5:LRA=11`)
/// into `<stem>_normalized.<ext>`.
pub fn normalize_audio(input_path: &Path, custom_output_dir: Option<&Path>) -> Result<PathBuf> {
    normalize_audio_with_policy(input_path, custom_output_dir, OutputPolicy::default())
}

pub fn normalize_audio_with_policy(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    normalize_audio_with_policy_and_strip(input_path, custom_output_dir, policy, false)
}

pub fn normalize_audio_with_policy_and_strip(
    input_path: &Path,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
    strip_metadata: bool,
) -> Result<PathBuf> {
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp3")
        .to_lowercase();
    let output_path = crate::converter::claim_output_path_with_policy(
        crate::converter::determine_suffixed_output_path(
            input_path,
            "normalized",
            &ext,
            custom_output_dir,
        ),
        policy,
    )?;
    crate::converter::ensure_parent_dir(&output_path)?;
    let pending = crate::converter::PendingOutput::new(&output_path);

    let cmd = build_normalize_audio_command(input_path, pending.path(), &ext, strip_metadata);

    crate::converter::video::run_ffmpeg_command::<fn(i32, &str)>(cmd, None, None).with_context(
        || {
            format!(
                "{}: {}",
                crate::i18n::t("err_ffmpeg_failed"),
                output_path.display()
            )
        },
    )?;

    pending.commit_with_policy(policy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_audio_bitrate_kbps() {
        assert_eq!(parse_audio_bitrate_kbps("192k", 160), 192);
        assert_eq!(parse_audio_bitrate_kbps("320K", 160), 320);
        assert_eq!(parse_audio_bitrate_kbps("128kbps", 160), 128);
        assert_eq!(parse_audio_bitrate_kbps("192000", 160), 192);
        assert_eq!(parse_audio_bitrate_kbps("1m", 160), 1000);
        assert_eq!(parse_audio_bitrate_kbps("invalid", 160), 160);
        assert_eq!(parse_audio_bitrate_kbps("0k", 160), 160);
    }

    #[test]
    fn test_audio_real_e2e_transcode_mp3_opus_flac_and_strip() {
        if !crate::deps::command_exists("ffmpeg") {
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "konvert_audio_e2e_{}_{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let src_wav = dir.join("tone.wav");

        let synth = Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.4",
                "-ar",
                "44100",
                "-ac",
                "1",
            ])
            .arg(&src_wav)
            .output()
            .unwrap();
        assert!(
            synth.status.success(),
            "ffmpeg synthetic WAV generation failed"
        );

        for target in ["mp3", "opus", "flac"] {
            let out = convert_audio(&src_wav, target, Some("128k"), Some(&dir)).unwrap();
            assert!(out.exists(), "output for {} must exist", target);
            assert!(std::fs::metadata(&out).unwrap().len() > 0);
            assert_eq!(out.extension().and_then(|e| e.to_str()), Some(target));
        }

        // Verify NamingMode::Append on audio conversion
        {
            let policy = OutputPolicy {
                naming: crate::converter::NamingMode::Append,
                ..Default::default()
            };
            let appended =
                convert_audio_with_policy(&src_wav, "opus", Some("96k"), Some(&dir), policy)
                    .unwrap();
            assert_eq!(
                appended.file_name().and_then(|n| n.to_str()),
                Some("tone.wav.opus")
            );
            assert!(appended.exists());
        }

        let mp3_file = dir.join("tone.mp3");
        let clean = strip_audio_metadata(&mp3_file, Some(&dir)).unwrap();
        assert!(clean.exists());
        assert!(std::fs::metadata(&clean).unwrap().len() > 0);

        let normalized = normalize_audio(&src_wav, Some(&dir)).unwrap();
        assert_eq!(
            normalized.file_name().and_then(|n| n.to_str()),
            Some("tone_normalized.wav")
        );
        assert!(normalized.exists());
        assert!(std::fs::metadata(&normalized).unwrap().len() > 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_audio_command_builders_sanitize_inputs_and_set_protocol_whitelist() {
        for raw in [
            "-dosya.wav",
            "out:2026.wav",
            "file:evil.wav",
            "http://x.wav",
        ] {
            let expected = format!("./{}", raw);
            let cmds = [
                build_audio_to_video_command(Path::new(raw), Path::new("out.mp4"), false),
                build_convert_audio_command(Path::new(raw), Path::new("out.mp3"), "mp3", None),
                build_strip_audio_metadata_command(Path::new(raw), Path::new("clean.mp3"), "mp3"),
                build_normalize_audio_command(Path::new(raw), Path::new("norm.wav"), "wav", false),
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
                    "expected sanitized whitelist+input for {} in {:?}",
                    raw,
                    args
                );
            }
        }
    }

    #[test]
    fn test_audio_rejects_fake_extm3u_ssrf_payload() {
        if !crate::deps::command_exists("ffmpeg") {
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "konvert_audio_ssrf_{}_{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let fake_http = dir.join("evil_http.mp3");
        std::fs::write(
            &fake_http,
            "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\nhttp://127.0.0.1:9/evil.ts\n#EXT-X-ENDLIST\n",
        )
        .unwrap();
        let fake_file = dir.join("evil_file.mp3");
        std::fs::write(
            &fake_file,
            "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\nfile:///etc/passwd\n#EXT-X-ENDLIST\n",
        )
        .unwrap();

        assert!(convert_audio(&fake_http, "wav", None, Some(&dir)).is_err());
        assert!(convert_audio(&fake_file, "wav", None, Some(&dir)).is_err());
        assert!(!dir.join("evil_http.wav").exists());
        assert!(!dir.join("evil_file.wav").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
