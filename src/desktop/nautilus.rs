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

fn write_shell_script(script_path: &Path, quoted_exec: &str, args: &str) -> Result<()> {
    let content = format!(
        r#"#!/usr/bin/env bash
if [ $# -gt 0 ]; then
    exec {exec} {args} -- "$@"
elif [ -n "${{NAUTILUS_SCRIPT_SELECTED_FILE_PATHS:-}}" ]; then
    files=()
    while IFS= read -r line; do
        [ -n "$line" ] && files+=("$line")
    done <<< "${{NAUTILUS_SCRIPT_SELECTED_FILE_PATHS}}"
    if [ "${{#files[@]}}" -gt 0 ]; then
        exec {exec} {args} -- "${{files[@]}}"
    fi
fi
"#,
        exec = quoted_exec,
        args = args
    );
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

    let py = format!(
        r##"# -*- coding: utf-8 -*-
# Konvert Nautilus Extension (daemon-less, generated by Konvert)
import json
import locale
import os
import subprocess
from urllib.parse import unquote, urlparse

import gi

try:
    gi.require_version("Nautilus", "4.1")
except ValueError:
    gi.require_version("Nautilus", "4.0")

from gi.repository import GObject, Nautilus

try:
    import tomllib
except ImportError:
    tomllib = None

KONVERT_CMD = json.loads({exec_cmd_literal})
ACTIONS = json.loads({actions_literal})
DEFAULT_ENABLED = set(json.loads({enabled_literal}))

CATEGORY_EXTENSIONS = {{k: set(v) for k, v in json.loads({category_exts_literal}).items()}}

REDUNDANT_TARGET_EXTS = {{k: tuple(v) for k, v in json.loads({redundant_exts_literal}).items()}}

GROUP_ORDER = ["Convert", "Compress", "Rotate & Flip", "Transform", "Extract", "Tools"]

UI_STRINGS = {{
    "en": {{
        "quick_convert": "Convert with Options...",
        "batch_add": "Add to Batch Queue",
        "settings": "Konvert Settings",
        "Convert": "Convert",
        "Compress": "Compress",
        "Rotate & Flip": "Rotate & Flip",
        "Transform": "Transform",
        "Extract": "Extract",
        "Tools": "Tools",
    }},
    "tr": {{
        "quick_convert": "Seçeneklerle Dönüştür...",
        "batch_add": "Toplu İş Kuyruğuna Ekle",
        "settings": "Konvert Ayarları",
        "Convert": "Dönüştür",
        "Compress": "Sıkıştır",
        "Rotate & Flip": "Döndür ve Çevir",
        "Transform": "Düzenle",
        "Extract": "Ayıkla",
        "Tools": "Araçlar",
    }},
    "de": {{
        "quick_convert": "Mit Optionen konvertieren...",
        "batch_add": "Zur Stapelwarteschlange hinzufügen",
        "settings": "Konvert-Einstellungen",
        "Convert": "Konvertieren",
        "Compress": "Komprimieren",
        "Rotate & Flip": "Drehen & Spiegeln",
        "Transform": "Transformieren",
        "Extract": "Extrahieren",
        "Tools": "Werkzeuge",
    }},
    "fr": {{
        "quick_convert": "Convertir avec options...",
        "batch_add": "Ajouter à la file de traitement",
        "settings": "Paramètres Konvert",
        "Convert": "Convertir",
        "Compress": "Compresser",
        "Rotate & Flip": "Pivoter & Retourner",
        "Transform": "Transformer",
        "Extract": "Extraire",
        "Tools": "Outils",
    }},
    "es": {{
        "quick_convert": "Convertir con opciones...",
        "batch_add": "Añadir a la cola por lotes",
        "settings": "Ajustes de Konvert",
        "Convert": "Convertir",
        "Compress": "Comprimir",
        "Rotate & Flip": "Rotar y voltear",
        "Transform": "Transformar",
        "Extract": "Extraer",
        "Tools": "Herramientas",
    }},
    "it": {{
        "quick_convert": "Converti con opzioni...",
        "batch_add": "Aggiungi alla coda batch",
        "settings": "Impostazioni Konvert",
        "Convert": "Converti",
        "Compress": "Comprimi",
        "Rotate & Flip": "Ruota e capovolgi",
        "Transform": "Trasforma",
        "Extract": "Estrai",
        "Tools": "Strumenti",
    }},
    "ru": {{
        "quick_convert": "Конвертировать с параметрами...",
        "batch_add": "Добавить в очередь пакетов",
        "settings": "Настройки Konvert",
        "Convert": "Конвертировать",
        "Compress": "Сжать",
        "Rotate & Flip": "Поворот и отражение",
        "Transform": "Преобразовать",
        "Extract": "Извлечь",
        "Tools": "Инструменты",
    }},
    "zh": {{
        "quick_convert": "使用选项转换...",
        "batch_add": "添加到批处理队列",
        "settings": "Konvert 设置",
        "Convert": "转换",
        "Compress": "压缩",
        "Rotate & Flip": "旋转与翻转",
        "Transform": "变换",
        "Extract": "提取",
        "Tools": "工具",
    }},
    "ja": {{
        "quick_convert": "オプションを指定して変換...",
        "batch_add": "バッチキューに追加",
        "settings": "Konvert 設定",
        "Convert": "変換",
        "Compress": "圧縮",
        "Rotate & Flip": "回転・反転",
        "Transform": "変形",
        "Extract": "抽出",
        "Tools": "ツール",
    }},
}}


def _normalize_lang(val):
    if not isinstance(val, str):
        return None
    cleaned = val.strip().lower()
    if not cleaned or cleaned == "auto":
        return None
    base = cleaned.split(".")[0].split("@")[0].replace("-", "_").split("_")[0]
    return base or None


def _strip_toml_comments(text):
    out = []
    i = 0
    n = len(text)
    in_dq = False
    in_sq = False
    in_ml_dq = False
    in_ml_sq = False
    while i < n:
        if in_ml_dq:
            if text[i : i + 3] == '"' * 3:
                out.append('"' * 3)
                i += 3
                in_ml_dq = False
            elif text[i] == "\\" and i + 1 < n:
                out.append(text[i : i + 2])
                i += 2
            else:
                out.append(text[i])
                i += 1
        elif in_ml_sq:
            if text[i : i + 3] == "'''":
                out.append("'''")
                i += 3
                in_ml_sq = False
            else:
                out.append(text[i])
                i += 1
        elif in_dq:
            if text[i] == "\\" and i + 1 < n:
                out.append(text[i : i + 2])
                i += 2
            elif text[i] == '"':
                out.append('"')
                i += 1
                in_dq = False
            else:
                out.append(text[i])
                i += 1
        elif in_sq:
            if text[i] == "'":
                out.append("'")
                i += 1
                in_sq = False
            else:
                out.append(text[i])
                i += 1
        else:
            if text[i : i + 3] == '"' * 3:
                out.append('"' * 3)
                i += 3
                in_ml_dq = True
            elif text[i : i + 3] == "'''":
                out.append("'''")
                i += 3
                in_ml_sq = True
            elif text[i] == '"':
                out.append('"')
                i += 1
                in_dq = True
            elif text[i] == "'":
                out.append("'")
                i += 1
                in_sq = True
            elif text[i] == "#":
                while i < n and text[i] != "\n":
                    i += 1
            else:
                out.append(text[i])
                i += 1
    return "".join(out)


def _extract_quoted_strings(s):
    items = []
    i = 0
    n = len(s)
    while i < n:
        ch = s[i]
        if ch == '"':
            i += 1
            buf = []
            while i < n:
                c = s[i]
                if c == "\\" and i + 1 < n:
                    buf.append(s[i + 1])
                    i += 2
                elif c == '"':
                    i += 1
                    break
                else:
                    buf.append(c)
                    i += 1
            items.append("".join(buf))
        elif ch == "'":
            i += 1
            buf = []
            while i < n and s[i] != "'":
                buf.append(s[i])
                i += 1
            if i < n:
                i += 1
            items.append("".join(buf))
        else:
            i += 1
    return items


def _find_matching_bracket(s, open_idx):
    depth = 0
    i = open_idx
    n = len(s)
    in_dq = False
    in_sq = False
    while i < n:
        c = s[i]
        if in_dq:
            if c == "\\" and i + 1 < n:
                i += 2
                continue
            if c == '"':
                in_dq = False
        elif in_sq:
            if c == "'":
                in_sq = False
        else:
            if c == '"':
                in_dq = True
            elif c == "'":
                in_sq = True
            elif c == "[":
                depth += 1
            elif c == "]":
                depth -= 1
                if depth == 0:
                    return i
        i += 1
    return -1


def _parse_toml_fallback(text):
    clean = _strip_toml_comments(text)
    section = ""
    enabled = None
    lang = None
    i = 0
    n = len(clean)
    while i < n:
        while i < n and clean[i] in " \t\r\n":
            i += 1
        if i >= n:
            break
        if clean[i] == "[":
            end = _find_matching_bracket(clean, i)
            nl = clean.find("\n", i + 1)
            if end != -1 and (nl == -1 or end < nl):
                hdr = clean[i + 1 : end].strip()
                if hdr.startswith("[") and hdr.endswith("]"):
                    hdr = hdr[1:-1].strip()
                section = hdr
                i = end + 1
                continue
        eq = clean.find("=", i)
        nl = clean.find("\n", i)
        if eq == -1 or (nl != -1 and nl < eq):
            i = n if nl == -1 else nl + 1
            continue
        key = clean[i:eq].strip().strip('"').strip("'")
        val_start = eq + 1
        while val_start < n and clean[val_start] in " \t":
            val_start += 1
        if val_start < n and clean[val_start] == "[":
            close_idx = _find_matching_bracket(clean, val_start)
            if close_idx == -1:
                break
            raw_val = clean[val_start + 1 : close_idx]
            if section == "context_menu" and key == "enabled_actions":
                enabled = set(_extract_quoted_strings(raw_val))
            i = close_idx + 1
        else:
            line_end = clean.find("\n", val_start)
            if line_end == -1:
                line_end = n
            raw_val = clean[val_start:line_end].strip()
            if section == "general" and key == "language":
                strs = _extract_quoted_strings(raw_val)
                if strs:
                    lang = strs[0]
            i = line_end + 1
    return enabled, lang


def _config_path():
    xdg = os.environ.get("XDG_CONFIG_HOME") or os.path.expanduser("~/.config")
    return os.path.join(xdg, "konvert", "config.toml")


def _load_live_config():
    enabled = set(DEFAULT_ENABLED)
    lang = None
    path = _config_path()
    if os.path.isfile(path):
        try:
            with open(path, "rb") as f:
                raw_bytes = f.read()
            if tomllib is not None:
                data = tomllib.loads(raw_bytes.decode("utf-8", errors="replace"))
                cm = data.get("context_menu")
                if isinstance(cm, dict) and isinstance(cm.get("enabled_actions"), list):
                    enabled = {{str(x) for x in cm["enabled_actions"]}}
                gen = data.get("general")
                if isinstance(gen, dict) and isinstance(gen.get("language"), str):
                    lang = _normalize_lang(gen["language"])
            else:
                text = raw_bytes.decode("utf-8", errors="replace")
                parsed_enabled, parsed_lang = _parse_toml_fallback(text)
                if parsed_enabled is not None:
                    enabled = parsed_enabled
                if parsed_lang is not None:
                    lang = _normalize_lang(parsed_lang)
        except Exception:
            pass
    if not lang:
        loc = (
            locale.getlocale()[0]
            or os.environ.get("LC_ALL")
            or os.environ.get("LC_MESSAGES")
            or os.environ.get("LANG")
            or "en"
        )
        lang = _normalize_lang(loc) or "en"
    if lang not in UI_STRINGS:
        lang = "en"
    return enabled, lang


def _extract_local_path(file_info):
    try:
        loc = file_info.get_location()
        if loc is not None:
            p = loc.get_path()
            if p:
                return p
    except Exception:
        pass
    try:
        uri = file_info.get_uri()
        if uri and uri.startswith("file://"):
            return unquote(urlparse(uri).path)
    except Exception:
        pass
    return None


def _categorize_path(path):
    if not path or os.path.isdir(path):
        return None, ""
    _, ext = os.path.splitext(path)
    ext = ext.lstrip(".").lower()
    if not ext:
        return None, ""
    for cat, exts in CATEGORY_EXTENSIONS.items():
        if ext in exts:
            return cat, ext
    return None, ext


class KonvertMenuProvider(GObject.GObject, Nautilus.MenuProvider):
    def _spawn(self, _menu_item, extra_args, paths):
        cmd = list(KONVERT_CMD) + list(extra_args)
        if paths:
            cmd.extend(["--"] + list(paths))
        try:
            subprocess.Popen(cmd, start_new_session=True)
        except Exception:
            pass

    def _make_item(self, name_id, label, icon_name=None):
        if icon_name:
            return Nautilus.MenuItem(name=name_id, label=label, tip=label, icon=icon_name)
        return Nautilus.MenuItem(name=name_id, label=label, tip=label)

    def get_file_items(self, *args):
        files = args[-1] if args else []
        if not files:
            return []

        paths = []
        categories = set()
        extensions = set()
        for f in files:
            p = _extract_local_path(f)
            cat, ext = _categorize_path(p)
            if cat is None:
                return []
            paths.append(p)
            categories.add(cat)
            extensions.add(ext)

        if not paths:
            return []

        enabled_actions, lang = _load_live_config()
        strings = UI_STRINGS.get(lang, UI_STRINGS["en"])

        root_item = self._make_item("Konvert::Root", "Konvert", "konvert-symbolic")
        root_menu = Nautilus.Menu()
        root_item.set_submenu(root_menu)

        quick_item = self._make_item(
            "Konvert::QuickConvert", strings["quick_convert"], "konvert-symbolic"
        )
        quick_item.connect("activate", self._spawn, ["--quick-convert"], paths)
        root_menu.append_item(quick_item)

        batch_item = self._make_item(
            "Konvert::BatchAdd", strings["batch_add"], "konvert-layers"
        )
        batch_item.connect("activate", self._spawn, ["--batch-add"], paths)
        root_menu.append_item(batch_item)

        if len(categories) == 1:
            cat = next(iter(categories))
            single_ext = next(iter(extensions)) if len(extensions) == 1 else None
            grouped = {{g: [] for g in GROUP_ORDER}}

            for act in ACTIONS:
                if act["category"] != cat:
                    continue
                if act["id"] not in enabled_actions:
                    continue
                min_urls = act.get("min_urls") or 1
                if len(paths) < min_urls:
                    continue
                if single_ext and single_ext in REDUNDANT_TARGET_EXTS.get(act["id"], ()):
                    continue
                grouped.setdefault(act["group"], []).append(act)

            for grp in GROUP_ORDER:
                acts = grouped.get(grp, [])
                if not acts:
                    continue
                grp_label = strings.get(grp, grp)
                grp_item = self._make_item(f"Konvert::Group::{{grp}}", grp_label)
                grp_menu = Nautilus.Menu()
                grp_item.set_submenu(grp_menu)
                for act in acts:
                    label = act["names"].get(lang) or act["names"]["en"]
                    item = self._make_item(f"Konvert::Action::{{act['id']}}", label)
                    item.connect("activate", self._spawn, act["args"], paths)
                    grp_menu.append_item(item)
                root_menu.append_item(grp_item)

        settings_item = self._make_item(
            "Konvert::Settings", strings["settings"], "konvert-symbolic"
        )
        settings_item.connect("activate", self._spawn, ["-s"], [])
        root_menu.append_item(settings_item)

        return [root_item]
"##,
        exec_cmd_literal = exec_cmd_literal,
        actions_literal = actions_literal,
        enabled_literal = enabled_literal,
        category_exts_literal = category_exts_literal,
        redundant_exts_literal = redundant_exts_literal,
    );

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
