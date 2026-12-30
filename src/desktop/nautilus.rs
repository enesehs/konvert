use anyhow::{Context, Result};
use directories::BaseDirs;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::resolve_exec_command;
use crate::desktop::dolphin::{ALL_ACTIONS, ActionDef, MenuGroup};

const NAUTILUS_PYTHON_PATHS: &[&str] = &[
    "/usr/lib/nautilus/extensions-4/libnautilus-python.so",
    "/usr/lib64/nautilus/extensions-4/libnautilus-python.so",
    "/usr/lib/x86_64-linux-gnu/nautilus/extensions-4/libnautilus-python.so",
    "/usr/lib/aarch64-linux-gnu/nautilus/extensions-4/libnautilus-python.so",
    "/usr/local/lib/nautilus/extensions-4/libnautilus-python.so",
    "/usr/local/lib64/nautilus/extensions-4/libnautilus-python.so",
];

pub fn is_nautilus_python_available() -> bool {
    NAUTILUS_PYTHON_PATHS.iter().any(|p| Path::new(p).is_file())
}

pub fn get_nautilus_scripts_dir() -> Result<PathBuf> {
    let base_dirs = BaseDirs::new().context(crate::i18n::t("err_home_dir_not_found"))?;
    Ok(base_dirs
        .data_local_dir()
        .join("nautilus")
        .join("scripts")
        .join("Konvert"))
}

pub fn get_nautilus_python_dir() -> Result<PathBuf> {
    let base_dirs = BaseDirs::new().context(crate::i18n::t("err_home_dir_not_found"))?;
    Ok(base_dirs
        .data_local_dir()
        .join("nautilus-python")
        .join("extensions"))
}

pub(crate) fn installed_nautilus_python_extension_path() -> Option<PathBuf> {
    get_nautilus_python_dir()
        .ok()
        .map(|p| p.join("konvert_nautilus.py"))
        .filter(|p| p.exists())
}

pub(crate) fn installed_nautilus_scripts_dir_path() -> Option<PathBuf> {
    get_nautilus_scripts_dir().ok().filter(|p| p.exists())
}

pub fn is_nautilus_installed() -> bool {
    installed_nautilus_scripts_dir_path().is_some()
        || installed_nautilus_python_extension_path().is_some()
}

fn shell_single_quote(input: &str) -> String {
    format!("'{}'", input.replace('\'', "'\\''"))
}

fn resolve_exec_parts(custom_exec: Option<&str>) -> Vec<String> {
    match custom_exec {
        Some(e) => vec![e.to_string()],
        None => resolve_exec_command("konvert"),
    }
}

fn category_display_label(category: &str) -> &'static str {
    crate::formats_generated::MediaCategory::from_key(category).map_or(
        "Other",
        crate::formats_generated::MediaCategory::display_label,
    )
}

fn nautilus_script_name(action: &ActionDef) -> String {
    let base = action.name_en.replace('/', "-");
    let same_name_count = ALL_ACTIONS
        .iter()
        .filter(|a| a.group == action.group && a.name_en.replace('/', "-") == base)
        .count();
    if same_name_count <= 1 {
        return base;
    }

    let same_cat_count = ALL_ACTIONS
        .iter()
        .filter(|a| {
            a.group == action.group
                && a.name_en.replace('/', "-") == base
                && a.category == action.category
        })
        .count();
    if same_cat_count <= 1 {
        format!("{} ({})", base, category_display_label(action.category))
    } else {
        format!("{} ({})", base, action.id)
    }
}

const NAUTILUS_SCRIPT_TEMPLATE: &str =
    include_str!("../../integration/gnome/konvert_nautilus_script.sh.in");
const NAUTILUS_PYTHON_TEMPLATE: &str =
    include_str!("../../integration/gnome/konvert_nautilus.py.in");

fn write_shell_script(script_path: &Path, quoted_exec: &str, args: &str) -> Result<()> {
    let content = NAUTILUS_SCRIPT_TEMPLATE
        .replace("@ARGS@", args)
        .replace("@EXEC@", quoted_exec);
    fs::write(script_path, content)?;
    let mut perms = fs::metadata(script_path)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(script_path, perms)?;
    Ok(())
}

pub fn generate_nautilus_python_extension(
    enabled_action_ids: &[String],
    exec_path: &str,
) -> Result<String> {
    generate_nautilus_python_extension_with_cmd(enabled_action_ids, &[exec_path.to_string()])
}

pub fn generate_nautilus_python_extension_with_cmd(
    enabled_action_ids: &[String],
    exec_cmd: &[String],
) -> Result<String> {
    let actions_json_val: Vec<serde_json::Value> = ALL_ACTIONS
        .iter()
        .map(|a| {
            let args: Vec<&str> = a
                .cmd_args
                .trim_end_matches(" %F")
                .split_whitespace()
                .collect();
            serde_json::json!({
                "id": a.id,
                "category": a.category,
                "group": a.group.label(),
                "args": args,
                "min_urls": a.min_urls,
                "names": {
                    "en": a.name_en,
                    "tr": a.name_tr,
                    "de": a.name_de,
                    "fr": a.name_fr,
                    "es": a.name_es,
                    "it": a.name_it,
                    "ru": a.name_ru,
                    "zh": a.name_zh,
                    "ja": a.name_ja,
                }
            })
        })
        .collect();

    let actions_literal = serde_json::to_string(&serde_json::to_string(&actions_json_val)?)?;
    let enabled_literal = serde_json::to_string(&serde_json::to_string(&enabled_action_ids)?)?;
    let exec_cmd_literal = serde_json::to_string(&serde_json::to_string(&exec_cmd)?)?;
    let category_exts_literal =
        serde_json::to_string(crate::formats_generated::NAUTILUS_CATEGORY_EXTENSIONS_JSON)?;
    let redundant_exts_literal =
        serde_json::to_string(crate::formats_generated::NAUTILUS_REDUNDANT_TARGET_EXTS_JSON)?;

    let py = NAUTILUS_PYTHON_TEMPLATE
        .replace("@EXEC_CMD_LITERAL@", &exec_cmd_literal)
        .replace("@ACTIONS_LITERAL@", &actions_literal)
        .replace("@ENABLED_LITERAL@", &enabled_literal)
        .replace("@CATEGORY_EXTS_LITERAL@", &category_exts_literal)
        .replace("@REDUNDANT_EXTS_LITERAL@", &redundant_exts_literal);

    Ok(py)
}

pub fn install_nautilus_python_to_dir(
    dir: &Path,
    enabled_action_ids: &[String],
    custom_exec: Option<&str>,
) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let exec_cmd = resolve_exec_parts(custom_exec);
    let content = generate_nautilus_python_extension_with_cmd(enabled_action_ids, &exec_cmd)?;
    let target = dir.join("konvert_nautilus.py");
    fs::write(&target, content)?;
    if let Ok(mut perms) = fs::metadata(&target).map(|m| m.permissions()) {
        perms.set_mode(0o644);
        let _ = fs::set_permissions(&target, perms);
    }
    Ok(target)
}

pub fn install_nautilus_scripts(custom_exec: Option<&str>) -> Result<PathBuf> {
    let cfg = crate::config::Config::load();
    install_nautilus_scripts_with_actions(&cfg.context_menu.enabled_actions, custom_exec)
}

pub fn install_nautilus_scripts_with_actions(
    enabled_action_ids: &[String],
    custom_exec: Option<&str>,
) -> Result<PathBuf> {
    let py_dir = get_nautilus_python_dir()?;
    let scripts_dir = get_nautilus_scripts_dir()?;
    install_nautilus_with_dirs(
        enabled_action_ids,
        custom_exec,
        is_nautilus_python_available(),
        &py_dir,
        &scripts_dir,
    )
}

fn install_nautilus_with_dirs(
    enabled_action_ids: &[String],
    custom_exec: Option<&str>,
    python_available: bool,
    py_dir: &Path,
    scripts_dir: &Path,
) -> Result<PathBuf> {
    if python_available {
        let installed = install_nautilus_python_to_dir(py_dir, enabled_action_ids, custom_exec)?;
        if scripts_dir.exists() {
            let _ = fs::remove_dir_all(scripts_dir);
        }
        return Ok(installed);
    }

    let stale_py = py_dir.join("konvert_nautilus.py");
    if stale_py.exists() {
        let _ = fs::remove_file(&stale_py);
    }
    install_nautilus_scripts_to_dir(&scripts_dir.to_path_buf(), enabled_action_ids, custom_exec)
}

pub fn install_nautilus_scripts_to_dir(
    dir: &PathBuf,
    enabled_action_ids: &[String],
    custom_exec: Option<&str>,
) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;

    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let _ = fs::remove_dir_all(p);
            } else {
                let _ = fs::remove_file(p);
            }
        }
    }

    let exec_parts = resolve_exec_parts(custom_exec);
    let quoted_exec = exec_parts
        .iter()
        .map(|p| shell_single_quote(p))
        .collect::<Vec<_>>()
        .join(" ");

    // Top-level utility scripts inside Konvert/
    write_shell_script(
        &dir.join("Convert with Options..."),
        &quoted_exec,
        "--quick-convert",
    )?;
    write_shell_script(&dir.join("Add to Batch Queue"), &quoted_exec, "--batch-add")?;

    for group in MenuGroup::ALL {
        let group_actions: Vec<_> = ALL_ACTIONS
            .iter()
            .filter(|a| a.group == *group && enabled_action_ids.iter().any(|id| id == a.id))
            .collect();
        if group_actions.is_empty() {
            continue;
        }
        let group_dir = dir.join(group.label());
        fs::create_dir_all(&group_dir)?;

        for action in group_actions {
            let args = action.cmd_args.trim_end_matches(" %F");
            let safe_name = nautilus_script_name(action);
            let script_path = group_dir.join(safe_name);
            write_shell_script(&script_path, &quoted_exec, args)?;
        }
    }

    Ok(dir.clone())
}

pub fn uninstall_nautilus_scripts() -> Result<bool> {
    let mut removed = false;

    let dir = get_nautilus_scripts_dir()?;
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
        removed = true;
    }

    let py_file = get_nautilus_python_dir()?.join("konvert_nautilus.py");
    if py_file.exists() {
        fs::remove_file(&py_file)?;
        removed = true;
    }

    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_nautilus_scripts_avoid_empty_trailing_arg_and_sync_actions() {
        let dir =
            std::env::temp_dir().join(format!("konvert_nautilus_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("stale_old_script"), b"old").unwrap();
        fs::create_dir_all(dir.join("StaleGroup")).unwrap();

        let actions = vec!["to_webp".to_string(), "compress_video".to_string()];
        install_nautilus_scripts_to_dir(&dir, &actions, Some("/opt/my 'bin'/konvert")).unwrap();

        assert!(!dir.join("stale_old_script").exists());
        assert!(!dir.join("StaleGroup").exists());
        assert!(dir.join("Convert with Options...").exists());
        assert!(dir.join("Add to Batch Queue").exists());

        let webp_script = fs::read_to_string(dir.join("Convert").join("Convert to WebP")).unwrap();
        assert!(webp_script.contains("while IFS= read -r line; do"));
        assert!(webp_script.contains("'/opt/my '\\''bin'\\''/konvert'"));
        assert!(!webp_script.contains("mapfile"));

        let compress_script =
            fs::read_to_string(dir.join("Compress").join("Compress Video")).unwrap();
        assert!(compress_script.contains("-t compress -- \"$@\""));
        assert!(compress_script.contains("-t compress -- \"${files[@]}\""));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_nautilus_scripts_disambiguate_colliding_names_and_remove_stale_python() {
        let base = std::env::temp_dir().join(format!(
            "konvert_nautilus_collision_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let py_dir = base.join("nautilus-python/extensions");
        let scripts_dir = base.join("nautilus/scripts/Konvert");
        fs::create_dir_all(&py_dir).unwrap();
        let stale_py = py_dir.join("konvert_nautilus.py");
        fs::write(&stale_py, b"# stale").unwrap();

        let actions = vec![
            "strip_metadata".to_string(),
            "strip_metadata_video".to_string(),
            "discord_photo".to_string(),
            "discord_video".to_string(),
            "email_25mb_photo".to_string(),
            "email_25mb_video".to_string(),
        ];

        install_nautilus_with_dirs(
            &actions,
            Some("/usr/bin/konvert"),
            false,
            &py_dir,
            &scripts_dir,
        )
        .unwrap();

        assert!(
            !stale_py.exists(),
            "stale konvert_nautilus.py must be removed when falling back to scripts"
        );
        assert!(scripts_dir.join("Tools/Strip Metadata (Image)").exists());
        assert!(scripts_dir.join("Tools/Strip Metadata (Video)").exists());
        assert!(
            scripts_dir
                .join("Compress/Compress for Discord (Image)")
                .exists()
        );
        assert!(
            scripts_dir
                .join("Compress/Compress for Discord (Video)")
                .exists()
        );
        assert!(
            scripts_dir
                .join("Compress/Compress for Email (25 MB) (Image)")
                .exists()
        );
        assert!(
            scripts_dir
                .join("Compress/Compress for Email (25 MB) (Video)")
                .exists()
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn test_nautilus_python_extension_generation_and_syntax() {
        let dir =
            std::env::temp_dir().join(format!("konvert_nautilus_py_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let enabled: Vec<String> = ALL_ACTIONS
            .iter()
            .filter(|a| a.default_enabled)
            .map(|a| a.id.to_string())
            .collect();
        let py_path =
            install_nautilus_python_to_dir(&dir, &enabled, Some("/usr/bin/konvert")).unwrap();
        let content = fs::read_to_string(&py_path).unwrap();

        assert!(content.contains("Nautilus.MenuProvider"));
        assert!(!content.contains("_POPOVER_FLAGS"));
        assert!(content.contains("subprocess.Popen"));
        assert!(content.contains("config.toml"));
        assert!(content.contains("REDUNDANT_TARGET_EXTS"));
        assert!(content.contains("[\"--\"] + list(paths)"));
        assert!(!content.contains("\"doc\""));
        assert!(!content.contains("\"ssa\""));
        assert!(!content.contains("\"ass\""));

        if let Ok(status) = std::process::Command::new("python3")
            .args(["-m", "py_compile", &py_path.to_string_lossy()])
            .status()
        {
            assert!(
                status.success(),
                "generated Python extension must compile cleanly"
            );
        }

        // Test Python <3.11 TOML fallback parser, regional codes, and language = "auto"
        let py_test_script = r#"
import os, sys, tempfile, types

gi_mod = types.ModuleType("gi")
gi_mod.require_version = lambda *a, **k: None
gi_repo = types.ModuleType("gi.repository")
class _DummyGObject: pass
class _DummyMenuProvider: pass
gi_repo.GObject = types.SimpleNamespace(GObject=_DummyGObject)
gi_repo.Nautilus = types.SimpleNamespace(MenuProvider=_DummyMenuProvider, Menu=object, MenuItem=object)
sys.modules["gi"] = gi_mod
sys.modules["gi.repository"] = gi_repo

ns = {}
with open(sys.argv[1], "r", encoding="utf-8") as f:
    exec(f.read(), ns)

# Force Python <3.11 fallback parser
ns["tomllib"] = None

toml_text = '''
# [context_menu]
# enabled_actions = ["from_comment"]
[profiles."custom [1]"]
language = "de"
note = "a # b [context_menu]"

[general]
# language = "fr"
language = "tr_TR" # inline comment with ]

[context_menu]
enabled_actions = [
    "to_webp", # inline comment with ]
    "item_[2]",
    # "disabled_item",
    'to_png',
]
'''
parsed_enabled, parsed_lang = ns["_parse_toml_fallback"](toml_text)
assert parsed_enabled == {"to_webp", "item_[2]", "to_png"}, parsed_enabled
assert parsed_lang == "tr_TR", parsed_lang
assert ns["_normalize_lang"]("auto") is None
assert ns["_normalize_lang"]("AUTO") is None
assert ns["_normalize_lang"]("tr_TR") == "tr"
assert ns["_normalize_lang"]("de-DE") == "de"
assert ns["_normalize_lang"]("fr_FR.UTF-8") == "fr"
assert ns["_normalize_lang"]("it_IT") == "it"
assert ns["_normalize_lang"]("zh_CN") == "zh"
assert ns["_normalize_lang"]("ja_JP.UTF-8") == "ja"
assert "it" in ns["UI_STRINGS"] and "zh" in ns["UI_STRINGS"] and "ja" in ns["UI_STRINGS"]
assert all("it" in a["names"] and "zh" in a["names"] and "ja" in a["names"] for a in ns["ACTIONS"])

with tempfile.TemporaryDirectory() as td:
    os.makedirs(os.path.join(td, "konvert"), exist_ok=True)
    cfg = os.path.join(td, "konvert", "config.toml")
    with open(cfg, "w", encoding="utf-8") as cf:
        cf.write('[general]\nlanguage = "auto"\n[context_menu]\nenabled_actions = []\n')
    os.environ["XDG_CONFIG_HOME"] = td
    os.environ["LC_ALL"] = "de_DE.UTF-8"
    ns["locale"].getlocale = lambda: (None, None)
    enabled, lang = ns["_load_live_config"]()
    assert enabled == set(), f"empty enabled_actions must be respected, got {enabled}"
    assert lang == "de", f"language=auto must fall back to LC_ALL de_DE, got {lang}"
"#;
        if let Ok(output) = std::process::Command::new("python3")
            .args(["-c", py_test_script, &py_path.to_string_lossy()])
            .output()
        {
            assert!(
                output.status.success(),
                "python parser edge-case test failed:\nstdout: {}\nstderr: {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
