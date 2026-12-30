use anyhow::{Result, bail};
use std::fs;

use crate::batch_queue;
use crate::cli::Cli;
use crate::config::{self, Config};
use crate::converter;
use crate::desktop;
use crate::dispatcher::handle_desktop_integrations;
use crate::doctor;
use crate::gui::{launch_gui_with_args, launch_settings_gui};
use crate::i18n::{self, t};
use crate::notification::Notifier;
use crate::process::{
    list_active_konvert_pids, pause_file_path_for, pause_process, resume_process, terminate_process,
};
use crate::update::check_for_updates;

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

pub fn try_handle_management_commands(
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

pub fn format_profiles_listing(config: &Config) -> String {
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
