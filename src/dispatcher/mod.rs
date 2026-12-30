mod batch;
mod integrations;
mod management;
mod mixed;
mod single;
mod stdin;

#[cfg(test)]
mod tests;

pub use batch::run_batch_conversion;
pub use integrations::handle_desktop_integrations;
pub use management::{format_profiles_listing, try_handle_management_commands};
pub use mixed::{MixedTargets, run_mixed_or_filtered_conversion};
pub use single::{run_dry_run, run_merge_pdf, run_single_conversion};
pub use stdin::run_stdin_conversion;

use anyhow::{Result, bail};
use std::path::PathBuf;

use crate::converter;
use crate::history::format_bytes;
use crate::i18n::t;
use crate::notification::{JobProgressUpdate, Notifier};

pub fn calculate_savings_str(orig: u64, out: u64) -> String {
    if orig > out && orig > 0 {
        let saved = orig - out;
        let pct = (saved as f64 / orig as f64) * 100.0;
        format!(
            "{} -> {} (-{:.0}%)",
            format_bytes(orig),
            format_bytes(out),
            pct
        )
    } else if out > orig && orig > 0 {
        let inc = out - orig;
        let pct = (inc as f64 / orig as f64) * 100.0;
        format!(
            "{} -> {} (+{:.0}%)",
            format_bytes(orig),
            format_bytes(out),
            pct
        )
    } else {
        format!("{} -> {}", format_bytes(orig), format_bytes(out))
    }
}

pub fn calculate_savings_pct(orig: u64, out: u64) -> f64 {
    if orig == 0 {
        return 0.0;
    }
    ((orig as f64 - out as f64) / orig as f64) * 100.0
}

pub(super) enum WorkerProgressMsg<T> {
    Progress(i32, String),
    Done(Result<T>),
}

/// Waits for a background conversion/merge worker while forwarding genuine progress updates
/// or honest elapsed-time indeterminate ticks (never fabricating fake percentages) and
/// reflecting pause/resume state in desktop notifications.
pub(super) fn wait_for_worker_with_progress<T>(
    rx: &std::sync::mpsc::Receiver<WorkerProgressMsg<T>>,
    notifier: &Notifier,
    progress_handle: &mut Option<crate::notification::ProgressSession>,
    headline: &str,
    source_value: &str,
    target_value: &str,
    batch_progress: Option<(u64, u64)>,
) -> Result<T> {
    let start_time = std::time::Instant::now();
    let mut progress_pct: Option<i32> = None;
    let mut last_detail = "...".to_string();
    let mut last_elapsed_sec: u64 = 0;
    let mut was_paused = false;

    loop {
        match rx.recv_timeout(std::time::Duration::from_millis(250)) {
            Ok(WorkerProgressMsg::Done(res)) => return res,
            Ok(WorkerProgressMsg::Progress(pct, detail_text)) => {
                progress_pct = Some(pct);
                last_detail = detail_text.clone();
                if crate::process::is_job_paused() {
                    continue;
                }
                notifier.update_job(
                    progress_handle,
                    &JobProgressUpdate {
                        headline,
                        source_value,
                        target_value,
                        percent: Some(pct),
                        detail_text: Some(&detail_text),
                        batch_progress,
                    },
                );
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                let is_paused = crate::process::is_job_paused();
                if is_paused {
                    if !was_paused {
                        was_paused = true;
                        let paused_text = format!("{} ({})", last_detail, t("notify_paused"));
                        notifier.update_job(
                            progress_handle,
                            &JobProgressUpdate {
                                headline,
                                source_value,
                                target_value,
                                percent: progress_pct,
                                detail_text: Some(&paused_text),
                                batch_progress,
                            },
                        );
                    }
                    continue;
                }
                if was_paused {
                    was_paused = false;
                    notifier.update_job(
                        progress_handle,
                        &JobProgressUpdate {
                            headline,
                            source_value,
                            target_value,
                            percent: progress_pct,
                            detail_text: Some(&last_detail),
                            batch_progress,
                        },
                    );
                }

                if progress_pct.is_some() {
                    continue;
                }

                let elapsed_secs = start_time
                    .elapsed()
                    .saturating_sub(crate::process::job_paused_duration())
                    .as_secs();
                if elapsed_secs > last_elapsed_sec {
                    last_elapsed_sec = elapsed_secs;
                    let elapsed_text = if elapsed_secs < 60 {
                        format!("{}s", elapsed_secs)
                    } else {
                        format!("{}m {}s", elapsed_secs / 60, elapsed_secs % 60)
                    };
                    last_detail = elapsed_text.clone();
                    notifier.update_job(
                        progress_handle,
                        &JobProgressUpdate {
                            headline,
                            source_value,
                            target_value,
                            percent: None,
                            detail_text: Some(&elapsed_text),
                            batch_progress,
                        },
                    );
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(anyhow::anyhow!("{}", t("err_unexpected_exit")));
            }
        }
    }
}

pub fn format_action_headline(target: &str, target_display: &str) -> String {
    let normalized = target.trim().to_lowercase();
    match normalized.as_str() {
        "compress" => t("notify_status_compressing").to_string(),
        "discord" | "discord_20mb" | "discord_8mb" | "email_25mb" => {
            format!("{}: {}", t("notify_status_compressing"), target_display)
        }
        s if s.starts_with("target_") => {
            format!("{}: {}", t("notify_status_compressing"), target_display)
        }
        "web_opt" | "web-opt" => t("notify_status_optimizing").to_string(),
        s if s.starts_with("resize_") => format!(
            "{}: {}",
            t("notify_status_resizing"),
            s.trim_start_matches("resize_")
        ),
        "strip-metadata" | "strip_metadata" => t("notify_status_stripping").to_string(),
        "frames" | "images" | "png-frames" => {
            format!("{}: {}", t("notify_status_extracting"), target_display)
        }
        "merge-pdf" | "merge_pdf" => t("notify_status_merging").to_string(),
        "split-pdf" | "split_pdf" => "Splitting PDF".to_string(),
        s if s.starts_with("pdf-pages:") || s.starts_with("pdf_pages:") => {
            "Reordering PDF Pages".to_string()
        }
        s if s.starts_with("rotate-") || s.starts_with("rotate_") => {
            format!("Rotating: {}", target_display)
        }
        s if s.starts_with("flip-") || s.starts_with("flip_") => {
            format!("Flipping: {}", target_display)
        }
        "decode-qr" | "decode_qr" => "Decoding QR Code".to_string(),
        "normalize" | "normalize-audio" | "normalize_audio" => "Normalizing Audio".to_string(),
        "remove-audio" | "remove_audio" | "mute" => "Removing Audio".to_string(),
        _ => format!("{}: {}", t("notify_status_converting"), target_display),
    }
}

pub(super) fn format_eta(batch_start: std::time::Instant, curr: usize, total: usize) -> String {
    if curr == 0 || curr >= total {
        return String::new();
    }
    let elapsed = batch_start
        .elapsed()
        .saturating_sub(crate::process::job_paused_duration())
        .as_secs_f64();
    let avg = elapsed / curr as f64;
    let rem_secs = (avg * (total - curr) as f64).round() as u64;
    if rem_secs < 60 {
        format!(" (ETA: {}s)", rem_secs)
    } else {
        format!(" (ETA: {}m {}s)", rem_secs / 60, rem_secs % 60)
    }
}

pub(crate) fn compute_converted_orig_bytes(
    succeeded_inputs: &[PathBuf],
    file_sizes: &std::collections::HashMap<PathBuf, u64>,
) -> u64 {
    succeeded_inputs
        .iter()
        .map(|p| file_sizes.get(p).copied().unwrap_or(0))
        .sum()
}

pub(super) fn print_skipped_items(skipped: &[(PathBuf, converter::SkipReason)]) {
    for (path, reason) in skipped {
        match reason {
            converter::SkipReason::LargerThanInput {
                orig_bytes,
                out_bytes,
            } => {
                println!(
                    "Skipped (output would be larger: {} -> {}): {}",
                    format_bytes(*orig_bytes),
                    format_bytes(*out_bytes),
                    path.display()
                );
            }
            converter::SkipReason::SameExtension => {
                println!("{}: {}", t("msg_skipped_same_ext"), path.display());
            }
            converter::SkipReason::UnsupportedInMixedBatch => {
                println!("{}: {}", t("msg_skipped_unsupported"), path.display());
            }
        }
    }
}

fn build_batch_notification_message(
    success_count: usize,
    skipped: &[(PathBuf, converter::SkipReason)],
    fail_count: usize,
    savings_str: &str,
) -> (String, String) {
    let skipped_count = skipped.len();
    let larger_items: Vec<(&PathBuf, u64, u64)> = skipped
        .iter()
        .filter_map(|(p, r)| match r {
            converter::SkipReason::LargerThanInput {
                orig_bytes,
                out_bytes,
            } => Some((p, *orig_bytes, *out_bytes)),
            _ => None,
        })
        .collect();
    let larger_count = larger_items.len();

    if fail_count == 0 && success_count == 0 && skipped_count > 0 {
        if larger_count == skipped_count {
            if let Some((path, orig_bytes, out_bytes)) =
                larger_items.first().filter(|_| skipped_count == 1)
            {
                let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("file");
                return (
                    t("notify_skipped_larger").to_string(),
                    format!(
                        "{}\n{} -> {}",
                        file_name,
                        format_bytes(*orig_bytes),
                        format_bytes(*out_bytes)
                    ),
                );
            }
            return (
                t("notify_skipped_larger").to_string(),
                format!(
                    "{} {} (skipped: output would be larger)",
                    skipped_count,
                    t("label_skipped")
                ),
            );
        }
        if larger_count > 0 {
            return (
                t("notify_all_skipped").to_string(),
                format!(
                    "{} {} ({} skipped: output would be larger)",
                    skipped_count,
                    t("label_skipped"),
                    larger_count
                ),
            );
        }
        return (
            t("notify_all_skipped").to_string(),
            format!("{} {}", skipped_count, t("label_skipped")),
        );
    }

    if fail_count == 0 {
        let summary = if skipped_count > 0 {
            if larger_count > 0 {
                format!(
                    "{} {}, {} {} ({} skipped: output would be larger) • {}",
                    success_count,
                    t("label_files_converted"),
                    skipped_count,
                    t("label_skipped"),
                    larger_count,
                    savings_str
                )
            } else {
                format!(
                    "{} {}, {} {} • {}",
                    success_count,
                    t("label_files_converted"),
                    skipped_count,
                    t("label_skipped"),
                    savings_str
                )
            }
        } else {
            format!(
                "{} {} • {}",
                success_count,
                t("label_files_converted"),
                savings_str
            )
        };
        return (t("notify_done_batch").to_string(), summary);
    }

    let body = if larger_count > 0 {
        format!(
            "{} {}, {} {}, {} {} ({} skipped: output would be larger) • {}",
            success_count,
            t("label_succeeded"),
            skipped_count,
            t("label_skipped"),
            fail_count,
            t("label_failed"),
            larger_count,
            savings_str
        )
    } else {
        format!(
            "{} {}, {} {} • {}",
            success_count,
            t("label_succeeded"),
            fail_count,
            t("label_failed"),
            savings_str
        )
    };
    (t("notify_partial_batch").to_string(), body)
}

pub(super) fn notify_batch_outcome(
    notifier: &Notifier,
    progress_handle: &mut Option<crate::notification::ProgressSession>,
    cancelled: bool,
    success_count: usize,
    skipped: &[(PathBuf, converter::SkipReason)],
    fail_count: usize,
    savings_str: &str,
) -> Result<()> {
    if cancelled {
        notifier.cancel_progress(
            progress_handle,
            t("notify_cancelled"),
            &format!("{} {}", success_count, t("label_files_converted")),
        );
        bail!("{}", t("err_job_cancelled"));
    }

    if success_count == 0 && skipped.is_empty() {
        notifier.error_progress(
            progress_handle,
            t("notify_failed"),
            &format!("{} {}", fail_count, t("label_failed")),
        );
        bail!("{}", t("err_batch_all_failed"));
    }

    let (title, body) =
        build_batch_notification_message(success_count, skipped, fail_count, savings_str);
    notifier.finish_progress(progress_handle, &title, &body);
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LargerPromptChoice {
    Keep,
    Skip,
    AlwaysKeep,
    NeverKeep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LargerPromptMode {
    NonInteractiveKeep,
    Tty,
    DesktopGui,
}

pub fn detect_larger_prompt_mode(no_notify: bool) -> LargerPromptMode {
    use std::io::IsTerminal;

    let non_interactive = std::env::var("KONVERT_NON_INTERACTIVE")
        .map(|v| {
            let t = v.trim();
            t == "1" || t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("yes")
        })
        .unwrap_or(false);
    if non_interactive || cfg!(test) {
        return LargerPromptMode::NonInteractiveKeep;
    }
    if std::io::stdin().is_terminal() {
        return LargerPromptMode::Tty;
    }
    let has_display = std::env::var("WAYLAND_DISPLAY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
        || std::env::var("DISPLAY")
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);
    if !no_notify && has_display {
        return LargerPromptMode::DesktopGui;
    }
    LargerPromptMode::NonInteractiveKeep
}

pub fn parse_tty_larger_choice(raw: &str) -> Option<LargerPromptChoice> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "k" | "keep" => Some(LargerPromptChoice::Keep),
        "s" | "skip" => Some(LargerPromptChoice::Skip),
        "a" | "always" => Some(LargerPromptChoice::AlwaysKeep),
        "n" | "never" => Some(LargerPromptChoice::NeverKeep),
        _ => None,
    }
}

fn prompt_larger_tty(file_name: &str, orig_bytes: u64, out_bytes: u64) -> LargerPromptChoice {
    use std::io::{BufRead, Write};

    eprintln!(
        "{}: {} ({} -> {})",
        t("prompt_larger_question"),
        file_name,
        format_bytes(orig_bytes),
        format_bytes(out_bytes),
    );
    let stdin = std::io::stdin();
    let mut reader = stdin.lock();
    for _ in 0..3 {
        eprint!("{}", t("prompt_larger_choices"));
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return LargerPromptChoice::Keep,
            Ok(_) => {
                if let Some(choice) = parse_tty_larger_choice(&line) {
                    return choice;
                }
                eprintln!("{}", t("prompt_larger_invalid"));
            }
        }
    }
    LargerPromptChoice::Keep
}

fn persist_larger_convert_policy(policy_val: &str, path_override: Option<&std::path::Path>) {
    let mut cfg = match path_override {
        Some(p) => crate::config::Config::load_from_path(p),
        None => crate::config::Config::load(),
    };
    if cfg
        .set_key_value("general.larger_convert_policy", policy_val)
        .is_ok()
    {
        let res = match path_override {
            Some(p) => cfg.save_to_path(p),
            None => cfg.save(),
        };
        if let Err(err) = res {
            crate::logger::warn(&format!(
                "Failed to persist larger_convert_policy='{}': {:#}",
                policy_val, err
            ));
        }
    }
}

pub(crate) struct ResolvedLargerCandidates {
    pub kept: Vec<(PathBuf, PathBuf)>,
    pub skipped: Vec<(PathBuf, converter::SkipReason)>,
}

pub(crate) fn resolve_larger_candidates_with<F>(
    candidates: Vec<converter::LargerConvertCandidate>,
    mut prompt_fn: F,
    persist_config_path: Option<&std::path::Path>,
) -> ResolvedLargerCandidates
where
    F: FnMut(&converter::LargerConvertCandidate) -> LargerPromptChoice,
{
    let mut kept = Vec::new();
    let mut skipped = Vec::new();
    let mut session_remembered: Option<bool> = None;

    for candidate in candidates {
        let should_keep = match session_remembered {
            Some(k) => k,
            None => match prompt_fn(&candidate) {
                LargerPromptChoice::Keep => true,
                LargerPromptChoice::Skip => false,
                LargerPromptChoice::AlwaysKeep => {
                    session_remembered = Some(true);
                    persist_larger_convert_policy("keep", persist_config_path);
                    true
                }
                LargerPromptChoice::NeverKeep => {
                    session_remembered = Some(false);
                    persist_larger_convert_policy("skip", persist_config_path);
                    false
                }
            },
        };

        if should_keep {
            let inp = candidate.input_path.clone();
            let out = converter::finalize_larger_convert_keep(candidate);
            kept.push((inp, out));
        } else {
            let (inp, reason) = converter::finalize_larger_convert_skip(candidate);
            skipped.push((inp, reason));
        }
    }

    ResolvedLargerCandidates { kept, skipped }
}

pub(super) fn resolve_larger_candidates(
    candidates: Vec<converter::LargerConvertCandidate>,
    no_notify: bool,
) -> ResolvedLargerCandidates {
    if candidates.is_empty() {
        return ResolvedLargerCandidates {
            kept: Vec::new(),
            skipped: Vec::new(),
        };
    }
    let mode = detect_larger_prompt_mode(no_notify);
    resolve_larger_candidates_with(
        candidates,
        |cand| match mode {
            LargerPromptMode::NonInteractiveKeep => LargerPromptChoice::Keep,
            LargerPromptMode::Tty => {
                let name = cand
                    .input_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("file");
                prompt_larger_tty(name, cand.orig_bytes, cand.out_bytes)
            }
            LargerPromptMode::DesktopGui => {
                let name = cand
                    .input_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("file");
                match crate::gui::prompt_larger_output_gui(name, cand.orig_bytes, cand.out_bytes) {
                    Some(resp) => match (resp.action, resp.remember) {
                        (crate::gui::GuiLargerAction::Keep, true) => LargerPromptChoice::AlwaysKeep,
                        (crate::gui::GuiLargerAction::Keep, false) => LargerPromptChoice::Keep,
                        (crate::gui::GuiLargerAction::Skip, true) => LargerPromptChoice::NeverKeep,
                        (crate::gui::GuiLargerAction::Skip, false) => LargerPromptChoice::Skip,
                    },
                    None => LargerPromptChoice::Keep,
                }
            }
        },
        None,
    )
}
