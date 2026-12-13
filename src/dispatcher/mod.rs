mod integrations;
mod stdin;

pub use integrations::handle_desktop_integrations;
pub use stdin::run_stdin_conversion;

use anyhow::{Result, bail};
use std::path::{Path, PathBuf};

use crate::converter::{self, ConvertOptions};
use crate::history::{self, HistoryEntry, add_history_entry, format_bytes};
use crate::i18n::t;
use crate::notification::{JobProgressUpdate, Notifier};
use crate::process::{remove_pid_lock, write_pid_lock};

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

enum WorkerProgressMsg<T> {
    Progress(i32, String),
    Done(Result<T>),
}

/// Waits for a background conversion/merge worker while forwarding genuine progress updates
/// or honest elapsed-time indeterminate ticks (never fabricating fake percentages) and
/// reflecting pause/resume state in desktop notifications.
fn wait_for_worker_with_progress<T>(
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
        "discord_20mb" | "discord_8mb" | "email_25mb" => {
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

fn format_eta(batch_start: std::time::Instant, curr: usize, total: usize) -> String {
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

fn print_skipped_items(skipped: &[(PathBuf, converter::SkipReason)]) {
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
                println!("Skipped (unsupported format): {}", path.display());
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
                    "Skipped (Larger Output)".to_string(),
                    format!(
                        "{}\n{} -> {}",
                        file_name,
                        format_bytes(*orig_bytes),
                        format_bytes(*out_bytes)
                    ),
                );
            }
            return (
                "Skipped (Larger Output)".to_string(),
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

fn notify_batch_outcome(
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

/// Çoklu görsel veya PDF dosyalarını tek bir PDF belgesinde birleştirir.
pub fn run_merge_pdf(
    files: &[PathBuf],
    custom_output_dir: Option<&Path>,
    dry_run: bool,
    policy: converter::OutputPolicy,
    notifier: &Notifier,
) -> Result<()> {
    if dry_run {
        println!(
            "[Dry Run] Planning merge into single PDF ({} input files):",
            files.len()
        );
        let Some(first_file) = files.first() else {
            println!("  (no input files)");
            println!("[Dry Run] Completed: 0 output files planned, 0 written.");
            return Ok(());
        };
        let first_stem = first_file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("images");
        let target_dir = converter::get_output_dir(first_file, custom_output_dir);
        let out_pdf = target_dir.join(format!("{}_merged.pdf", first_stem));
        for (i, f) in files.iter().enumerate() {
            println!("  {:2}. {}", i + 1, f.display());
        }
        println!("  -> Output: {}", out_pdf.display());
        println!(
            "  -> Collision: {}",
            if out_pdf.exists() {
                "yes (file exists)"
            } else {
                "none"
            }
        );
        println!("[Dry Run] Completed: 1 output file planned, 0 written.");
        return Ok(());
    }

    if files.is_empty() {
        bail!("{}", t("err_no_merge_files"));
    }

    write_pid_lock();
    let orig_bytes: u64 = files
        .iter()
        .map(|f| f.metadata().map(|m| m.len()).unwrap_or(0))
        .sum();
    let headline = t("notify_status_merging");
    let source_label = format!("{} ({})", files.len(), format_bytes(orig_bytes));
    let mut progress_handle = notifier.start_job(&JobProgressUpdate {
        headline,
        source_value: &source_label,
        target_value: "PDF",
        percent: None,
        detail_text: Some("..."),
        batch_progress: Some((0, files.len() as u64)),
    });

    let (tx, rx) = std::sync::mpsc::channel();
    let merge_files = files.to_vec();
    let merge_out_dir = custom_output_dir.map(PathBuf::from);
    std::thread::spawn(move || {
        let res = converter::merge_images_to_pdf_with_policy(
            &merge_files,
            merge_out_dir.as_deref(),
            policy,
        );
        let _ = tx.send(WorkerProgressMsg::Done(res));
    });

    let merge_res = wait_for_worker_with_progress(
        &rx,
        notifier,
        &mut progress_handle,
        headline,
        &source_label,
        "PDF",
        Some((0, files.len() as u64)),
    );

    match merge_res {
        Ok(out_pdf) => {
            remove_pid_lock();
            let out_bytes = history::path_size_bytes(&out_pdf);
            let out_name = out_pdf
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("merged.pdf");
            let msg = format!(
                "{} images merged into single PDF:\n{}\n({} -> {})",
                files.len(),
                out_pdf.display(),
                format_bytes(orig_bytes),
                format_bytes(out_bytes)
            );
            println!("{}", msg);
            notifier.finish_progress(
                &mut progress_handle,
                t("notify_done_single"),
                &format!(
                    "{}\n{} -> {}",
                    out_name,
                    format_bytes(orig_bytes),
                    format_bytes(out_bytes)
                ),
            );

            let _ = add_history_entry(HistoryEntry {
                timestamp: history::current_timestamp(),
                target: "merge-pdf".into(),
                file_count: files.len(),
                original_size_bytes: orig_bytes,
                output_size_bytes: out_bytes,
                savings_percent: 0.0,
                status: "Success".into(),
                output_path: Some(out_pdf.to_string_lossy().to_string()),
            });
            Ok(())
        }
        Err(err) if crate::process::is_cancelled_error(&err) => {
            remove_pid_lock();
            let cancel_msg = t("err_job_cancelled");
            eprintln!("{}", cancel_msg);
            notifier.cancel_progress(&mut progress_handle, t("notify_cancelled"), &source_label);

            let _ = add_history_entry(HistoryEntry {
                timestamp: history::current_timestamp(),
                target: "merge-pdf".into(),
                file_count: files.len(),
                original_size_bytes: orig_bytes,
                output_size_bytes: 0,
                savings_percent: 0.0,
                status: "Cancelled".into(),
                output_path: None,
            });
            bail!("{}", cancel_msg);
        }
        Err(err) => {
            remove_pid_lock();
            let msg = format!("Failed to merge PDF:\n{:#}", err);
            eprintln!("{}", msg);
            notifier.error_progress(&mut progress_handle, t("notify_failed"), &msg);

            let _ = add_history_entry(HistoryEntry {
                timestamp: history::current_timestamp(),
                target: "merge-pdf".into(),
                file_count: files.len(),
                original_size_bytes: orig_bytes,
                output_size_bytes: 0,
                savings_percent: 0.0,
                status: "Failed".into(),
                output_path: None,
            });
            bail!("PDF merge failed");
        }
    }
}

/// Simülasyon (dry-run) kipinde dönüştürme planını ve çakışma durumunu yazdırır.
pub fn run_dry_run(files: &[PathBuf], opts: &ConvertOptions, force: bool) -> Result<()> {
    println!("[Dry Run] Planning conversion for {} file(s):", files.len());
    println!("  Target Action : {}", opts.target);
    println!("  Parallel Jobs : {}", opts.jobs);
    if let Some(dir) = &opts.custom_output_dir {
        println!("  Output Folder : {}", dir.display());
    }
    if opts.skip_if_larger {
        println!("  Skip If Larger: enabled");
    }
    println!();

    let mut collisions = 0;
    let mut skipped = 0;
    let mut errors = 0;
    let mut planned_outputs: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    for (i, file) in files.iter().enumerate() {
        if file.as_os_str() != "-" && !file.exists() {
            println!(
                "  {:2}. {} -> [{}]",
                i + 1,
                file.display(),
                t("dry_run_file_not_found")
            );
            errors += 1;
            continue;
        }
        if opts.skip_same_ext && converter::should_skip_same_ext(file, &opts.target) {
            println!(
                "  {:2}. {} -> [{}]",
                i + 1,
                file.display(),
                t("msg_skipped_same_ext")
            );
            skipped += 1;
            continue;
        }
        match converter::plan_output_path(file, opts, force) {
            Ok((predicted, exists_on_disk)) => {
                let intra_conflict = planned_outputs.contains(&predicted);
                let resolved = if intra_conflict {
                    converter::next_free_path(&predicted, |p| {
                        planned_outputs.contains(p) || (!force && p.exists())
                    })
                } else {
                    predicted.clone()
                };
                let collision = exists_on_disk || intra_conflict || resolved != predicted;
                let status = if exists_on_disk && force && resolved == predicted {
                    collisions += 1;
                    "(overwriting existing)"
                } else if collision {
                    collisions += 1;
                    "(collision resolved with new name)"
                } else {
                    "(new file)"
                };
                let trash_note = if opts.delete_original {
                    " [move original to Trash]"
                } else {
                    ""
                };
                planned_outputs.insert(resolved.clone());
                println!(
                    "  {:2}. {} -> {} {}{}",
                    i + 1,
                    file.display(),
                    resolved.display(),
                    status,
                    trash_note
                );
            }
            Err(err) => {
                println!("  {:2}. {} -> [Error: {}]", i + 1, file.display(), err);
                errors += 1;
            }
        }
    }
    println!();
    println!(
        "[Dry Run] Completed: {} file(s) planned, {} skipped, {} collision(s), 0 files modified.",
        files.len().saturating_sub(skipped + errors),
        skipped,
        collisions
    );
    if errors > 0 {
        bail!("Dry run failed with {} error(s).", errors);
    }
    Ok(())
}

/// Tek dosya dönüştürme akışını yürütür, anlık D-Bus ilerleme çubuğu yayınlar ve geçmiş kaydını yazar.
pub fn run_single_conversion(
    file: &Path,
    opts: &ConvertOptions,
    orig_total_bytes: u64,
    target_display: &str,
    notifier: &Notifier,
) -> Result<()> {
    let file_name = file.file_name().and_then(|s| s.to_str()).unwrap_or("file");

    if opts.skip_same_ext && converter::should_skip_same_ext(file, &opts.target) {
        remove_pid_lock();
        println!("{}: {}", t("msg_skipped_same_ext"), file.display());
        notifier.success(
            t("notify_all_skipped"),
            &format!("{}: {}", file_name, t("msg_skipped_same_ext")),
        );
        return Ok(());
    }

    let headline = format_action_headline(&opts.target, target_display);
    let source_label = if orig_total_bytes > 0 {
        format!("{} ({})", file_name, format_bytes(orig_total_bytes))
    } else {
        file_name.to_string()
    };

    let mut progress_handle = notifier.start_job(&JobProgressUpdate {
        headline: &headline,
        source_value: &source_label,
        target_value: target_display,
        percent: None,
        detail_text: Some("..."),
        batch_progress: None,
    });

    let (tx, rx) = std::sync::mpsc::channel();
    let target_file = file.to_path_buf();
    let convert_opts = opts.clone();
    let progress_tx = tx.clone();
    std::thread::spawn(move || {
        let res = converter::convert_single_outcome_with_progress(
            &target_file,
            &convert_opts,
            move |pct, text| {
                let _ = progress_tx.send(WorkerProgressMsg::Progress(pct, text.to_string()));
            },
        );
        let _ = tx.send(WorkerProgressMsg::Done(res));
    });

    let convert_res = wait_for_worker_with_progress(
        &rx,
        notifier,
        &mut progress_handle,
        &headline,
        &source_label,
        target_display,
        None,
    );

    match convert_res {
        Ok(converter::ConvertOutcome::Converted(output)) => {
            remove_pid_lock();
            if matches!(
                converter::TargetAction::parse(&opts.target),
                Ok(converter::TargetAction::DecodeQr)
            ) {
                notifier.finish_progress(
                    &mut progress_handle,
                    "QR Code Decoded",
                    &format!("{}\nPayload printed & copied to clipboard", file_name),
                );
                let _ = add_history_entry(HistoryEntry {
                    timestamp: history::current_timestamp(),
                    target: opts.target.clone(),
                    file_count: 1,
                    original_size_bytes: orig_total_bytes,
                    output_size_bytes: orig_total_bytes,
                    savings_percent: 0.0,
                    status: "Success".into(),
                    output_path: Some(output.to_string_lossy().to_string()),
                });
                return Ok(());
            }

            let out_bytes = history::path_size_bytes(&output);
            let savings_str = calculate_savings_str(orig_total_bytes, out_bytes);
            let out_name = output
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("output");

            let msg = format!("Converted:\n{}\n{}", output.display(), savings_str);
            println!("{}", msg);
            notifier.finish_progress(
                &mut progress_handle,
                t("notify_done_single"),
                &format!("{}\n{}", out_name, savings_str),
            );

            let savings_pct = calculate_savings_pct(orig_total_bytes, out_bytes);
            let _ = add_history_entry(HistoryEntry {
                timestamp: history::current_timestamp(),
                target: opts.target.clone(),
                file_count: 1,
                original_size_bytes: orig_total_bytes,
                output_size_bytes: out_bytes,
                savings_percent: savings_pct,
                status: "Success".into(),
                output_path: Some(output.to_string_lossy().to_string()),
            });
            Ok(())
        }
        Ok(converter::ConvertOutcome::Skipped(skipped_path, reason)) => {
            remove_pid_lock();
            match reason {
                converter::SkipReason::LargerThanInput {
                    orig_bytes,
                    out_bytes,
                } => {
                    println!(
                        "Skipped (output would be larger: {} -> {}): {}",
                        format_bytes(orig_bytes),
                        format_bytes(out_bytes),
                        skipped_path.display()
                    );
                    notifier.finish_progress(
                        &mut progress_handle,
                        "Skipped (Larger Output)",
                        &format!(
                            "{}\n{} -> {}",
                            file_name,
                            format_bytes(orig_bytes),
                            format_bytes(out_bytes)
                        ),
                    );
                }
                converter::SkipReason::SameExtension => {
                    println!("{}: {}", t("msg_skipped_same_ext"), skipped_path.display());
                    notifier.finish_progress(
                        &mut progress_handle,
                        t("notify_all_skipped"),
                        &format!("{}: {}", file_name, t("msg_skipped_same_ext")),
                    );
                }
                converter::SkipReason::UnsupportedInMixedBatch => {
                    println!("Skipped (unsupported format): {}", skipped_path.display());
                    notifier.finish_progress(
                        &mut progress_handle,
                        "Skipped (Unsupported)",
                        file_name,
                    );
                }
            }
            let _ = add_history_entry(HistoryEntry {
                timestamp: history::current_timestamp(),
                target: opts.target.clone(),
                file_count: 1,
                original_size_bytes: orig_total_bytes,
                output_size_bytes: 0,
                savings_percent: 0.0,
                status: "Skipped".into(),
                output_path: None,
            });
            Ok(())
        }
        Err(err) if crate::process::is_cancelled_error(&err) => {
            remove_pid_lock();
            let cancel_msg = t("err_job_cancelled");
            eprintln!("{}", cancel_msg);
            notifier.cancel_progress(&mut progress_handle, t("notify_cancelled"), file_name);

            let _ = add_history_entry(HistoryEntry {
                timestamp: history::current_timestamp(),
                target: opts.target.clone(),
                file_count: 1,
                original_size_bytes: orig_total_bytes,
                output_size_bytes: 0,
                savings_percent: 0.0,
                status: "Cancelled".into(),
                output_path: None,
            });
            bail!("{}", cancel_msg);
        }
        Err(err) => {
            remove_pid_lock();
            let msg = format!("Failed to convert {}:\n{:#}", file.display(), err);
            eprintln!("{}", msg);
            notifier.error_progress(&mut progress_handle, file_name, &format!("{:#}", err));

            let _ = add_history_entry(HistoryEntry {
                timestamp: history::current_timestamp(),
                target: opts.target.clone(),
                file_count: 1,
                original_size_bytes: orig_total_bytes,
                output_size_bytes: 0,
                savings_percent: 0.0,
                status: "Failed".into(),
                output_path: None,
            });
            bail!("Conversion failed: {:#}", err);
        }
    }
}

/// Toplu dosya dönüştürme akışını Rayon iş parçacığı havuzuyla yürütür, anlık ilerleme çubuğu ve ETA yayınlar.
pub fn run_batch_conversion(
    files: &[PathBuf],
    opts: &ConvertOptions,
    orig_total_bytes: u64,
    target_display: &str,
    notifier: &Notifier,
) -> Result<()> {
    let total_count = files.len();
    let headline = format_action_headline(&opts.target, target_display);
    let initial_source = format!("[0/{}] ({})", total_count, format_bytes(orig_total_bytes));
    let mut progress_handle = notifier.start_job(&JobProgressUpdate {
        headline: &headline,
        source_value: &initial_source,
        target_value: target_display,
        percent: Some(0),
        detail_text: Some("0%"),
        batch_progress: Some((0, total_count as u64)),
    });

    let file_sizes: std::collections::HashMap<PathBuf, u64> = files
        .iter()
        .map(|f| (f.clone(), f.metadata().map(|m| m.len()).unwrap_or(0)))
        .collect();

    let batch_start = std::time::Instant::now();
    let mut last_notify_emit = std::time::Instant::now()
        .checked_sub(std::time::Duration::from_secs(1))
        .unwrap_or_else(std::time::Instant::now);
    let batch_result =
        converter::convert_batch_with_progress(files, opts, |curr, total, file, percent| {
            let file_name = file.file_name().and_then(|s| s.to_str()).unwrap_or("file");
            let eta_str = format_eta(batch_start, curr, total);
            if curr == 1 || curr == total || last_notify_emit.elapsed().as_millis() >= 150 {
                let source_val = format!("[{}/{}] {}", curr, total, file_name);
                let progress_text = format!("{}%{}", percent, eta_str);
                notifier.update_job(
                    &mut progress_handle,
                    &JobProgressUpdate {
                        headline: &headline,
                        source_value: &source_val,
                        target_value: target_display,
                        percent: Some(percent),
                        detail_text: Some(&progress_text),
                        batch_progress: Some((curr as u64, total as u64)),
                    },
                );
                last_notify_emit = std::time::Instant::now();
            }
            println!(
                "[{}/{}] {} ({}%{})",
                curr, total, file_name, percent, eta_str
            );
        });

    remove_pid_lock();

    let success_count = batch_result.succeeded.len();
    let skipped_count = batch_result.skipped.len();
    let fail_count = batch_result.failed.len();

    let converted_orig_bytes =
        compute_converted_orig_bytes(&batch_result.succeeded_inputs, &file_sizes);

    let out_total_bytes: u64 = batch_result
        .succeeded
        .iter()
        .map(|path| history::path_size_bytes(path))
        .sum();
    let savings_str = calculate_savings_str(converted_orig_bytes, out_total_bytes);
    let savings_pct = calculate_savings_pct(converted_orig_bytes, out_total_bytes);

    print_skipped_items(&batch_result.skipped_details);

    if skipped_count > 0 {
        println!(
            "Batch conversion finished: {} succeeded, {} skipped, {} failed. {}",
            success_count, skipped_count, fail_count, savings_str
        );
    } else {
        println!(
            "Batch conversion finished: {} succeeded, {} failed. {}",
            success_count, fail_count, savings_str
        );
    }

    for (file, err) in &batch_result.failed {
        eprintln!("Error ({}): {}", file.display(), err);
    }

    let _ = add_history_entry(HistoryEntry {
        timestamp: history::current_timestamp(),
        target: opts.target.clone(),
        file_count: total_count,
        original_size_bytes: converted_orig_bytes,
        output_size_bytes: out_total_bytes,
        savings_percent: savings_pct,
        status: if batch_result.cancelled {
            "Cancelled".into()
        } else if fail_count == 0 {
            "Success".into()
        } else {
            "Partial".into()
        },
        output_path: batch_result
            .succeeded
            .first()
            .map(|p| p.to_string_lossy().to_string()),
    });

    notify_batch_outcome(
        notifier,
        &mut progress_handle,
        batch_result.cancelled,
        success_count,
        &batch_result.skipped_details,
        fail_count,
        &savings_str,
    )
}

#[derive(Debug, Clone, Default)]
pub struct MixedTargets {
    pub image: Option<String>,
    pub video: Option<String>,
    pub audio: Option<String>,
    pub doc: Option<String>,
    pub subtitle: Option<String>,
    pub ignore_unsupported: bool,
}

impl MixedTargets {
    pub fn any_set(&self) -> bool {
        self.image.is_some()
            || self.video.is_some()
            || self.audio.is_some()
            || self.doc.is_some()
            || self.subtitle.is_some()
    }

    pub fn resolve_target_for_file(&self, file: &Path) -> Option<String> {
        let ext = file
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let raw = if converter::is_image_ext(&ext) {
            self.image.as_deref()
        } else if converter::is_video_ext(&ext) {
            self.video.as_deref()
        } else if converter::is_audio_ext(&ext) {
            self.audio.as_deref()
        } else if matches!(ext.as_str(), "pdf" | "docx" | "udf") {
            self.doc.as_deref()
        } else if converter::is_subtitle_ext(&ext) {
            self.subtitle.as_deref()
        } else {
            None
        };
        raw.map(|t| t.trim().trim_start_matches('.').to_lowercase())
    }

    pub fn summary_label(&self) -> String {
        let mut parts = Vec::new();
        if let Some(ref t) = self.image {
            parts.push(format!("img->{}", t));
        }
        if let Some(ref t) = self.video {
            parts.push(format!("vid->{}", t));
        }
        if let Some(ref t) = self.audio {
            parts.push(format!("aud->{}", t));
        }
        if let Some(ref t) = self.doc {
            parts.push(format!("doc->{}", t));
        }
        if let Some(ref t) = self.subtitle {
            parts.push(format!("sub->{}", t));
        }
        if parts.is_empty() {
            "mixed".to_string()
        } else {
            parts.join(", ")
        }
    }
}

/// Routes each file in a batch according to `MixedTargets` (or filters unsupported files
/// when `--ignore-unsupported` is set with a single target).
pub fn run_mixed_or_filtered_conversion(
    files: &[PathBuf],
    base_opts: &ConvertOptions,
    mixed: &MixedTargets,
    dry_run: bool,
    notifier: &Notifier,
) -> Result<()> {
    let mut work_items: Vec<(PathBuf, ConvertOptions, u64)> = Vec::new();
    let mut pre_skipped: Vec<(PathBuf, converter::SkipReason)> = Vec::new();
    let mut unsupported_errors: Vec<(PathBuf, String)> = Vec::new();

    for file in files {
        let resolved_target = if mixed.any_set() {
            mixed.resolve_target_for_file(file)
        } else {
            Some(base_opts.target.clone())
        };

        let Some(target) = resolved_target else {
            if mixed.ignore_unsupported {
                pre_skipped.push((file.clone(), converter::SkipReason::UnsupportedInMixedBatch));
            } else {
                unsupported_errors.push((
                    file.clone(),
                    format!("No target format specified for '{}'", file.display()),
                ));
            }
            continue;
        };

        let mut per_opts = base_opts.clone();
        per_opts.target = target.clone();
        let supported = converter::TargetAction::parse(&target)
            .map(|act| converter::is_input_supported_for_action(file, &act))
            .unwrap_or(false);
        if !supported {
            if mixed.ignore_unsupported {
                pre_skipped.push((file.clone(), converter::SkipReason::UnsupportedInMixedBatch));
            } else {
                unsupported_errors.push((
                    file.clone(),
                    format!(
                        "{}: {} -> {}",
                        t("err_unsupported_conversion"),
                        file.display(),
                        target
                    ),
                ));
            }
            continue;
        }

        if per_opts.skip_same_ext && converter::should_skip_same_ext(file, &per_opts.target) {
            pre_skipped.push((file.clone(), converter::SkipReason::SameExtension));
            continue;
        }

        let orig_bytes = file.metadata().map(|m| m.len()).unwrap_or(0);
        work_items.push((file.clone(), per_opts, orig_bytes));
    }

    if dry_run {
        println!(
            "[Dry Run] Planning mixed-media conversion for {} file(s):",
            files.len()
        );
        for (i, (file, _)) in pre_skipped.iter().enumerate() {
            println!(
                "  {:2}. {} -> [Skipped (unsupported/same-ext)]",
                i + 1,
                file.display()
            );
        }
        for (i, (file, opts, _)) in work_items.iter().enumerate() {
            let idx = pre_skipped.len() + i + 1;
            match converter::plan_output_path(file, opts, opts.force) {
                Ok((pred, _)) => {
                    println!(
                        "  {:2}. {} -> {} ({})",
                        idx,
                        file.display(),
                        pred.display(),
                        opts.target
                    );
                }
                Err(err) => {
                    println!("  {:2}. {} -> [Error: {}]", idx, file.display(), err);
                }
            }
        }
        for (file, err) in &unsupported_errors {
            println!("  [Error] {}: {}", file.display(), err);
        }
        if !unsupported_errors.is_empty() {
            bail!(
                "Dry run failed with {} unsupported file(s).",
                unsupported_errors.len()
            );
        }
        return Ok(());
    }

    if !unsupported_errors.is_empty() && work_items.is_empty() {
        remove_pid_lock();
        for (file, err) in &unsupported_errors {
            eprintln!("Error ({}): {}", file.display(), err);
        }
        bail!("{}", unsupported_errors[0].1);
    }

    let target_label = if mixed.any_set() {
        mixed.summary_label()
    } else {
        base_opts.target.to_uppercase()
    };

    if work_items.is_empty() {
        remove_pid_lock();
        print_skipped_items(&pre_skipped);
        notifier.success(
            t("notify_all_skipped"),
            &format!("{} {}", pre_skipped.len(), t("label_skipped")),
        );
        let _ = add_history_entry(HistoryEntry {
            timestamp: history::current_timestamp(),
            target: target_label,
            file_count: files.len(),
            original_size_bytes: 0,
            output_size_bytes: 0,
            savings_percent: 0.0,
            status: "Skipped".into(),
            output_path: None,
        });
        return Ok(());
    }

    let orig_total_bytes: u64 = work_items.iter().map(|(_, _, sz)| *sz).sum();
    let total_work = work_items.len();
    let headline = if mixed.any_set() {
        format!("{}: {}", t("notify_status_converting"), target_label)
    } else {
        format_action_headline(&base_opts.target, &target_label)
    };
    let initial_source = format!("[0/{}] ({})", total_work, format_bytes(orig_total_bytes));
    let mut progress_handle = notifier.start_job(&JobProgressUpdate {
        headline: &headline,
        source_value: &initial_source,
        target_value: &target_label,
        percent: Some(0),
        detail_text: Some("0%"),
        batch_progress: Some((0, total_work as u64)),
    });

    converter::reset_claimed_outputs();
    let jobs = base_opts.jobs.max(1).min(total_work.max(1));
    converter::set_job_count(jobs);

    enum MixedItem {
        Succeeded(PathBuf, u64),
        Skipped(PathBuf, converter::SkipReason),
        Failed(PathBuf, String),
        Cancelled,
    }

    let batch_start = std::time::Instant::now();
    let results = {
        let progress_state = std::sync::Mutex::new((
            0usize,
            std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(1))
                .unwrap_or_else(std::time::Instant::now),
            &mut progress_handle,
        ));
        let run_par = || {
            use rayon::prelude::*;
            work_items
                .par_iter()
                .map(|(file, per_opts, orig_bytes)| {
                    if crate::process::wait_if_paused_or_cancelled().is_err() {
                        return MixedItem::Cancelled;
                    }
                    let res =
                        converter::convert_single_outcome_with_progress(file, per_opts, |_, _| {});
                    if matches!(&res, Err(e) if crate::process::is_cancelled_error(e)) {
                        return MixedItem::Cancelled;
                    }

                    let file_name = file.file_name().and_then(|s| s.to_str()).unwrap_or("file");
                    if let Ok(mut lock) = progress_state.lock() {
                        lock.0 += 1;
                        let curr = lock.0;
                        let pct = ((curr as f32 / total_work as f32) * 100.0) as i32;
                        let eta_str = format_eta(batch_start, curr, total_work);
                        if curr == 1 || curr == total_work || lock.1.elapsed().as_millis() >= 150 {
                            let source_val = format!("[{}/{}] {}", curr, total_work, file_name);
                            let progress_text = format!("{}%{}", pct, eta_str);
                            notifier.update_job(
                                lock.2,
                                &JobProgressUpdate {
                                    headline: &headline,
                                    source_value: &source_val,
                                    target_value: &target_label,
                                    percent: Some(pct),
                                    detail_text: Some(&progress_text),
                                    batch_progress: Some((curr as u64, total_work as u64)),
                                },
                            );
                            lock.1 = std::time::Instant::now();
                        }
                        println!(
                            "[{}/{}] {} ({}%{})",
                            curr, total_work, file_name, pct, eta_str
                        );
                    }

                    match res {
                        Ok(converter::ConvertOutcome::Converted(out)) => {
                            MixedItem::Succeeded(out, *orig_bytes)
                        }
                        Ok(converter::ConvertOutcome::Skipped(_, reason)) => {
                            MixedItem::Skipped(file.clone(), reason)
                        }
                        Err(e) if crate::process::is_cancelled_error(&e) => MixedItem::Cancelled,
                        Err(e) => MixedItem::Failed(file.clone(), format!("{:#}", e)),
                    }
                })
                .collect::<Vec<_>>()
        };

        match rayon::ThreadPoolBuilder::new().num_threads(jobs).build() {
            Ok(pool) => pool.install(run_par),
            Err(_) => run_par(),
        }
    };

    remove_pid_lock();

    let mut succeeded_out = Vec::new();
    let mut converted_orig_bytes = 0u64;
    let mut skipped_items: Vec<(PathBuf, converter::SkipReason)> = pre_skipped;
    let mut failed_items = unsupported_errors;
    let mut any_cancelled = crate::process::is_job_cancelled();

    for r in results {
        match r {
            MixedItem::Succeeded(out, orig_bytes) => {
                converted_orig_bytes += orig_bytes;
                succeeded_out.push(out);
            }
            MixedItem::Skipped(inp, reason) => skipped_items.push((inp, reason)),
            MixedItem::Failed(inp, err) => failed_items.push((inp, err)),
            MixedItem::Cancelled => any_cancelled = true,
        }
    }

    let out_total_bytes: u64 = succeeded_out
        .iter()
        .map(|p| history::path_size_bytes(p))
        .sum();
    let savings_str = calculate_savings_str(converted_orig_bytes, out_total_bytes);
    let savings_pct = calculate_savings_pct(converted_orig_bytes, out_total_bytes);
    let success_count = succeeded_out.len();
    let skipped_count = skipped_items.len();
    let fail_count = failed_items.len();

    print_skipped_items(&skipped_items);

    println!(
        "Batch conversion finished: {} succeeded, {} skipped, {} failed. {}",
        success_count, skipped_count, fail_count, savings_str
    );
    for (file, err) in &failed_items {
        eprintln!("Error ({}): {}", file.display(), err);
    }

    let _ = add_history_entry(HistoryEntry {
        timestamp: history::current_timestamp(),
        target: target_label,
        file_count: files.len(),
        original_size_bytes: converted_orig_bytes,
        output_size_bytes: out_total_bytes,
        savings_percent: savings_pct,
        status: if any_cancelled {
            "Cancelled".into()
        } else if fail_count == 0 {
            "Success".into()
        } else {
            "Partial".into()
        },
        output_path: succeeded_out
            .first()
            .map(|p| p.to_string_lossy().to_string()),
    });

    notify_batch_outcome(
        notifier,
        &mut progress_handle,
        any_cancelled,
        success_count,
        &skipped_items,
        fail_count,
        &savings_str,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_action_headline_variants() {
        let comp = format_action_headline("compress", "Compress");
        assert!(!comp.is_empty());

        let strip = format_action_headline("strip-metadata", "Strip Metadata");
        assert!(!strip.is_empty());
        assert_ne!(strip, comp);

        let webm = format_action_headline("webm", "WEBM");
        assert!(webm.ends_with(": WEBM"));

        let resize = format_action_headline("resize_1080p", "Resize (1080p)");
        assert!(resize.ends_with(": 1080p"));

        assert_eq!(
            format_action_headline("web_opt", "Web Optimize"),
            format_action_headline("web-opt", "Web Optimize")
        );
        assert_eq!(
            format_action_headline("strip_metadata", "Strip Metadata"),
            strip
        );
        assert_eq!(
            format_action_headline("split_pdf", "Split PDF"),
            "Splitting PDF"
        );
        assert_eq!(
            format_action_headline("split-pdf", "Split PDF"),
            "Splitting PDF"
        );
        assert_eq!(
            format_action_headline("rotate_90", "Rotate 90°"),
            "Rotating: Rotate 90°"
        );
        assert_eq!(
            format_action_headline("flip_h", "Flip (h)"),
            "Flipping: Flip (h)"
        );
        assert_eq!(
            format_action_headline("decode_qr", "Decode QR"),
            "Decoding QR Code"
        );
        assert_eq!(
            format_action_headline("decode-qr", "Decode QR"),
            "Decoding QR Code"
        );
        assert_eq!(
            format_action_headline("normalize_audio", "Normalize Audio"),
            "Normalizing Audio"
        );
        assert_eq!(
            format_action_headline("remove_audio", "Mute Video"),
            "Removing Audio"
        );
    }

    #[test]
    fn test_run_merge_pdf_empty_dry_run_no_panic() {
        let notifier = Notifier::new(false);
        run_merge_pdf(
            &[],
            None,
            true,
            converter::OutputPolicy::default(),
            &notifier,
        )
        .unwrap();
    }

    #[test]
    fn test_compute_converted_orig_bytes_excludes_failed_and_cancelled() {
        let mut sizes = std::collections::HashMap::new();
        let ok_file = PathBuf::from("ok.png");
        let fail_file = PathBuf::from("fail.mp4");
        let cancel_file = PathBuf::from("cancel.mp4");
        sizes.insert(ok_file.clone(), 1200);
        sizes.insert(fail_file, 100_000_000);
        sizes.insert(cancel_file, 50_000_000);

        let converted_orig = compute_converted_orig_bytes(&[ok_file], &sizes);
        assert_eq!(converted_orig, 1200);
    }

    #[test]
    fn test_batch_notification_message_reports_skip_larger() {
        let skipped = vec![(
            PathBuf::from("/tmp/tiny.jpg"),
            converter::SkipReason::LargerThanInput {
                orig_bytes: 500,
                out_bytes: 900,
            },
        )];
        let (title_all, body_all) = build_batch_notification_message(0, &skipped, 0, "0 B -> 0 B");
        assert_eq!(title_all, "Skipped (Larger Output)");
        assert!(body_all.contains("tiny.jpg"));

        let (_title_mixed, body_mixed) =
            build_batch_notification_message(2, &skipped, 0, "1.0 KB -> 500 B (-50%)");
        assert!(body_mixed.contains("output would be larger"));
    }

    #[test]
    fn test_mixed_targets_resolution_and_ignore_unsupported() {
        let mixed = MixedTargets {
            image: Some("webp".to_string()),
            video: Some("3gp".to_string()),
            audio: Some("mp3".to_string()),
            doc: Some("txt".to_string()),
            subtitle: Some("vtt".to_string()),
            ignore_unsupported: true,
        };
        assert_eq!(
            mixed.resolve_target_for_file(Path::new("a.PNG")).as_deref(),
            Some("webp")
        );
        assert_eq!(
            mixed.resolve_target_for_file(Path::new("b.3g2")).as_deref(),
            Some("3gp")
        );
        assert_eq!(
            mixed.resolve_target_for_file(Path::new("c.wav")).as_deref(),
            Some("mp3")
        );
        assert_eq!(
            mixed
                .resolve_target_for_file(Path::new("d.docx"))
                .as_deref(),
            Some("txt")
        );
        assert_eq!(
            mixed.resolve_target_for_file(Path::new("e.srt")).as_deref(),
            Some("vtt")
        );
        assert_eq!(mixed.resolve_target_for_file(Path::new("f.bin")), None);

        let dir = std::env::temp_dir().join(format!(
            "konvert_mixed_e2e_{}_{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let srt = dir.join("sub.srt");
        let unknown = dir.join("unknown.xyz");
        std::fs::write(&srt, "1\n00:00:00,000 --> 00:00:01,000\nHi\n").unwrap();
        std::fs::write(&unknown, b"unknown").unwrap();

        let opts = ConvertOptions {
            target: "mixed".to_string(),
            quality: None,
            image_lossless: false,
            video_lossless: false,
            jobs: 1,
            gif_duration: 15.0,
            gif_fps: 15,
            max_pages: 200,
            crf: None,
            preset: None,
            bitrate: None,
            dpi: None,
            custom_output_dir: Some(dir.clone()),
            hwaccel: None,
            force: false,
            backup: false,
            naming: converter::NamingMode::Replace,
            delete_original: false,
            skip_same_ext: false,
            skip_if_larger: false,
        };
        let notifier = Notifier::new(false);
        run_mixed_or_filtered_conversion(&[srt, unknown], &opts, &mixed, false, &notifier).unwrap();
        assert!(dir.join("sub.vtt").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
