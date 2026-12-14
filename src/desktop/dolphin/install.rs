use anyhow::{Context, Result};
use directories::BaseDirs;
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::super::{join_desktop_exec, resolve_exec_command};
use super::actions::{ALL_ACTIONS, ActionDef};
use super::menu::{
    CATEGORIES, DolphinMenuOptions, build_grouped_actions, build_header, format_batch_add_action,
    format_desktop_action, format_open_settings_action, format_quick_convert_action,
};

static STAGING_COUNTER: AtomicUsize = AtomicUsize::new(0);

const DOLPHIN_PLUGIN_FILENAME: &str = "konvertfileitemaction.so";

pub(super) const SYSTEM_DOLPHIN_PLUGIN_PATHS: &[&str] = &[
    "/usr/lib/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
    "/usr/lib64/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
    "/usr/lib/x86_64-linux-gnu/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
    "/usr/lib/aarch64-linux-gnu/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
    "/usr/local/lib/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
    "/usr/local/lib64/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
    "/usr/local/lib/x86_64-linux-gnu/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
    "/usr/local/lib/aarch64-linux-gnu/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
];

pub(crate) const SYSTEM_SERVICE_MENUS_DIR: &str = "/usr/share/kio/servicemenus";

fn is_konvert_desktop_file(name: &str) -> bool {
    (name.starts_with("konvert_") || name.starts_with("konvert-") || name == "konvert.desktop")
        && name.ends_with(".desktop")
}

fn user_dolphin_plugin_candidates() -> Vec<(PathBuf, PathBuf)> {
    let Some(base_dirs) = BaseDirs::new() else {
        return Vec::new();
    };
    let home = base_dirs.home_dir();
    ["lib", "lib64"]
        .into_iter()
        .map(|lib_dir| {
            let plugin_root = home
                .join(".local")
                .join(lib_dir)
                .join("qt6")
                .join("plugins");
            let plugin_so = plugin_root
                .join("kf6")
                .join("kfileitemaction")
                .join(DOLPHIN_PLUGIN_FILENAME);
            (plugin_root, plugin_so)
        })
        .collect()
}

pub(crate) fn is_plugin_dir_in_qt_plugin_path(plugin_dir: &Path, qt_plugin_path: &str) -> bool {
    let canonical_target = fs::canonicalize(plugin_dir).ok();
    for entry in qt_plugin_path.split(':') {
        if entry.is_empty() {
            continue;
        }
        let candidate = Path::new(entry);
        if candidate == plugin_dir {
            return true;
        }
        if let (Some(target), Ok(cand_canon)) = (&canonical_target, fs::canonicalize(candidate))
            && cand_canon == *target
        {
            return true;
        }
    }
    false
}

pub(super) fn resolve_dolphin_native_plugin_path(
    system_paths: &[&Path],
    user_candidates: &[(PathBuf, PathBuf)],
    qt_plugin_path: Option<&str>,
) -> Option<PathBuf> {
    for candidate in system_paths {
        if candidate.is_file() {
            return Some((*candidate).to_path_buf());
        }
    }

    let qt_path = qt_plugin_path?;
    for (plugin_root, plugin_so) in user_candidates {
        if plugin_so.is_file() && is_plugin_dir_in_qt_plugin_path(plugin_root, qt_path) {
            return Some(plugin_so.clone());
        }
    }

    None
}

/// Returns the active native KDE Plasma 6 Dolphin KF6 plugin path if installed and loadable by Qt6.
///
/// System plugin directories are always considered active when present. User-local plugin paths
/// (`~/.local/lib{,64}/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so`) are only
/// considered active when `QT_PLUGIN_PATH` includes their parent `.../qt6/plugins` directory.
pub fn find_dolphin_native_plugin_path() -> Option<PathBuf> {
    let sys_paths: Vec<&Path> = SYSTEM_DOLPHIN_PLUGIN_PATHS.iter().map(Path::new).collect();
    let user_candidates = user_dolphin_plugin_candidates();
    let qt_plugin_path = std::env::var("QT_PLUGIN_PATH").ok();
    resolve_dolphin_native_plugin_path(&sys_paths, &user_candidates, qt_plugin_path.as_deref())
}

pub fn is_dolphin_native_plugin_active() -> bool {
    find_dolphin_native_plugin_path().is_some()
}

pub(crate) fn find_inactive_user_dolphin_plugin_path() -> Option<PathBuf> {
    if is_dolphin_native_plugin_active() {
        return None;
    }
    user_dolphin_plugin_candidates()
        .into_iter()
        .map(|(_, plugin_so)| plugin_so)
        .find(|plugin_so| plugin_so.is_file())
}

pub(crate) fn has_konvert_desktop_files_in_dir(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        let name = e.file_name();
        let s = name.to_string_lossy();
        is_konvert_desktop_file(&s)
    })
}

pub(crate) fn has_legacy_system_service_menus() -> bool {
    has_konvert_desktop_files_in_dir(Path::new(SYSTEM_SERVICE_MENUS_DIR))
}

pub(crate) fn has_system_service_menu_files() -> bool {
    has_legacy_system_service_menus()
}

pub(super) fn remove_konvert_desktop_files_in_dir(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let mut removed = false;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if is_konvert_desktop_file(&s) && fs::remove_file(entry.path()).is_ok() {
            removed = true;
        }
    }
    removed
}

pub fn get_service_menus_dir() -> Result<PathBuf> {
    let base_dirs = BaseDirs::new().context(crate::i18n::t("err_home_dir_not_found"))?;
    let path = base_dirs.data_local_dir().join("kio").join("servicemenus");
    Ok(path)
}

pub(crate) fn has_user_service_menu_files() -> bool {
    get_service_menus_dir()
        .ok()
        .is_some_and(|dir| has_konvert_desktop_files_in_dir(&dir))
}

pub fn is_dolphin_installed() -> bool {
    is_dolphin_native_plugin_active()
        || has_user_service_menu_files()
        || has_system_service_menu_files()
}

fn write_staged_file(staging_dir: &Path, file_name: &str, content: &str) -> Result<()> {
    let path = staging_dir.join(file_name);
    fs::write(&path, content)?;
    if let Ok(mut perms) = fs::metadata(&path).map(|m| m.permissions()) {
        perms.set_mode(0o755);
        let _ = fs::set_permissions(&path, perms);
    }
    Ok(())
}

pub fn install_dolphin_service(custom_exec: Option<&str>) -> Result<PathBuf> {
    let cfg = crate::config::Config::load();
    let menu_opts = DolphinMenuOptions::from_config(&cfg);
    install_dolphin_service_with_menu_options(
        &cfg.context_menu.enabled_actions,
        &menu_opts,
        custom_exec,
        None,
    )
}

pub fn install_dolphin_service_with_actions(
    enabled_action_ids: &[String],
    custom_exec: Option<&str>,
) -> Result<PathBuf> {
    install_dolphin_service_with_options(enabled_action_ids, custom_exec, None)
}

pub fn install_dolphin_service_with_options(
    enabled_action_ids: &[String],
    custom_exec: Option<&str>,
    custom_dir: Option<PathBuf>,
) -> Result<PathBuf> {
    install_dolphin_service_with_menu_options(
        enabled_action_ids,
        &DolphinMenuOptions::default(),
        custom_exec,
        custom_dir,
    )
}

pub fn install_dolphin_service_with_menu_options(
    enabled_action_ids: &[String],
    menu_opts: &DolphinMenuOptions,
    custom_exec: Option<&str>,
    custom_dir: Option<PathBuf>,
) -> Result<PathBuf> {
    if custom_dir.is_none()
        && let Some(plugin_path) = find_dolphin_native_plugin_path()
    {
        if let Ok(service_dir) = get_service_menus_dir()
            && service_dir.exists()
        {
            let _ = remove_konvert_desktop_files_in_dir(&service_dir);
        }
        return Ok(plugin_path);
    }

    let dir = match custom_dir {
        Some(d) => d,
        None => get_service_menus_dir()?,
    };
    fs::create_dir_all(&dir)?;

    let exec_parts = match custom_exec {
        Some(e) => vec![e.to_string()],
        None => resolve_exec_command("konvert"),
    };
    let quoted_exec = join_desktop_exec(&exec_parts);

    let seq = STAGING_COUNTER.fetch_add(1, Ordering::Relaxed);
    let staging_dir = dir.join(format!(".konvert_staging_{}_{}", std::process::id(), seq));
    if staging_dir.exists() {
        let _ = fs::remove_dir_all(&staging_dir);
    }
    fs::create_dir_all(&staging_dir)?;

    let result = (|| -> Result<HashSet<String>> {
        let mut generated_files = HashSet::new();
        let submenu = if menu_opts.flat_menu {
            None
        } else {
            Some("Konvert")
        };

        for cat in CATEGORIES {
            let active_actions: Vec<&ActionDef> = ALL_ACTIONS
                .iter()
                .filter(|act| {
                    act.category == cat.key && enabled_action_ids.iter().any(|id| id == act.id)
                })
                .collect();

            if active_actions.is_empty() {
                continue;
            }

            let single_url_actions: Vec<&ActionDef> = active_actions
                .iter()
                .copied()
                .filter(|a| a.min_urls.is_none())
                .collect();
            let multi_url_actions: Vec<&ActionDef> = active_actions
                .iter()
                .copied()
                .filter(|a| a.min_urls.is_some())
                .collect();

            if !single_url_actions.is_empty() {
                let (group_segments, ordered_actions) = build_grouped_actions(&single_url_actions);
                let mut action_parts = vec!["00_quickConvert;01_batchAdd".to_string()];
                action_parts.extend(group_segments);
                action_parts.push("99_openSettings".to_string());
                let actions_line = format!("{};", action_parts.join(";_SEPARATOR_;"));

                let mut content = build_header(
                    cat.mime_types,
                    &actions_line,
                    submenu,
                    menu_opts.top_level,
                    None,
                );
                content.push_str(&format_quick_convert_action(&quoted_exec));
                content.push_str(&format_batch_add_action(&quoted_exec));
                for act in ordered_actions {
                    content.push_str(&format_desktop_action(act, &quoted_exec));
                }
                content.push_str(&format_open_settings_action(&quoted_exec));

                write_staged_file(&staging_dir, cat.file_name, &content)?;
                generated_files.insert(cat.file_name.to_string());
            }

            if !multi_url_actions.is_empty() {
                let min_urls = multi_url_actions
                    .iter()
                    .filter_map(|a| a.min_urls)
                    .max()
                    .unwrap_or(2);
                let (group_segments, ordered_actions) = build_grouped_actions(&multi_url_actions);
                let actions_line = format!("{};", group_segments.join(";_SEPARATOR_;"));

                let mut content = build_header(
                    cat.mime_types,
                    &actions_line,
                    submenu,
                    menu_opts.top_level,
                    Some(min_urls),
                );
                for act in ordered_actions {
                    content.push_str(&format_desktop_action(act, &quoted_exec));
                }

                let multi_file_name = format!("konvert_{}_multi.desktop", cat.key);
                write_staged_file(&staging_dir, &multi_file_name, &content)?;
                generated_files.insert(multi_file_name);
            }

            if !menu_opts.pinned_actions.is_empty() {
                let pinned: Vec<&ActionDef> = active_actions
                    .iter()
                    .copied()
                    .filter(|a| menu_opts.pinned_actions.iter().any(|p| p == a.id))
                    .collect();

                let pinned_single: Vec<&ActionDef> = pinned
                    .iter()
                    .copied()
                    .filter(|a| a.min_urls.is_none())
                    .collect();
                if !pinned_single.is_empty() {
                    let (group_segments, ordered_pinned) = build_grouped_actions(&pinned_single);
                    let actions_line = format!("{};", group_segments.join(";_SEPARATOR_;"));
                    let mut content = build_header(cat.mime_types, &actions_line, None, true, None);
                    for act in ordered_pinned {
                        content.push_str(&format_desktop_action(act, &quoted_exec));
                    }

                    let pinned_file_name = format!("konvert_pinned_{}.desktop", cat.key);
                    write_staged_file(&staging_dir, &pinned_file_name, &content)?;
                    generated_files.insert(pinned_file_name);
                }

                let pinned_multi: Vec<&ActionDef> = pinned
                    .iter()
                    .copied()
                    .filter(|a| a.min_urls.is_some())
                    .collect();
                if !pinned_multi.is_empty() {
                    let min_urls = pinned_multi
                        .iter()
                        .filter_map(|a| a.min_urls)
                        .max()
                        .unwrap_or(2);
                    let (group_segments, ordered_pinned) = build_grouped_actions(&pinned_multi);
                    let actions_line = format!("{};", group_segments.join(";_SEPARATOR_;"));
                    let mut content =
                        build_header(cat.mime_types, &actions_line, None, true, Some(min_urls));
                    for act in ordered_pinned {
                        content.push_str(&format_desktop_action(act, &quoted_exec));
                    }

                    let pinned_multi_file_name =
                        format!("konvert_pinned_{}_multi.desktop", cat.key);
                    write_staged_file(&staging_dir, &pinned_multi_file_name, &content)?;
                    generated_files.insert(pinned_multi_file_name);
                }
            }
        }

        // Mixed multi-media selection menu (#4)
        let all_mimes: String = CATEGORIES.iter().map(|c| c.mime_types).collect();
        let mixed_submenu = if menu_opts.flat_menu {
            None
        } else {
            Some("Konvert (Batch)")
        };
        let mut mixed_content = build_header(
            &all_mimes,
            "00_quickConvert;01_batchAdd;",
            mixed_submenu,
            menu_opts.top_level,
            Some(2),
        );
        mixed_content.push_str(&format_quick_convert_action(&quoted_exec));
        mixed_content.push_str(&format_batch_add_action(&quoted_exec));
        write_staged_file(&staging_dir, "konvert_mixed.desktop", &mixed_content)?;
        generated_files.insert("konvert_mixed.desktop".to_string());

        Ok(generated_files)
    })();

    let generated_files = match result {
        Ok(files) => files,
        Err(e) => {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(e);
        }
    };

    // Move staged files into target dir atomically
    for fname in &generated_files {
        let src = staging_dir.join(fname);
        let dst = dir.join(fname);
        fs::rename(&src, &dst)?;
    }

    // Remove stale konvert*.desktop files (including konvert_pinned_*.desktop & legacy)
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if is_konvert_desktop_file(&s) && !generated_files.contains(s.as_ref()) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    let _ = fs::remove_dir_all(&staging_dir);

    Ok(dir)
}

pub fn uninstall_dolphin_service() -> Result<bool> {
    let mut removed = false;

    let dir = get_service_menus_dir()?;
    if dir.exists() && remove_konvert_desktop_files_in_dir(&dir) {
        removed = true;
    }

    for (_, plugin_so) in user_dolphin_plugin_candidates() {
        if (plugin_so.exists() || fs::symlink_metadata(&plugin_so).is_ok())
            && fs::remove_file(&plugin_so).is_ok()
        {
            removed = true;
        }
    }

    Ok(removed)
}
