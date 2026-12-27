use anyhow::Result;
use std::path::PathBuf;

use crate::converter::{self, ConvertOptions};
use crate::history::{self, HistoryEntry, add_history_entry, format_bytes};
use crate::notification::{JobProgressUpdate, Notifier};
use crate::process::remove_pid_lock;

use super::{
    calculate_savings_pct, calculate_savings_str, compute_converted_orig_bytes,
    format_action_headline, format_eta, notify_batch_outcome, print_skipped_items,
    resolve_larger_candidates,
};

/// Runs batch conversion using a Rayon thread pool, emitting live progress and ETA updates.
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
    let mut batch_result =
        converter::convert_batch_for_dispatch(files, opts, true, |curr, total, file, percent| {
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

    if !batch_result.larger_candidates.is_empty() {
        let candidates = std::mem::take(&mut batch_result.larger_candidates);
        let resolved = resolve_larger_candidates(candidates, opts.no_notify);
        for (inp, out) in resolved.kept {
            batch_result.succeeded_inputs.push(inp);
            batch_result.succeeded.push(out);
        }
        for (inp, reason) in resolved.skipped {
            batch_result.skipped.push(inp.clone());
            batch_result.skipped_details.push((inp, reason));
        }
    }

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
            "{}: {} {}, {} {}, {} {}. {}",
            crate::i18n::t("msg_batch_finished"),
            success_count,
            crate::i18n::t("label_succeeded"),
            skipped_count,
            crate::i18n::t("label_skipped"),
            fail_count,
            crate::i18n::t("label_failed"),
            savings_str
        );
    } else {
        println!(
            "{}: {} {}, {} {}. {}",
            crate::i18n::t("msg_batch_finished"),
            success_count,
            crate::i18n::t("label_succeeded"),
            fail_count,
            crate::i18n::t("label_failed"),
            savings_str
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
        error: history::format_failures(&batch_result.failed),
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
