use anyhow::{Result, bail};
use std::path::{Path, PathBuf};

use crate::converter::{self, ConvertOptions};
use crate::history::{self, HistoryEntry, add_history_entry, format_bytes};
use crate::i18n::t;
use crate::notification::{JobProgressUpdate, Notifier};
use crate::process::{PidLockGuard, remove_pid_lock};

use super::{
    WorkerProgressMsg, calculate_savings_pct, calculate_savings_str, format_action_headline,
    resolve_larger_candidates, wait_for_worker_with_progress,
};

/// Merges multiple image or PDF files into a single PDF document.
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

    let _pid_guard = PidLockGuard::acquire();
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
                error: None,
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
                error: None,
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
                error: Some(msg),
            });
            bail!("{}", t("err_pdf_merge_failed"));
        }
    }
}

/// Prints the conversion plan and collision status in dry-run mode.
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
                    match converter::next_free_path(&predicted, |p| {
                        planned_outputs.contains(p) || (!force && p.exists())
                    }) {
                        Ok(p) => p,
                        Err(err) => {
                            println!("  {:2}. {} -> [Error: {}]", i + 1, file.display(), err);
                            errors += 1;
                            continue;
                        }
                    }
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
        bail!("{} ({})", t("err_dry_run_failed"), errors);
    }
    Ok(())
}

/// Executes the single-file conversion flow, emits live D-Bus progress, and records history.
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
        let res = converter::convert_single_for_dispatch(
            &target_file,
            &convert_opts,
            true,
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

    let resolved_res = match convert_res {
        Ok(converter::DispatchConvertOutcome::Converted(output)) => {
            Ok(converter::ConvertOutcome::Converted(output))
        }
        Ok(converter::DispatchConvertOutcome::Skipped(p, r)) => {
            Ok(converter::ConvertOutcome::Skipped(p, r))
        }
        Ok(converter::DispatchConvertOutcome::NeedsLargerDecision(candidate)) => {
            let resolved = resolve_larger_candidates(vec![candidate], opts.no_notify);
            if let Some((_, output)) = resolved.kept.into_iter().next() {
                Ok(converter::ConvertOutcome::Converted(output))
            } else if let Some((p, r)) = resolved.skipped.into_iter().next() {
                Ok(converter::ConvertOutcome::Skipped(p, r))
            } else {
                unreachable!()
            }
        }
        Err(e) => Err(e),
    };

    match resolved_res {
        Ok(converter::ConvertOutcome::Converted(output)) => {
            remove_pid_lock();
            if matches!(
                converter::TargetAction::parse(&opts.target),
                Ok(converter::TargetAction::DecodeQr)
            ) {
                notifier.finish_progress(
                    &mut progress_handle,
                    t("msg_qr_decoded_title"),
                    &format!("{}\n{}", file_name, t("msg_qr_decoded_body")),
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
                    error: None,
                });
                return Ok(());
            }

            let out_bytes = history::path_size_bytes(&output);
            let savings_str = calculate_savings_str(orig_total_bytes, out_bytes);
            let out_name = output
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("output");

            let msg = format!(
                "{}:\n{}\n{}",
                t("msg_converted_heading"),
                output.display(),
                savings_str
            );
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
                error: None,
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
                        t("notify_skipped_larger"),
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
                    println!(
                        "{}: {}",
                        t("msg_skipped_unsupported"),
                        skipped_path.display()
                    );
                    notifier.finish_progress(
                        &mut progress_handle,
                        t("notify_skipped_unsupported"),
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
                error: None,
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
                error: None,
            });
            bail!("{}", cancel_msg);
        }
        Err(err) => {
            remove_pid_lock();
            let msg = format!("Failed to convert {}:\n{:#}", file.display(), err);
            eprintln!("{}", msg);
            notifier.error_progress(
                &mut progress_handle,
                t("notify_failed"),
                &format!("{}\n{:#}", file_name, err),
            );

            let _ = add_history_entry(HistoryEntry {
                timestamp: history::current_timestamp(),
                target: opts.target.clone(),
                file_count: 1,
                original_size_bytes: orig_total_bytes,
                output_size_bytes: 0,
                savings_percent: 0.0,
                status: "Failed".into(),
                output_path: None,
                error: Some(msg),
            });
            bail!("{}: {:#}", t("err_conversion_failed"), err);
        }
    }
}
