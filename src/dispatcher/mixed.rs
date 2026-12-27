use anyhow::{Result, bail};
use std::path::{Path, PathBuf};

use crate::converter::{self, ConvertOptions};
use crate::history::{self, HistoryEntry, add_history_entry, format_bytes};
use crate::i18n::t;
use crate::notification::{JobProgressUpdate, Notifier};
use crate::process::remove_pid_lock;

use super::{
    calculate_savings_pct, calculate_savings_str, format_action_headline, format_eta,
    notify_batch_outcome, print_skipped_items, resolve_larger_candidates,
};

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
            bail!("{} ({})", t("err_dry_run_failed"), unsupported_errors.len());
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
            error: None,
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
        NeedsLargerDecision(converter::LargerConvertCandidate, u64),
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
                        converter::convert_single_for_dispatch(file, per_opts, true, |_, _| {});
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
                        Ok(converter::DispatchConvertOutcome::Converted(out)) => {
                            MixedItem::Succeeded(out, *orig_bytes)
                        }
                        Ok(converter::DispatchConvertOutcome::Skipped(_, reason)) => {
                            MixedItem::Skipped(file.clone(), reason)
                        }
                        Ok(converter::DispatchConvertOutcome::NeedsLargerDecision(cand)) => {
                            MixedItem::NeedsLargerDecision(cand, *orig_bytes)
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
    let mut larger_items: Vec<(converter::LargerConvertCandidate, u64)> = Vec::new();
    let mut failed_items = unsupported_errors;
    let mut any_cancelled = crate::process::is_job_cancelled();

    for r in results {
        match r {
            MixedItem::Succeeded(out, orig_bytes) => {
                converted_orig_bytes += orig_bytes;
                succeeded_out.push(out);
            }
            MixedItem::Skipped(inp, reason) => skipped_items.push((inp, reason)),
            MixedItem::NeedsLargerDecision(cand, orig_bytes) => {
                larger_items.push((cand, orig_bytes));
            }
            MixedItem::Failed(inp, err) => failed_items.push((inp, err)),
            MixedItem::Cancelled => any_cancelled = true,
        }
    }

    if !larger_items.is_empty() {
        let mut orig_by_input: std::collections::HashMap<PathBuf, u64> =
            std::collections::HashMap::new();
        let mut cands = Vec::with_capacity(larger_items.len());
        for (cand, ob) in larger_items {
            orig_by_input.insert(cand.input_path.clone(), ob);
            cands.push(cand);
        }
        let resolved = resolve_larger_candidates(cands, base_opts.no_notify);
        for (inp, out) in resolved.kept {
            converted_orig_bytes += orig_by_input.get(&inp).copied().unwrap_or(0);
            succeeded_out.push(out);
        }
        skipped_items.extend(resolved.skipped);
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
        "{}: {} {}, {} {}, {} {}. {}",
        t("msg_batch_finished"),
        success_count,
        t("label_succeeded"),
        skipped_count,
        t("label_skipped"),
        fail_count,
        t("label_failed"),
        savings_str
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
        error: history::format_failures(&failed_items),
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
