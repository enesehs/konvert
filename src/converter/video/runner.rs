use anyhow::{Context, Result, bail};
use std::io::{BufRead, Read};
use std::process::{ChildStderr, Command, Stdio};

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
pub(super) const VAAPI_EVEN_DIMENSIONS_VF: &str =
    "scale=iw:ih:force_original_aspect_ratio=decrease:force_divisible_by=2,format=nv12,hwupload";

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
