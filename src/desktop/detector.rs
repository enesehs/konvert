use anyhow::Result;
use serde::Serialize;
use std::path::PathBuf;

use super::dolphin::DolphinMenuOptions;

/// Result of installing or uninstalling desktop integrations.
///
/// Individual failures are not swallowed; they are reflected in the CLI exit code
/// and the user-visible report.
pub struct IntegrationReport {
    pub affected: Vec<String>,
    pub failed: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileManager {
    Dolphin,
    Nautilus,
    Nemo,
    Thunar,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileManagerStatus {
    pub id: &'static str,
    pub name: &'static str,
    pub detected: bool,
    pub installed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct IntegrationStatus {
    pub managers: Vec<FileManagerStatus>,
    pub any_missing: bool,
}

fn format_dolphin_detail(
    native_plugin_path: Option<&std::path::Path>,
    has_legacy_system_menus: bool,
    installed: bool,
    detected: bool,
    service_menus_dir: Option<&std::path::Path>,
) -> String {
    if let Some(plugin_path) = native_plugin_path {
        let mut detail = format!(
            "Native KF6 plugin (nested menus) — {}",
            plugin_path.display()
        );
        if has_legacy_system_menus {
            detail.push_str(
                " (Note: legacy /usr/share/kio/servicemenus/konvert_*.desktop also present; remove legacy system .desktop menus to avoid duplicate entries)",
            );
        }
        detail
    } else if installed {
        service_menus_dir
            .map(|p| format!(".desktop ServiceMenu — {}", p.display()))
            .unwrap_or_else(|| "Installed (.desktop ServiceMenu)".to_string())
    } else if detected {
        "Service menus not installed".to_string()
    } else {
        "Not detected".to_string()
    }
}

fn format_nautilus_detail(
    python_ext_path: Option<&std::path::Path>,
    scripts_dir_path: Option<&std::path::Path>,
    nautilus_py_available: bool,
    detected: bool,
) -> String {
    match (python_ext_path, scripts_dir_path) {
        (Some(py_path), Some(scripts_path)) => {
            let mut detail = format!(
                "nautilus-python extension — {} (legacy scripts also present at {})",
                py_path.display(),
                scripts_path.display()
            );
            if !nautilus_py_available {
                detail.push_str(" (Note: libnautilus-python.so not detected)");
            }
            detail
        }
        (Some(py_path), None) => {
            if nautilus_py_available {
                format!("nautilus-python extension — {}", py_path.display())
            } else {
                format!(
                    "nautilus-python extension — {} (Note: libnautilus-python.so not detected)",
                    py_path.display()
                )
            }
        }
        (None, Some(scripts_path)) => {
            format!("Nautilus scripts fallback — {}", scripts_path.display())
        }
        (None, None) if detected => {
            if nautilus_py_available {
                "Not installed (nautilus-python available)".to_string()
            } else {
                "Not installed (scripts fallback)".to_string()
            }
        }
        (None, None) => "Not detected".to_string(),
    }
}

pub fn check_integration_status() -> IntegrationStatus {
    let dolphin_detected = crate::deps::command_exists("dolphin");
    let dolphin_native_path = super::dolphin::find_dolphin_native_plugin_path();
    let dolphin_user_menus = super::dolphin::has_user_service_menu_files();
    let dolphin_system_menus = super::dolphin::has_system_service_menu_files();
    let dolphin_installed =
        dolphin_native_path.is_some() || dolphin_user_menus || dolphin_system_menus;
    let dolphin_service_dir = if dolphin_user_menus {
        super::dolphin::get_service_menus_dir().ok()
    } else if dolphin_system_menus {
        Some(PathBuf::from(super::dolphin::SYSTEM_SERVICE_MENUS_DIR))
    } else {
        super::dolphin::get_service_menus_dir().ok()
    };
    let dolphin_detail = format_dolphin_detail(
        dolphin_native_path.as_deref(),
        dolphin_system_menus,
        dolphin_installed,
        dolphin_detected,
        dolphin_service_dir.as_deref(),
    );

    let nautilus_detected = crate::deps::command_exists("nautilus");
    let nautilus_py_ext = super::nautilus::installed_nautilus_python_extension_path();
    let nautilus_scripts_dir = super::nautilus::installed_nautilus_scripts_dir_path();
    let nautilus_installed = nautilus_py_ext.is_some() || nautilus_scripts_dir.is_some();
    let nautilus_py = super::nautilus::is_nautilus_python_available();
    let nautilus_detail = format_nautilus_detail(
        nautilus_py_ext.as_deref(),
        nautilus_scripts_dir.as_deref(),
        nautilus_py,
        nautilus_detected,
    );

    let nemo_detected = crate::deps::command_exists("nemo");
    let nemo_installed = super::nemo::is_nemo_installed();
    let nemo_detail = if nemo_installed {
        super::nemo::get_nemo_actions_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "Installed".to_string())
    } else if nemo_detected {
        "Nemo actions not installed".to_string()
    } else {
        "Not detected".to_string()
    };

    let thunar_detected = crate::deps::command_exists("thunar");
    let thunar_installed = super::thunar::is_thunar_installed();
    let thunar_detail = if thunar_installed {
        super::thunar::get_thunar_uca_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "Installed".to_string())
    } else if thunar_detected {
        "Thunar UCA actions not installed".to_string()
    } else {
        "Not detected".to_string()
    };

    let managers = vec![
        FileManagerStatus {
            id: "dolphin",
            name: "KDE Dolphin",
            detected: dolphin_detected,
            installed: dolphin_installed,
            detail: dolphin_detail,
        },
        FileManagerStatus {
            id: "nautilus",
            name: "GNOME Nautilus",
            detected: nautilus_detected,
            installed: nautilus_installed,
            detail: nautilus_detail,
        },
        FileManagerStatus {
            id: "nemo",
            name: "Cinnamon Nemo",
            detected: nemo_detected,
            installed: nemo_installed,
            detail: nemo_detail,
        },
        FileManagerStatus {
            id: "thunar",
            name: "XFCE Thunar",
            detected: thunar_detected,
            installed: thunar_installed,
            detail: thunar_detail,
        },
    ];

    let any_missing = managers.iter().any(|m| m.detected && !m.installed);
    IntegrationStatus {
        managers,
        any_missing,
    }
}

pub fn detect_installed_file_managers() -> Vec<FileManager> {
    let mut found = Vec::new();
    if crate::deps::command_exists("dolphin") {
        found.push(FileManager::Dolphin);
    }
    if crate::deps::command_exists("nautilus") {
        found.push(FileManager::Nautilus);
    }
    if crate::deps::command_exists("nemo") {
        found.push(FileManager::Nemo);
    }
    if crate::deps::command_exists("thunar") {
        found.push(FileManager::Thunar);
    }
    found
}

pub fn detect_installed_integrations() -> Vec<FileManager> {
    let mut installed = Vec::new();
    if super::dolphin::is_dolphin_installed() {
        installed.push(FileManager::Dolphin);
    }
    if super::nautilus::is_nautilus_installed() {
        installed.push(FileManager::Nautilus);
    }
    if super::nemo::is_nemo_installed() {
        installed.push(FileManager::Nemo);
    }
    if super::thunar::is_thunar_installed() {
        installed.push(FileManager::Thunar);
    }
    installed
}

pub fn sync_installed_menus(
    enabled_actions: &[String],
    menu_exec: Option<&str>,
    menu_dir: Option<PathBuf>,
) -> Result<Vec<PathBuf>> {
    let cfg = crate::config::Config::load();
    let dolphin_opts = DolphinMenuOptions::from_config(&cfg);
    sync_installed_menus_with_dolphin_opts(enabled_actions, menu_exec, menu_dir, &dolphin_opts)
}

pub fn sync_installed_menus_with_dolphin_opts(
    enabled_actions: &[String],
    menu_exec: Option<&str>,
    menu_dir: Option<PathBuf>,
    dolphin_opts: &DolphinMenuOptions,
) -> Result<Vec<PathBuf>> {
    if let Some(dir) = menu_dir {
        let p = super::dolphin::install_dolphin_service_with_menu_options(
            enabled_actions,
            dolphin_opts,
            menu_exec,
            Some(dir),
        )?;
        return Ok(vec![p]);
    }

    let targets = detect_installed_integrations();
    sync_installed_menus_for_targets(&targets, enabled_actions, menu_exec, dolphin_opts)
}

fn sync_installed_menus_for_targets(
    targets: &[FileManager],
    enabled_actions: &[String],
    menu_exec: Option<&str>,
    dolphin_opts: &DolphinMenuOptions,
) -> Result<Vec<PathBuf>> {
    if targets.is_empty() {
        return Ok(Vec::new());
    }

    let mut synced = Vec::new();
    let mut first_err: Option<anyhow::Error> = None;

    for &fm in targets {
        let res = match fm {
            FileManager::Dolphin => super::dolphin::install_dolphin_service_with_menu_options(
                enabled_actions,
                dolphin_opts,
                menu_exec,
                None,
            ),
            FileManager::Nautilus => {
                super::nautilus::install_nautilus_scripts_with_actions(enabled_actions, menu_exec)
            }
            FileManager::Nemo => {
                super::nemo::install_nemo_actions_with_actions(enabled_actions, menu_exec, None)
            }
            FileManager::Thunar => {
                super::thunar::install_thunar_actions_with_actions(enabled_actions, menu_exec)
            }
        };
        match res {
            Ok(p) => synced.push(p),
            Err(e) if first_err.is_none() => first_err = Some(e),
            Err(_) => {}
        }
    }

    if synced.is_empty()
        && let Some(err) = first_err
    {
        return Err(err);
    }
    Ok(synced)
}

pub fn install_all() -> IntegrationReport {
    let cfg = crate::config::Config::load();
    let dolphin_opts = DolphinMenuOptions::from_config(&cfg);
    install_all_with_dolphin_opts(&cfg.context_menu.enabled_actions, &dolphin_opts)
}

pub fn install_all_with_config(enabled_actions: &[String]) -> IntegrationReport {
    install_all_with_dolphin_opts(enabled_actions, &DolphinMenuOptions::default())
}

pub fn install_all_with_dolphin_opts(
    enabled_actions: &[String],
    dolphin_opts: &DolphinMenuOptions,
) -> IntegrationReport {
    let mut report = IntegrationReport {
        affected: Vec::new(),
        failed: Vec::new(),
    };

    let mut managers = detect_installed_file_managers();
    if managers.is_empty() {
        managers.push(FileManager::Dolphin);
    }

    for fm in managers {
        match fm {
            FileManager::Dolphin => {
                match super::dolphin::install_dolphin_service_with_menu_options(
                    enabled_actions,
                    dolphin_opts,
                    None,
                    None,
                ) {
                    Ok(p) => report
                        .affected
                        .push(format!("KDE Dolphin ({})", p.display())),
                    Err(e) => report
                        .failed
                        .push(("KDE Dolphin".to_string(), format!("{:#}", e))),
                }
            }
            FileManager::Nautilus => {
                match super::nautilus::install_nautilus_scripts_with_actions(enabled_actions, None)
                {
                    Ok(p) => report
                        .affected
                        .push(format!("GNOME Nautilus ({})", p.display())),
                    Err(e) => report
                        .failed
                        .push(("GNOME Nautilus".to_string(), format!("{:#}", e))),
                }
            }
            FileManager::Nemo => {
                match super::nemo::install_nemo_actions_with_actions(enabled_actions, None, None) {
                    Ok(p) => report
                        .affected
                        .push(format!("Cinnamon Nemo ({})", p.display())),
                    Err(e) => report
                        .failed
                        .push(("Cinnamon Nemo".to_string(), format!("{:#}", e))),
                }
            }
            FileManager::Thunar => {
                match super::thunar::install_thunar_actions_with_actions(enabled_actions, None) {
                    Ok(p) => report
                        .affected
                        .push(format!("XFCE Thunar ({})", p.display())),
                    Err(e) => report
                        .failed
                        .push(("XFCE Thunar".to_string(), format!("{:#}", e))),
                }
            }
        }
    }

    match super::entry::install_desktop_entry(None) {
        Ok(p) => report
            .affected
            .push(format!("Desktop shortcut ({})", p.display())),
        Err(e) => report
            .failed
            .push(("Desktop shortcut".to_string(), format!("{:#}", e))),
    }

    report
}

pub fn uninstall_all() -> IntegrationReport {
    let mut report = IntegrationReport {
        affected: Vec::new(),
        failed: Vec::new(),
    };

    match super::dolphin::uninstall_dolphin_service() {
        Ok(true) => report.affected.push("KDE Dolphin".to_string()),
        Ok(false) => {}
        Err(e) => report
            .failed
            .push(("KDE Dolphin".to_string(), format!("{:#}", e))),
    }

    match super::nautilus::uninstall_nautilus_scripts() {
        Ok(true) => report.affected.push("GNOME Nautilus".to_string()),
        Ok(false) => {}
        Err(e) => report
            .failed
            .push(("GNOME Nautilus".to_string(), format!("{:#}", e))),
    }

    match super::nemo::uninstall_nemo_actions() {
        Ok(true) => report.affected.push("Cinnamon Nemo".to_string()),
        Ok(false) => {}
        Err(e) => report
            .failed
            .push(("Cinnamon Nemo".to_string(), format!("{:#}", e))),
    }

    match super::thunar::uninstall_thunar_actions() {
        Ok(true) => report.affected.push("XFCE Thunar".to_string()),
        Ok(false) => {}
        Err(e) => report
            .failed
            .push(("XFCE Thunar".to_string(), format!("{:#}", e))),
    }

    match super::entry::uninstall_desktop_entry() {
        Ok(true) => report.affected.push("Desktop shortcut".to_string()),
        Ok(false) => {}
        Err(e) => report
            .failed
            .push(("Desktop shortcut".to_string(), format!("{:#}", e))),
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_check_integration_status_returns_all_four_managers() {
        let status = check_integration_status();
        let ids: Vec<&str> = status.managers.iter().map(|m| m.id).collect();
        assert_eq!(ids, vec!["dolphin", "nautilus", "nemo", "thunar"]);
        assert_eq!(
            status.any_missing,
            status.managers.iter().any(|m| m.detected && !m.installed)
        );
        let serialized = serde_json::to_value(&status).unwrap();
        assert!(serialized["managers"].is_array());
        assert!(serialized["any_missing"].is_boolean());
    }

    #[test]
    fn test_sync_installed_menus_with_dolphin_opts_uses_custom_dir() {
        let temp_dir =
            std::env::temp_dir().join(format!("konvert_test_detector_sync_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_dir);

        let enabled = vec!["to_webp".to_string()];
        let opts = DolphinMenuOptions {
            top_level: false,
            flat_menu: true,
            pinned_actions: vec!["to_webp".to_string()],
        };
        let synced = sync_installed_menus_with_dolphin_opts(
            &enabled,
            Some("/usr/bin/konvert"),
            Some(temp_dir.clone()),
            &opts,
        )
        .unwrap();

        assert_eq!(synced, vec![temp_dir.clone()]);
        let photos = std::fs::read_to_string(temp_dir.join("konvert_photos.desktop")).unwrap();
        assert!(!photos.contains("X-KDE-Submenu="));
        assert!(temp_dir.join("konvert_pinned_photos.desktop").exists());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_format_dolphin_detail_native_plugin_and_legacy_warning() {
        let plugin = std::path::Path::new(
            "/usr/lib/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
        );
        let clean = format_dolphin_detail(Some(plugin), false, true, true, None);
        assert_eq!(
            clean,
            "Native KF6 plugin (nested menus) — /usr/lib/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so"
        );

        let with_legacy = format_dolphin_detail(Some(plugin), true, true, true, None);
        assert!(with_legacy.starts_with("Native KF6 plugin (nested menus) — "));
        assert!(with_legacy.contains("/usr/share/kio/servicemenus"));
        assert!(with_legacy.contains("duplicate"));

        let fallback = format_dolphin_detail(
            None,
            false,
            true,
            true,
            Some(std::path::Path::new(
                "/home/alice/.local/share/kio/servicemenus",
            )),
        );
        assert!(fallback.contains(".desktop ServiceMenu"));
        assert!(fallback.contains("/home/alice/.local/share/kio/servicemenus"));

        assert_eq!(
            format_dolphin_detail(None, false, false, true, None),
            "Service menus not installed"
        );
        assert_eq!(
            format_dolphin_detail(None, false, false, false, None),
            "Not detected"
        );

        let system_menus = format_dolphin_detail(
            None,
            true,
            true,
            true,
            Some(std::path::Path::new(
                super::super::dolphin::SYSTEM_SERVICE_MENUS_DIR,
            )),
        );
        assert!(system_menus.contains(".desktop ServiceMenu"));
        assert!(system_menus.contains("/usr/share/kio/servicemenus"));
    }

    #[test]
    fn test_format_nautilus_detail_inspects_real_artifacts() {
        let py_ext = std::path::Path::new(
            "/home/alice/.local/share/nautilus-python/extensions/konvert_nautilus.py",
        );
        let scripts_dir = std::path::Path::new("/home/alice/.local/share/nautilus/scripts/Konvert");

        // Scripts installed even though nautilus-python became available later
        let scripts_only = format_nautilus_detail(None, Some(scripts_dir), true, true);
        assert!(scripts_only.starts_with("Nautilus scripts fallback"));
        assert!(scripts_only.contains("scripts/Konvert"));

        // Python extension installed and nautilus-python available
        let py_only = format_nautilus_detail(Some(py_ext), None, true, true);
        assert!(py_only.starts_with("nautilus-python extension"));
        assert!(py_only.contains("konvert_nautilus.py"));
        assert!(!py_only.contains("not detected"));

        // Python extension installed without detected libnautilus-python.so
        let py_without_so = format_nautilus_detail(Some(py_ext), None, false, true);
        assert!(py_without_so.starts_with("nautilus-python extension"));
        assert!(py_without_so.contains("libnautilus-python.so not detected"));

        // Both present
        let both = format_nautilus_detail(Some(py_ext), Some(scripts_dir), true, true);
        assert!(both.contains("konvert_nautilus.py"));
        assert!(both.contains("scripts/Konvert"));

        // Not installed
        assert_eq!(
            format_nautilus_detail(None, None, true, true),
            "Not installed (nautilus-python available)"
        );
        assert_eq!(
            format_nautilus_detail(None, None, false, true),
            "Not installed (scripts fallback)"
        );
        assert_eq!(
            format_nautilus_detail(None, None, false, false),
            "Not detected"
        );
    }

    #[test]
    fn test_sync_installed_menus_skips_when_nothing_installed() {
        let enabled = vec!["to_webp".to_string()];
        let opts = DolphinMenuOptions::default();
        let synced =
            sync_installed_menus_for_targets(&[], &enabled, Some("/usr/bin/konvert"), &opts)
                .unwrap();
        assert!(
            synced.is_empty(),
            "sync_installed_menus must not reinstall menus when no integrations are installed"
        );

        let mut cfg = crate::config::Config::default();
        cfg.context_menu.dolphin_top_level = false;
        cfg.context_menu.dolphin_flat_menu = true;
        cfg.context_menu.pinned_actions = vec!["to_webp".to_string()];
        let from_cfg = DolphinMenuOptions::from_config(&cfg);
        assert!(!from_cfg.top_level);
        assert!(from_cfg.flat_menu);
        assert_eq!(from_cfg.pinned_actions, vec!["to_webp".to_string()]);
    }
}
