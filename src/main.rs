use std::fs;
use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::Parser;

use konvert::batch_queue;
use konvert::cli::{self, Cli};
use konvert::config::{self, Config};
use konvert::converter::{self, ConvertOptions};
use konvert::desktop;
use konvert::dispatcher::{
    MixedTargets, handle_desktop_integrations, run_batch_conversion, run_dry_run, run_merge_pdf,
    run_mixed_or_filtered_conversion, run_single_conversion, run_stdin_conversion,
};
use konvert::doctor;
use konvert::gui::{launch_gui_with_args, launch_settings_gui};
use konvert::i18n::{self, t};
use konvert::logger;
use konvert::notification::Notifier;
use konvert::process::{
    PidLockGuard, list_active_konvert_pids, pause_file_path_for, pause_process, resume_process,
    terminate_process,
};
use konvert::update::check_for_updates;
use konvert::watch;

fn main() -> Result<()> {
    let cli = Cli::parse();

    if let Some(shell) = cli.completions {
        use clap::CommandFactory;
        let mut cmd = cli::Cli::command();
        clap_complete::generate(shell, &mut cmd, "konvert", &mut std::io::stdout());
        return Ok(());
    }

    logger::init(cli.verbose);
    let is_readonly_invocation = cli.cancel
        || cli.pause
        || cli.resume
        || cli.doctor
        || cli.check_deps
        || cli.settings
        || cli.dump_config_json
        || cli.config_get.is_some()
        || cli.list_profiles
        || cli.check_update
        || cli.dry_run
        || cli.integration_status_json
        || cli.batch_list
        || cli.batch_list_json
        || cli.batch_remove;
    let config = if is_readonly_invocation {
        Config::load_readonly()
    } else {
        Config::load()
    };
    let chosen_lang = cli.lang.as_deref().or(config.general.language.as_deref());
    i18n::init(chosen_lang);

    let notifier = Notifier::new(config.general.notification_enabled && !cli.no_notify);

    if try_handle_management_commands(&cli, &config, &notifier, None, None)? {
        return Ok(());
    }

    if cli.files.is_empty() && cli.watch.is_none() {
        // Launch the Settings UI when invoked with no arguments in a desktop session.
        let has_display = std::env::var("WAYLAND_DISPLAY")
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
            || std::env::var("DISPLAY")
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false);

        if has_display {
            launch_settings_gui()
                .map_err(|e| anyhow::anyhow!("{}: {:#}", i18n::t("err_launch_settings"), e))?;
            return Ok(());
        }

        bail!("{}", i18n::t("err_no_files_specified"));
    }

    let output_policy = resolve_output_policy(&cli, &config)?;
    let naming = output_policy.naming;

    let custom_output_dir = cli
        .output_dir
        .clone()
        .or_else(|| config.general.output_directory.as_ref().map(PathBuf::from));

    // 1. Merge multiple images into a single PDF
    if cli.merge_pdf {
        let files = if cli.recursive {
            converter::expand_files_recursive(&cli.files, None)
        } else {
            cli.files.clone()
        };
        if files.is_empty() {
            bail!("{}", i18n::t("err_no_merge_files"));
        }

        return run_merge_pdf(
            &files,
            custom_output_dir.as_deref(),
            cli.dry_run,
            output_policy,
            &notifier,
        );
    }

    let (mixed_targets, image_target_jxl_lossless) = build_mixed_targets(&cli);

    // Resolve the target format
    let (target, target_jxl_lossless) = if let Some(r) = &cli.resize {
        (format!("resize_{}", r), false)
    } else if let Some(ts) = &cli.target_size {
        // NO substring matching: "18mb" must mean 18 MB, not 8 MB.
        (format!("target_{}", ts.trim().to_lowercase()), false)
    } else if cli.strip_metadata {
        ("strip-metadata".to_string(), false)
    } else if cli.extract_frames {
        ("frames".to_string(), false)
    } else if let Some(deg) = &cli.rotate {
        (format!("rotate-{}", deg), false)
    } else if let Some(axis) = &cli.flip {
        (format!("flip-{}", axis), false)
    } else if cli.split_pdf {
        ("split-pdf".to_string(), false)
    } else if let Some(spec) = &cli.pdf_pages {
        (format!("pdf-pages:{}", spec.trim()), false)
    } else if cli.decode_qr {
        ("decode-qr".to_string(), false)
    } else if mixed_targets.any_set() {
        ("mixed".to_string(), false)
    } else {
        match &cli.target {
            Some(t) => {
                let normalized = t.trim().trim_start_matches('.').to_lowercase();
                if normalized == "jxl_lossless" {
                    ("jxl".to_string(), true)
                } else {
                    (normalized, false)
                }
            }
            None => {
                bail!("{}", i18n::t("err_specify_target"));
            }
        }
    };

    let target_action = if mixed_targets.any_set() {
        None
    } else {
        converter::TargetAction::parse(&target).ok()
    };
    let is_stdin = cli.files.len() == 1 && cli.files[0].as_os_str() == "-";
    let files: Vec<PathBuf> = if cli.watch.is_some() {
        Vec::new()
    } else if is_stdin {
        vec![PathBuf::from("-")]
    } else if cli.recursive {
        converter::expand_files_recursive(&cli.files, target_action.as_ref())
    } else {
        cli.files.clone()
    };

    if cli.watch.is_none() && files.is_empty() {
        bail!("{}", i18n::t("err_no_input_files"));
    }

    let total_count = files.len();
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let jobs = cli
        .jobs
        .filter(|count| *count > 0)
        .unwrap_or_else(|| cores.min(4))
        .min(total_count.max(1));
    converter::set_job_count(jobs);

    let opts = build_convert_options(
        &cli,
        &config,
        target.clone(),
        naming,
        custom_output_dir,
        jobs,
        image_target_jxl_lossless || target_jxl_lossless,
    );

    if let Some(ref watch_dir) = cli.watch {
        if mixed_targets.any_set() {
            bail!("{}", i18n::t("err_watch_mixed_flags"));
        }
        return watch::run_watch_loop(
            watch_dir,
            cli.watch_interval.unwrap_or(1500),
            &opts,
            &notifier,
        );
    }

    if is_stdin {
        return run_stdin_conversion(&opts, cli.dry_run, cli.output_dir.as_deref());
    }

    if mixed_targets.any_set() || cli.ignore_unsupported {
        let _pid_guard = if !cli.dry_run {
            Some(PidLockGuard::acquire())
        } else {
            None
        };
        return run_mixed_or_filtered_conversion(
            &files,
            &opts,
            &mixed_targets,
            cli.dry_run,
            &notifier,
        );
    }

    if cli.dry_run {
        return run_dry_run(&files, &opts, cli.force);
    }

    let _pid_guard = PidLockGuard::acquire();

    let orig_total_bytes: u64 = files
        .iter()
        .map(|f| f.metadata().map(|m| m.len()).unwrap_or(0))
        .sum();

    let target_display = if target == "compress" {
        t("action_compress").to_string()
    } else if matches!(target.as_str(), "discord" | "discord_20mb" | "discord_8mb") {
        format!("Discord ({})", config.general.discord_target_size)
    } else if target == "email_25mb" {
        t("action_email_25mb").to_string()
    } else if target == "web_opt" {
        t("action_web_opt").to_string()
    } else if target.starts_with("resize_") {
        format!(
            "{} ({})",
            t("action_resize"),
            target.trim_start_matches("resize_")
        )
    } else if let Some(raw_size) = target.strip_prefix("target_") {
        format!("{} ({})", t("action_target_size"), raw_size.to_uppercase())
    } else if target == "strip-metadata" {
        t("action_strip_metadata").to_string()
    } else if target == "split-pdf" {
        "Split PDF".to_string()
    } else if let Some(spec) = target.strip_prefix("pdf-pages:") {
        format!("PDF Pages ({})", spec)
    } else if target == "decode-qr" {
        "Decode QR".to_string()
    } else if let Some(deg) = target.strip_prefix("rotate-") {
        format!("Rotate {}°", deg)
    } else if let Some(axis) = target.strip_prefix("flip-") {
        format!("Flip ({})", axis)
    } else if target == "normalize" || target == "normalize-audio" {
        "Normalize Audio (EBU R128)".to_string()
    } else if target == "remove-audio" || target == "mute" {
        "Mute Video".to_string()
    } else {
        target.to_uppercase()
    };

    if total_count == 1 {
        run_single_conversion(
            &files[0],
            &opts,
            orig_total_bytes,
            &target_display,
            &notifier,
        )
    } else {
        run_batch_conversion(&files, &opts, orig_total_bytes, &target_display, &notifier)
    }
}

fn save_config_for_cli(cfg: &Config, config_path_override: Option<&std::path::Path>) -> Result<()> {
    match config_path_override {
        Some(path) => cfg.save_to_path(path),
        None => cfg.save(),
    }
}

fn sync_menus_for_cli(cfg: &Config, cli: &Cli, skip_menu_sync: bool) {
    if skip_menu_sync {
        return;
    }
    let menu_exec = cli.menu_exec.as_deref();
    let dolphin_opts = desktop::dolphin::DolphinMenuOptions {
        top_level: cfg.context_menu.dolphin_top_level,
        flat_menu: cfg.context_menu.dolphin_flat_menu,
        pinned_actions: cfg.context_menu.pinned_actions.clone(),
    };
    let _ = desktop::detector::sync_installed_menus_with_dolphin_opts(
        &cfg.context_menu.enabled_actions,
        menu_exec,
        cli.menu_dir.clone(),
        &dolphin_opts,
    );
}

fn try_handle_management_commands(
    cli: &Cli,
    config: &Config,
    notifier: &Notifier,
    config_path_override: Option<&std::path::Path>,
    queue_path_override: Option<&std::path::Path>,
) -> Result<bool> {
    let skip_menu_sync = config_path_override.is_some();

    if cli.pause {
        let active = list_active_konvert_pids();
        if active.is_empty() {
            println!("{}", i18n::t("msg_no_active_process"));
            return Ok(true);
        }

        let mut paused_pids = Vec::new();
        for (pid, _) in active {
            if pause_process(pid) {
                if let Some(marker) = pause_file_path_for(pid) {
                    for _ in 0..10 {
                        if marker.exists() {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(15));
                    }
                }
                paused_pids.push(pid);
            }
        }

        if !paused_pids.is_empty() {
            let pid_list: Vec<String> = paused_pids.iter().map(ToString::to_string).collect();
            println!(
                "{} (PID: {}).",
                i18n::t("msg_process_paused"),
                pid_list.join(", ")
            );
        } else {
            println!("{}", i18n::t("err_process_pause_failed"));
        }
        return Ok(true);
    }

    if cli.resume {
        let active = list_active_konvert_pids();
        if active.is_empty() {
            println!("{}", i18n::t("msg_no_active_process"));
            return Ok(true);
        }

        let mut resumed_pids = Vec::new();
        for (pid, _) in active {
            if resume_process(pid) {
                if let Some(marker) = pause_file_path_for(pid) {
                    for _ in 0..10 {
                        if !marker.exists() {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(15));
                    }
                }
                resumed_pids.push(pid);
            }
        }

        if !resumed_pids.is_empty() {
            let pid_list: Vec<String> = resumed_pids.iter().map(ToString::to_string).collect();
            println!(
                "{} (PID: {}).",
                i18n::t("msg_process_resumed"),
                pid_list.join(", ")
            );
        } else {
            println!("{}", i18n::t("err_process_resume_failed"));
        }
        return Ok(true);
    }

    if cli.cancel {
        let active = list_active_konvert_pids();
        if active.is_empty() {
            println!("{}", i18n::t("msg_no_active_process"));
            return Ok(true);
        }

        let mut cancelled_pids = Vec::new();
        for (pid, lock_path) in active {
            let terminated = terminate_process(pid);
            let _ = fs::remove_file(&lock_path);
            if let Some(pause_path) = pause_file_path_for(pid) {
                let _ = fs::remove_file(pause_path);
            }
            if terminated {
                cancelled_pids.push(pid);
            }
        }
        converter::cleanup_recorded_temps();

        if !cancelled_pids.is_empty() {
            let pid_list: Vec<String> = cancelled_pids.iter().map(ToString::to_string).collect();
            println!(
                "{} (PID: {}).",
                i18n::t("msg_process_cancelled"),
                pid_list.join(", ")
            );
            notifier.success("Konvert", i18n::t("notify_process_cancelled_body"));
        } else {
            println!("{}", i18n::t("msg_process_already_finished"));
        }
        return Ok(true);
    }

    if cli.doctor || cli.check_deps {
        let report = doctor::diagnose();
        doctor::print_doctor_report(&report);
        if !report.all_required_installed {
            bail!("{}", t("err_missing_deps"));
        }
        return Ok(true);
    }

    if cli.settings {
        launch_settings_gui()
            .map_err(|e| anyhow::anyhow!("{}: {:#}", i18n::t("err_launch_settings"), e))?;
        return Ok(true);
    }

    if cli.dump_config_json {
        println!("{}", serde_json::to_string(config)?);
        return Ok(true);
    }

    if cli.reset_config {
        let cfg = Config::default();
        save_config_for_cli(&cfg, config_path_override)?;
        sync_menus_for_cli(&cfg, cli, skip_menu_sync);
        println!("{}", i18n::t("msg_config_reset"));
        return Ok(true);
    }

    if let Some(ref key) = cli.config_get {
        if let Some(val) = config.get_key_value(key) {
            println!("{}", val);
            return Ok(true);
        } else {
            bail!("{}: {}", i18n::t("err_unknown_config_key_cli"), key);
        }
    }

    if let Some(ref pair) = cli.config_set {
        let mut parts = pair.splitn(2, '=');
        let key = parts.next().unwrap_or("").trim();
        let val = parts.next().unwrap_or("").trim();
        if key.is_empty() {
            bail!("{}", i18n::t("err_config_set_format"));
        }
        let mut cfg = config.clone();
        cfg.set_key_value(key, val)?;
        save_config_for_cli(&cfg, config_path_override)?;
        println!("{}: {} = {}", i18n::t("msg_config_updated"), key, val);
        if key.starts_with("context_menu.") {
            sync_menus_for_cli(&cfg, cli, skip_menu_sync);
        }
        return Ok(true);
    }

    if let Some(ref json_payload) = cli.save_config_json {
        let content = if json_payload == "-" {
            use std::io::Read;
            let mut buf = String::new();
            std::io::stdin().read_to_string(&mut buf)?;
            buf
        } else {
            json_payload.clone()
        };

        let mut cfg = config.clone();
        cfg.update_from_json(&content)?;
        save_config_for_cli(&cfg, config_path_override)?;
        sync_menus_for_cli(&cfg, cli, skip_menu_sync);
        println!("{}", i18n::t("msg_config_saved_synced"));
        return Ok(true);
    }

    if handle_desktop_integrations(cli, config, notifier)? {
        return Ok(true);
    }

    if cli.integration_status_json {
        let status = desktop::detector::check_integration_status();
        println!("{}", serde_json::to_string(&status)?);
        return Ok(true);
    }

    if cli.batch_add {
        if cli.files.is_empty() {
            bail!("{}", i18n::t("err_no_files_specified"));
        }
        let (added, total) = match queue_path_override {
            Some(q) => (
                batch_queue::add_files_at(q, &cli.files)?,
                batch_queue::list_files_at(q)?.len(),
            ),
            None => (
                batch_queue::add_files(&cli.files)?,
                batch_queue::list_files()?.len(),
            ),
        };
        println!("{}: {} ({})", i18n::t("msg_batch_added"), added, total);
        notifier.success(
            "Konvert Batch Queue",
            &format!("{}: {} ({})", i18n::t("msg_batch_added"), added, total),
        );
        return Ok(true);
    }

    if cli.batch_remove {
        if cli.files.is_empty() {
            bail!("{}", i18n::t("err_no_files_specified"));
        }
        let (removed, remaining) = match queue_path_override {
            Some(q) => (
                batch_queue::remove_files_at(q, &cli.files)?,
                batch_queue::list_files_at(q)?.len(),
            ),
            None => (
                batch_queue::remove_files(&cli.files)?,
                batch_queue::list_files()?.len(),
            ),
        };
        println!(
            "{}: {} ({})",
            i18n::t("msg_batch_removed"),
            removed,
            remaining
        );
        return Ok(true);
    }

    if cli.batch_list {
        let queued = match queue_path_override {
            Some(q) => batch_queue::list_files_at(q)?,
            None => batch_queue::list_files()?,
        };
        if queued.is_empty() {
            println!("{}", i18n::t("msg_batch_empty"));
        } else {
            for p in &queued {
                println!("{}", p.display());
            }
        }
        return Ok(true);
    }

    if cli.batch_list_json {
        let queued = match queue_path_override {
            Some(q) => batch_queue::list_files_at(q)?,
            None => batch_queue::list_files()?,
        };
        let strings: Vec<String> = queued
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        println!("{}", serde_json::to_string(&strings)?);
        return Ok(true);
    }

    if cli.batch_clear {
        match queue_path_override {
            Some(q) => batch_queue::clear_at(q)?,
            None => batch_queue::clear()?,
        }
        println!("{}", i18n::t("msg_batch_cleared"));
        return Ok(true);
    }

    if cli.batch_open {
        let queued = match queue_path_override {
            Some(q) => batch_queue::list_files_at(q)?,
            None => batch_queue::list_files()?,
        };
        let mut gui_args = vec!["--batch".to_string()];
        for p in queued {
            gui_args.push(p.to_string_lossy().into_owned());
        }
        launch_gui_with_args(&gui_args)
            .map_err(|e| anyhow::anyhow!("{}: {:#}", i18n::t("err_launch_settings"), e))?;
        return Ok(true);
    }

    if cli.quick_convert {
        let mut gui_args = vec!["--quick-convert".to_string()];
        for p in &cli.files {
            gui_args.push(p.to_string_lossy().into_owned());
        }
        launch_gui_with_args(&gui_args)
            .map_err(|e| anyhow::anyhow!("{}: {:#}", i18n::t("err_launch_settings"), e))?;
        return Ok(true);
    }

    if cli.check_update {
        check_for_updates()?;
        return Ok(true);
    }

    if cli.list_profiles {
        print!("{}", format_profiles_listing(config));
        return Ok(true);
    }

    if let Some(ref name) = cli.save_profile {
        let profile = config::ProfileConfig {
            quality: cli.quality,
            crf: cli.crf,
            preset: cli.preset.clone(),
            bitrate: cli.bitrate.clone(),
            dpi: cli.dpi,
            lossless: if cli.lossless {
                Some(true)
            } else if cli.no_lossless {
                Some(false)
            } else {
                None
            },
        };
        let validated_name = config::validate_custom_profile(name, &profile)?;
        let mut cfg = config.clone();
        cfg.profiles.insert(validated_name.clone(), profile);
        save_config_for_cli(&cfg, config_path_override)?;
        println!("{}: '{}'", i18n::t("msg_profile_saved"), validated_name);
        return Ok(true);
    }

    Ok(false)
}

fn format_profiles_listing(config: &Config) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let _ = writeln!(out, "Available Conversion Profiles:");
    let _ = writeln!(out, "\n  Built-in:");
    let _ = writeln!(
        out,
        "    web        - quality: 80, crf: 28, preset: fast, bitrate: 128k, dpi: 150, lossless: false"
    );
    let _ = writeln!(
        out,
        "    balanced   - quality: 85, crf: 23, preset: medium, bitrate: 192k, dpi: 300, lossless: false (default)"
    );
    let _ = writeln!(
        out,
        "    archive    - quality: 95, crf: 18, preset: slow, bitrate: 320k, dpi: 600, lossless: false"
    );
    let _ = writeln!(
        out,
        "    lossless   - image/video lossless: true, crf: 0, bitrate: 320k"
    );
    let _ = writeln!(out, "\n  Custom (from config.toml):");
    if config.profiles.is_empty() {
        let _ = writeln!(
            out,
            "    (none saved yet - use --save-profile <name> to create one)"
        );
    } else {
        let mut names: Vec<&String> = config.profiles.keys().collect();
        names.sort();
        for name in names {
            let p = &config.profiles[name];
            let _ = writeln!(
                out,
                "    {:<10} - quality: {:?}, crf: {:?}, preset: {:?}, bitrate: {:?}, dpi: {:?}, lossless: {:?}",
                name, p.quality, p.crf, p.preset, p.bitrate, p.dpi, p.lossless
            );
        }
    }
    out
}

fn resolve_output_policy(cli: &Cli, config: &Config) -> Result<converter::OutputPolicy> {
    let naming =
        converter::NamingMode::parse(cli.naming.as_deref().unwrap_or(&config.general.naming_mode))?;
    Ok(converter::OutputPolicy {
        force: cli.force,
        backup: cli.backup,
        naming,
    })
}

fn build_mixed_targets(cli: &Cli) -> (MixedTargets, bool) {
    let (normalized_image, image_jxl_lossless) = match cli
        .target_image
        .as_deref()
        .map(|s| s.trim().trim_start_matches('.').to_lowercase())
    {
        Some(t) if t == "jxl_lossless" => (Some("jxl".to_string()), true),
        Some(t) if !t.is_empty() => (Some(t), false),
        _ => (None, false),
    };

    let mixed = MixedTargets {
        image: normalized_image,
        video: cli.target_video.clone(),
        audio: cli.target_audio.clone(),
        doc: cli.target_doc.clone(),
        subtitle: cli.target_subtitle.clone(),
        ignore_unsupported: cli.ignore_unsupported,
    };
    (mixed, image_jxl_lossless)
}

fn build_convert_options(
    cli: &Cli,
    config: &Config,
    target: String,
    naming: converter::NamingMode,
    custom_output_dir: Option<PathBuf>,
    jobs: usize,
    jxl_lossless_requested: bool,
) -> ConvertOptions {
    let mut opts = ConvertOptions {
        jobs,
        target,
        quality: cli.quality.or(Some(config.image.quality)),
        image_lossless: if jxl_lossless_requested {
            true
        } else if cli.no_lossless {
            false
        } else {
            cli.lossless || config.image.lossless
        },
        video_lossless: if cli.no_lossless {
            false
        } else {
            cli.lossless || config.video.lossless
        },
        crf: cli.crf.or(Some(config.video.crf)),
        preset: cli.preset.clone().or(Some(config.video.preset.clone())),
        bitrate: cli.bitrate.clone().or(Some(config.audio.bitrate.clone())),
        dpi: cli.dpi.or(Some(config.document.pdf_dpi)),
        gif_duration: cli.gif_duration.unwrap_or(15.0),
        gif_fps: cli.gif_fps.unwrap_or(15),
        max_pages: cli.max_pages.unwrap_or(200),
        custom_output_dir,
        hwaccel: cli.hwaccel.clone().or(Some(config.video.hwaccel.clone())),
        force: cli.force,
        backup: cli.backup,
        naming,
        delete_original: if cli.no_delete_original {
            false
        } else {
            cli.delete_original || config.general.delete_original
        },
        skip_same_ext: if cli.no_skip_same_ext {
            false
        } else {
            cli.skip_same_ext || config.general.skip_same_ext
        },
        skip_if_larger: if cli.no_skip_if_larger {
            false
        } else {
            cli.skip_if_larger || config.general.skip_if_larger
        },
        discord_target_size: config.general.discord_target_size.clone(),
        auto_strip_metadata: if cli.no_auto_strip_metadata {
            false
        } else {
            cli.auto_strip_metadata || config.general.auto_strip_metadata
        },
        larger_convert_policy: config.general.larger_convert_policy.clone(),
        no_notify: cli.no_notify,
    };

    if let Some(profile_name) = cli.profile.as_deref() {
        if let Some(p) = config.get_profile(profile_name) {
            if cli.quality.is_none()
                && let Some(q) = p.quality
            {
                opts.quality = Some(q);
            }
            if cli.crf.is_none()
                && let Some(c) = p.crf
            {
                opts.crf = Some(c);
            }
            if cli.preset.is_none()
                && let Some(ref pr) = p.preset
            {
                opts.preset = Some(pr.clone());
            }
            if cli.bitrate.is_none()
                && let Some(ref b) = p.bitrate
            {
                opts.bitrate = Some(b.clone());
            }
            if cli.dpi.is_none()
                && let Some(d) = p.dpi
            {
                opts.dpi = Some(d);
            }
            if !cli.lossless
                && !cli.no_lossless
                && let Some(l) = p.lossless
            {
                if !jxl_lossless_requested {
                    opts.image_lossless = l;
                }
                opts.video_lossless = l;
            }
        } else {
            eprintln!(
                "{} '{}'. (--list-profiles)",
                i18n::t("warn_unknown_profile"),
                profile_name
            );
        }
    }

    opts
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use konvert::dispatcher::{calculate_savings_pct, calculate_savings_str};

    fn unique_main_test_dir(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "konvert_main_test_{}_{}_{}",
            tag,
            std::process::id(),
            CNT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_calculate_savings_pct() {
        assert_eq!(calculate_savings_pct(100, 20), 80.0);
        assert_eq!(calculate_savings_pct(100, 100), 0.0);
        assert_eq!(calculate_savings_pct(100, 120), -20.0);
        assert_eq!(calculate_savings_pct(0, 50), 0.0);
    }

    #[test]
    fn test_calculate_savings_str() {
        let s = calculate_savings_str(1000, 500);
        assert!(s.contains("-50%"));
    }

    #[test]
    fn test_corrupt_naming_mode_allows_recovery_commands_and_fails_on_convert() {
        let dir = unique_main_test_dir("naming_recovery");
        let cfg_path = dir.join("config.toml");
        let queue_path = dir.join("batch_queue.json");
        let mut corrupt_cfg = Config::default();
        corrupt_cfg.general.naming_mode = "broken_mode".to_string();
        corrupt_cfg.save_to_path(&cfg_path).unwrap();

        let notifier = Notifier::new(false);

        // --doctor does not fail on invalid naming_mode (it may only report missing runtime deps).
        let doctor_cli = Cli::try_parse_from(["konvert", "--doctor"]).unwrap();
        match try_handle_management_commands(
            &doctor_cli,
            &corrupt_cfg,
            &notifier,
            Some(&cfg_path),
            Some(&queue_path),
        ) {
            Ok(handled) => assert!(handled),
            Err(err) => {
                let msg = err.to_string();
                assert!(
                    !msg.contains("naming_mode") && !msg.contains("broken_mode"),
                    "unexpected naming_mode error from --doctor: {msg}"
                );
            }
        }

        // --reset-config succeeds and restores valid naming_mode on disk.
        let reset_cli = Cli::try_parse_from(["konvert", "--reset-config"]).unwrap();
        assert!(
            try_handle_management_commands(
                &reset_cli,
                &corrupt_cfg,
                &notifier,
                Some(&cfg_path),
                Some(&queue_path),
            )
            .unwrap()
        );
        let reloaded = Config::load_readonly_from_path(&cfg_path);
        assert_eq!(reloaded.general.naming_mode, "replace");

        // Conversion path still rejects invalid naming_mode when not overridden by --naming.
        let convert_cli = Cli::try_parse_from(["konvert", "-t", "webp", "a.png"]).unwrap();
        assert!(resolve_output_policy(&convert_cli, &corrupt_cfg).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_batch_remove_handler_removes_files_and_rejects_empty() {
        let dir = unique_main_test_dir("batch_remove");
        let cfg_path = dir.join("config.toml");
        let queue_path = dir.join("batch_queue.json");
        let f1 = dir.join("a.png");
        let f2 = dir.join("b.mp4");
        fs::write(&f1, b"1").unwrap();
        fs::write(&f2, b"2").unwrap();
        batch_queue::add_files_at(&queue_path, &[f1.clone(), f2.clone()]).unwrap();

        let cfg = Config::default();
        let notifier = Notifier::new(false);

        let remove_cli =
            Cli::try_parse_from(["konvert", "--batch-remove", f1.to_str().unwrap()]).unwrap();
        assert!(
            try_handle_management_commands(
                &remove_cli,
                &cfg,
                &notifier,
                Some(&cfg_path),
                Some(&queue_path),
            )
            .unwrap()
        );
        let remaining = batch_queue::list_files_at(&queue_path).unwrap();
        assert_eq!(remaining, vec![fs::canonicalize(&f2).unwrap()]);

        let empty_remove = Cli::try_parse_from(["konvert", "--batch-remove"]).unwrap();
        assert!(
            try_handle_management_commands(
                &empty_remove,
                &cfg,
                &notifier,
                Some(&cfg_path),
                Some(&queue_path),
            )
            .is_err()
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_no_lossless_and_target_image_jxl_lossless_options() {
        let mut cfg = Config::default();
        cfg.image.lossless = true;
        cfg.video.lossless = true;

        // --no-lossless disables config & profile lossless for both image and video.
        let no_lossless_cli = Cli::try_parse_from([
            "konvert",
            "-t",
            "webp",
            "--no-lossless",
            "--profile",
            "lossless",
            "a.png",
        ])
        .unwrap();
        let opts = build_convert_options(
            &no_lossless_cli,
            &cfg,
            "webp".to_string(),
            converter::NamingMode::Replace,
            None,
            1,
            false,
        );
        assert!(!opts.image_lossless);
        assert!(!opts.video_lossless);

        // --target-image jxl_lossless normalizes to jxl and sets image_lossless WITHOUT forcing video_lossless.
        let mut default_cfg = Config::default();
        default_cfg.image.lossless = false;
        default_cfg.video.lossless = false;
        let mixed_cli = Cli::try_parse_from([
            "konvert",
            "--target-image",
            "jxl_lossless",
            "--target-video",
            "mp4",
            "a.png",
            "b.mkv",
        ])
        .unwrap();
        let (mixed, img_jxl_lossless) = build_mixed_targets(&mixed_cli);
        assert_eq!(mixed.image.as_deref(), Some("jxl"));
        assert_eq!(mixed.video.as_deref(), Some("mp4"));
        assert!(img_jxl_lossless);
        let mixed_opts = build_convert_options(
            &mixed_cli,
            &default_cfg,
            "mixed".to_string(),
            converter::NamingMode::Replace,
            None,
            1,
            img_jxl_lossless,
        );
        assert!(mixed_opts.image_lossless);
        assert!(!mixed_opts.video_lossless);

        // Combining --target-image jxl_lossless --no-lossless disables video lossless from config while keeping JXL image lossless.
        let mixed_no_lossless_cli = Cli::try_parse_from([
            "konvert",
            "--target-image",
            "jxl_lossless",
            "--target-video",
            "mp4",
            "--no-lossless",
            "a.png",
            "b.mkv",
        ])
        .unwrap();
        let (_, img_jxl_lossless2) = build_mixed_targets(&mixed_no_lossless_cli);
        let mixed_opts2 = build_convert_options(
            &mixed_no_lossless_cli,
            &cfg,
            "mixed".to_string(),
            converter::NamingMode::Replace,
            None,
            1,
            img_jxl_lossless2,
        );
        assert!(mixed_opts2.image_lossless);
        assert!(!mixed_opts2.video_lossless);
    }

    #[test]
    fn test_format_profiles_listing_shows_lossless_field() {
        let mut cfg = Config::default();
        cfg.profiles.insert(
            "my_arch".to_string(),
            config::ProfileConfig {
                quality: Some(92),
                crf: Some(18),
                preset: Some("slow".to_string()),
                bitrate: Some("320k".to_string()),
                dpi: Some(600),
                lossless: Some(true),
            },
        );
        let listing = format_profiles_listing(&cfg);
        assert!(listing.contains("web"));
        assert!(listing.contains("lossless: false"));
        assert!(listing.contains("my_arch"));
        assert!(listing.contains("lossless: Some(true)"));
    }

    #[test]
    fn test_build_convert_options_v070_fields() {
        let mut cfg = Config::default();
        cfg.general.discord_target_size = "50MB".to_string();
        cfg.general.auto_strip_metadata = true;
        cfg.general.larger_convert_policy = "skip".to_string();

        let cli_default = Cli::try_parse_from(["konvert", "-t", "webp", "a.png"]).unwrap();
        let opts1 = build_convert_options(
            &cli_default,
            &cfg,
            "webp".to_string(),
            converter::NamingMode::Replace,
            None,
            1,
            false,
        );
        assert_eq!(opts1.discord_target_size, "50MB");
        assert!(opts1.auto_strip_metadata);
        assert_eq!(opts1.larger_convert_policy, "skip");

        let cli_no_strip = Cli::try_parse_from([
            "konvert",
            "-t",
            "webp",
            "--no-auto-strip-metadata",
            "--no-notify",
            "a.png",
        ])
        .unwrap();
        let opts2 = build_convert_options(
            &cli_no_strip,
            &cfg,
            "webp".to_string(),
            converter::NamingMode::Replace,
            None,
            1,
            false,
        );
        assert!(!opts2.auto_strip_metadata);
        assert!(opts2.no_notify);

        let cli_force_strip =
            Cli::try_parse_from(["konvert", "-t", "webp", "--auto-strip-metadata", "a.png"])
                .unwrap();
        let opts3 = build_convert_options(
            &cli_force_strip,
            &Config::default(),
            "webp".to_string(),
            converter::NamingMode::Replace,
            None,
            1,
            false,
        );
        assert!(opts3.auto_strip_metadata);
    }
}
