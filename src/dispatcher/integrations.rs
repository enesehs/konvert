use crate::cli::Cli;
use crate::config::Config;
use crate::desktop;
use crate::i18n::t;
use crate::notification::Notifier;
use anyhow::{Result, bail};

/// Handles desktop file manager context menu integration commands (Dolphin, Nemo, Nautilus, Thunar).
pub fn handle_desktop_integrations(
    cli: &Cli,
    config: &Config,
    notifier: &Notifier,
) -> Result<bool> {
    if cli.sync_menu {
        let menu_exec = cli.menu_exec.as_deref();
        let dolphin_opts = desktop::dolphin::DolphinMenuOptions {
            top_level: config.context_menu.dolphin_top_level,
            flat_menu: config.context_menu.dolphin_flat_menu,
            pinned_actions: config.context_menu.pinned_actions.clone(),
        };
        let synced = desktop::detector::sync_installed_menus_with_dolphin_opts(
            &config.context_menu.enabled_actions,
            menu_exec,
            cli.menu_dir.clone(),
            &dolphin_opts,
        )
        .map_err(|e| anyhow::anyhow!("{}: {:#}", t("err_menu_sync_failed"), e))?;
        for path in &synced {
            println!("{}: {}", t("msg_menu_synced"), path.display());
        }
        return Ok(true);
    }

    if cli.install_all {
        let dolphin_opts = desktop::dolphin::DolphinMenuOptions {
            top_level: config.context_menu.dolphin_top_level,
            flat_menu: config.context_menu.dolphin_flat_menu,
            pinned_actions: config.context_menu.pinned_actions.clone(),
        };
        let report = desktop::detector::install_all_with_dolphin_opts(
            &config.context_menu.enabled_actions,
            &dolphin_opts,
        );
        for item in &report.affected {
            println!("{}: {}", t("msg_installed_item"), item);
        }
        for (name, err) in &report.failed {
            eprintln!("{} ({}): {}", t("err_install_failed"), name, err);
        }
        if report.affected.is_empty() {
            notifier.error(t("notify_failed"), t("err_no_integrations_installed"));
            bail!(
                "{} ({})",
                t("err_no_integrations_installed"),
                report.failed.len()
            );
        }
        if report.failed.is_empty() {
            notifier.success(
                t("notify_integ_title"),
                &format!("{}: {}", t("msg_installed_item"), report.affected.len()),
            );
        } else {
            notifier.error(
                t("notify_failed"),
                &format!(
                    "{}: {}, {}: {}",
                    t("msg_installed_item"),
                    report.affected.len(),
                    t("label_failed"),
                    report.failed.len()
                ),
            );
        }
        return Ok(true);
    }

    if cli.install_dolphin {
        let dolphin_opts = desktop::dolphin::DolphinMenuOptions {
            top_level: config.context_menu.dolphin_top_level,
            flat_menu: config.context_menu.dolphin_flat_menu,
            pinned_actions: config.context_menu.pinned_actions.clone(),
        };
        let path = desktop::dolphin::install_dolphin_service_with_menu_options(
            &config.context_menu.enabled_actions,
            &dolphin_opts,
            cli.menu_exec.as_deref(),
            cli.menu_dir.clone(),
        )
        .map_err(|e| anyhow::anyhow!("{}: {:#}", t("err_install_failed"), e))?;
        println!("{}: {}", t("msg_dolphin_installed"), path.display());
        notifier.success(t("notify_integ_title"), t("msg_dolphin_installed"));
        return Ok(true);
    }

    if cli.uninstall_dolphin {
        let ok = desktop::dolphin::uninstall_dolphin_service()
            .map_err(|e| anyhow::anyhow!("{}: {:#}", t("err_remove_failed"), e))?;
        if ok {
            println!("{}", t("msg_dolphin_removed"));
            notifier.success(t("notify_integ_title"), t("msg_dolphin_removed"));
        } else {
            println!("{}", t("msg_dolphin_not_found"));
        }
        return Ok(true);
    }

    if cli.install_nemo {
        let path = desktop::nemo::install_nemo_actions_with_options(
            cli.menu_exec.as_deref(),
            cli.menu_dir.clone(),
        )
        .map_err(|e| anyhow::anyhow!("{}: {:#}", t("err_install_failed"), e))?;
        println!("{}: {}", t("msg_nemo_installed"), path.display());
        notifier.success(t("notify_integ_title"), t("msg_nemo_installed"));
        return Ok(true);
    }

    if cli.uninstall_nemo {
        let ok = desktop::nemo::uninstall_nemo_actions_with_options(cli.menu_dir.clone())
            .map_err(|e| anyhow::anyhow!("{}: {:#}", t("err_remove_failed"), e))?;
        if ok {
            println!("{}", t("msg_nemo_removed"));
            notifier.success(t("notify_integ_title"), t("msg_nemo_removed"));
        } else {
            println!("{}", t("msg_nemo_not_found"));
        }
        return Ok(true);
    }

    if cli.uninstall_all {
        let report = desktop::detector::uninstall_all();
        for item in &report.affected {
            println!("{}: {}", t("msg_removed_item"), item);
        }
        for (name, err) in &report.failed {
            eprintln!("{} ({}): {}", t("err_remove_failed"), name, err);
        }
        if report.affected.is_empty() && !report.failed.is_empty() {
            notifier.error(t("notify_failed"), t("err_no_integrations_removed"));
            bail!(
                "{} ({} {})",
                t("err_no_integrations_removed"),
                report.failed.len(),
                t("label_failed")
            );
        }
        if report.affected.is_empty() {
            println!("{}", t("msg_none_installed"));
        } else {
            notifier.success(
                t("notify_integ_title"),
                &format!("{}: {}", t("msg_removed_item"), report.affected.len()),
            );
        }
        return Ok(true);
    }

    Ok(false)
}
