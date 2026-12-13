#![allow(dead_code)]

use directories::BaseDirs;
use std::path::Path;

pub mod detector;
pub mod dolphin;
pub mod entry;
pub mod nautilus;
pub mod nemo;
pub mod thunar;

const DEFAULT_FLATPAK_ID: &str = "io.github.enesehs.konvert";

/// Parses `name=` from `[Application]` in `/.flatpak-info` content.
fn parse_flatpak_info_app_id(content: &str) -> Option<String> {
    let mut in_application = false;
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_application = &line[1..line.len() - 1] == "Application";
            continue;
        }
        if in_application
            && let Some((key, val)) = line.split_once('=')
            && key.trim() == "name"
        {
            let id = val.trim();
            if !id.is_empty() {
                return Some(id.to_string());
            }
        }
    }
    None
}

fn resolve_exec_command_with(
    bin_name: &str,
    appimage: Option<&str>,
    flatpak_id: Option<&str>,
    flatpak_info_exists: bool,
    flatpak_info_content: Option<&str>,
    current_exe: Option<&Path>,
    home_dir: Option<&Path>,
) -> Vec<String> {
    if let Some(appimage_path) = appimage.map(str::trim).filter(|s| !s.is_empty()) {
        if bin_name == "konvert-settings" {
            return vec![appimage_path.to_string(), "--settings".to_string()];
        }
        return vec![appimage_path.to_string()];
    }

    let resolved_flatpak_id = flatpak_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            if flatpak_info_exists {
                flatpak_info_content
                    .and_then(parse_flatpak_info_app_id)
                    .or_else(|| Some(DEFAULT_FLATPAK_ID.to_string()))
            } else {
                None
            }
        });
    if let Some(id) = resolved_flatpak_id {
        return vec![
            "flatpak".to_string(),
            "run".to_string(),
            format!("--command={bin_name}"),
            id,
        ];
    }

    if let Some(candidate) = current_exe
        .map(|exe| exe.with_file_name(bin_name))
        .filter(|p| p.is_file())
    {
        return vec![candidate.to_string_lossy().into_owned()];
    }

    if let Some(local_bin) = home_dir
        .map(|home| home.join(".local").join("bin").join(bin_name))
        .filter(|p| p.is_file())
    {
        return vec![local_bin.to_string_lossy().into_owned()];
    }

    vec![bin_name.to_string()]
}

/// Resolves the command argv used by desktop integrations for `bin_name`
/// (`"konvert"` or `"konvert-settings"`), handling AppImage, Flatpak, and
/// standard installations.
pub fn resolve_exec_command(bin_name: &str) -> Vec<String> {
    let appimage = std::env::var("APPIMAGE").ok();
    let flatpak_id = std::env::var("FLATPAK_ID").ok();
    let flatpak_info_path = Path::new("/.flatpak-info");
    let flatpak_info_exists = flatpak_info_path.is_file();
    let flatpak_info_content = if flatpak_info_exists {
        std::fs::read_to_string(flatpak_info_path).ok()
    } else {
        None
    };
    let current_exe = std::env::current_exe().ok();
    let base_dirs = BaseDirs::new();
    let home_dir = base_dirs.as_ref().map(|b| b.home_dir());

    resolve_exec_command_with(
        bin_name,
        appimage.as_deref(),
        flatpak_id.as_deref(),
        flatpak_info_exists,
        flatpak_info_content.as_deref(),
        current_exe.as_deref(),
        home_dir,
    )
}

/// Quotes and escapes a single `Exec=` token using Desktop Entry two-layer
/// escaping (keyfile string escaping + `Exec` double-quote escaping) and
/// `%%` escaping for literal `%` signs.
pub fn quote_desktop_exec(arg: &str) -> String {
    let needs_quoting = arg.is_empty()
        || arg.chars().any(|c| {
            c.is_whitespace()
                || matches!(
                    c,
                    '\\' | '"'
                        | '\''
                        | '>'
                        | '<'
                        | '~'
                        | '|'
                        | '&'
                        | ';'
                        | '$'
                        | '*'
                        | '?'
                        | '#'
                        | '('
                        | ')'
                        | '`'
                )
        });
    if !needs_quoting {
        return arg.replace('%', "%%");
    }

    let mut quoted = String::with_capacity(arg.len() + 6);
    quoted.push('"');
    for ch in arg.chars() {
        match ch {
            '"' => quoted.push_str("\\\\\""),
            '`' => quoted.push_str("\\\\`"),
            '$' => quoted.push_str("\\\\$"),
            '\\' => quoted.push_str("\\\\\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(ch),
        }
    }
    quoted.push('"');
    quoted
}

/// Formats a resolved command argv for a Desktop Entry `Exec=` value.
pub fn join_desktop_exec(parts: &[String]) -> String {
    parts
        .iter()
        .map(|part| quote_desktop_exec(part))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_resolve_exec_command_appimage() {
        assert_eq!(
            resolve_exec_command_with(
                "konvert",
                Some("/opt/My Apps/Konvert.AppImage"),
                None,
                false,
                None,
                None,
                None,
            ),
            vec!["/opt/My Apps/Konvert.AppImage"]
        );
        assert_eq!(
            resolve_exec_command_with(
                "konvert-settings",
                Some("/opt/My Apps/Konvert.AppImage"),
                None,
                false,
                None,
                None,
                None,
            ),
            vec!["/opt/My Apps/Konvert.AppImage", "--settings"]
        );
        // Empty APPIMAGE env var should fall through
        assert_eq!(
            resolve_exec_command_with("konvert", Some("   "), None, false, None, None, None),
            vec!["konvert"]
        );
    }

    #[test]
    fn test_resolve_exec_command_flatpak() {
        assert_eq!(
            resolve_exec_command_with(
                "konvert",
                None,
                Some("io.github.enesehs.konvert"),
                false,
                None,
                None,
                None,
            ),
            vec![
                "flatpak",
                "run",
                "--command=konvert",
                "io.github.enesehs.konvert"
            ]
        );
        let flatpak_info = "[Application]\nname=io.github.enesehs.konvert.Devel\nruntime=org.kde.Platform/x86_64/6.8\n";
        assert_eq!(
            resolve_exec_command_with(
                "konvert-settings",
                None,
                None,
                true,
                Some(flatpak_info),
                None,
                None,
            ),
            vec![
                "flatpak",
                "run",
                "--command=konvert-settings",
                "io.github.enesehs.konvert.Devel"
            ]
        );
        // Fallback ID if /.flatpak-info has no Application/name
        assert_eq!(
            resolve_exec_command_with("konvert", None, None, true, Some("[Instance]"), None, None),
            vec![
                "flatpak",
                "run",
                "--command=konvert",
                "io.github.enesehs.konvert"
            ]
        );
    }

    #[test]
    fn test_resolve_exec_command_standard_install() {
        let base =
            std::env::temp_dir().join(format!("konvert_test_resolve_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let exe_dir = base.join("usr/bin");
        let home_dir = base.join("home");
        let local_bin_dir = home_dir.join(".local/bin");
        fs::create_dir_all(&exe_dir).unwrap();
        fs::create_dir_all(&local_bin_dir).unwrap();

        let current_exe = exe_dir.join("konvert");
        let sibling_settings = exe_dir.join("konvert-settings");
        let local_settings = local_bin_dir.join("konvert-settings");
        fs::write(&current_exe, b"").unwrap();
        fs::write(&local_settings, b"").unwrap();

        // Sibling missing -> falls back to ~/.local/bin/konvert-settings
        assert_eq!(
            resolve_exec_command_with(
                "konvert-settings",
                None,
                None,
                false,
                None,
                Some(&current_exe),
                Some(&home_dir),
            ),
            vec![local_settings.to_string_lossy().into_owned()]
        );

        // Sibling present -> prefers current_exe().with_file_name(bin_name)
        fs::write(&sibling_settings, b"").unwrap();
        assert_eq!(
            resolve_exec_command_with(
                "konvert-settings",
                None,
                None,
                false,
                None,
                Some(&current_exe),
                Some(&home_dir),
            ),
            vec![sibling_settings.to_string_lossy().into_owned()]
        );

        // Neither present -> bare bin_name fallback
        assert_eq!(
            resolve_exec_command_with(
                "konvert-missing",
                None,
                None,
                false,
                None,
                Some(&current_exe),
                Some(&home_dir),
            ),
            vec!["konvert-missing"]
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn test_quote_desktop_exec_two_layer_escaping() {
        assert_eq!(quote_desktop_exec("/usr/bin/konvert"), "/usr/bin/konvert");
        assert_eq!(
            quote_desktop_exec("/opt/100%/konvert"),
            "/opt/100%%/konvert"
        );
        assert_eq!(
            quote_desktop_exec("/opt/My Apps/konvert$1"),
            "\"/opt/My Apps/konvert\\\\$1\""
        );
        assert_eq!(
            quote_desktop_exec("/opt/a\\b/\"c\"/`d`/100%"),
            "\"/opt/a\\\\\\\\b/\\\\\"c\\\\\"/\\\\`d\\\\`/100%%\""
        );
        assert_eq!(quote_desktop_exec(""), "\"\"");
        assert_eq!(
            join_desktop_exec(&[
                "flatpak".to_string(),
                "run".to_string(),
                "--command=konvert".to_string(),
                "io.github.enesehs.konvert".to_string(),
            ]),
            "flatpak run --command=konvert io.github.enesehs.konvert"
        );
    }
}
