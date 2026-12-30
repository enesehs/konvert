use anyhow::{Context, Result};
use directories::BaseDirs;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::dolphin::{ALL_ACTIONS, MenuGroup};
use super::{quote_desktop_exec, resolve_exec_command};

static NEMO_TMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

fn nemo_extensions(category: &str) -> &'static str {
    if category == "documents" {
        return crate::formats_generated::NEMO_DOCUMENTS_EXTENSIONS_LINE;
    }
    crate::formats_generated::MediaCategory::from_key(category).map_or(
        "any;",
        crate::formats_generated::MediaCategory::nemo_extensions_line,
    )
}

fn quote_exec(exec: &str) -> String {
    quote_desktop_exec(exec)
}

fn join_nemo_exec(parts: &[String]) -> String {
    parts
        .iter()
        .map(|part| quote_exec(part))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn get_nemo_actions_dir() -> Result<PathBuf> {
    let base_dirs = BaseDirs::new().context(crate::i18n::t("err_home_dir_not_found"))?;
    Ok(base_dirs.data_local_dir().join("nemo").join("actions"))
}

pub fn get_nemo_actions_tree_path() -> Result<PathBuf> {
    let base_dirs = BaseDirs::new().context(crate::i18n::t("err_home_dir_not_found"))?;
    Ok(base_dirs
        .config_dir()
        .join("nemo")
        .join("actions")
        .join("actions-tree.json"))
}

pub fn is_nemo_installed() -> bool {
    let Ok(dir) = get_nemo_actions_dir() else {
        return false;
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        let name = e.file_name();
        let s = name.to_string_lossy();
        s.starts_with("konvert_") && s.ends_with(".nemo_action")
    })
}

fn action_file_name(id: &str) -> String {
    format!("konvert_{}.nemo_action", id)
}

fn write_nemo_action_file(path: &Path, content: &str) -> Result<()> {
    let seq = NEMO_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("konvert_action");
    let tmp = path.with_file_name(format!(".{}.{}.{}.tmp", file_name, std::process::id(), seq));
    fs::write(&tmp, content).with_context(|| {
        format!(
            "{}: {}",
            crate::i18n::t("err_write_temp_file"),
            tmp.display()
        )
    })?;
    if let Ok(mut perms) = fs::metadata(&tmp).map(|m| m.permissions()) {
        perms.set_mode(0o644);
        let _ = fs::set_permissions(&tmp, perms);
    }
    fs::rename(&tmp, path)
        .with_context(|| format!("{}: {}", crate::i18n::t("err_update_file"), path.display()))?;
    Ok(())
}

fn atomic_write_json(path: &Path, value: &Value) -> Result<()> {
    if path.exists() {
        let bak = path.with_extension("json.bak");
        if !bak.exists() {
            fs::copy(path, &bak).with_context(|| {
                format!("{}: {}", crate::i18n::t("err_create_backup"), bak.display())
            })?;
        }
    }
    let seq = NEMO_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.{}.{}.tmp", std::process::id(), seq));
    let formatted = serde_json::to_string_pretty(value)?;
    fs::write(&tmp, format!("{formatted}\n")).with_context(|| {
        format!(
            "{}: {}",
            crate::i18n::t("err_write_temp_file"),
            tmp.display()
        )
    })?;
    fs::rename(&tmp, path)
        .with_context(|| format!("{}: {}", crate::i18n::t("err_update_file"), path.display()))?;
    Ok(())
}

fn is_konvert_tree_uuid(uuid: &str) -> bool {
    uuid == "konvert-root-submenu"
        || uuid.starts_with("konvert-group-")
        || (uuid.starts_with("konvert_") && uuid.ends_with(".nemo_action"))
}

fn strip_konvert_tree_nodes(children: &mut Vec<Value>) -> bool {
    let before = children.len();
    children.retain(|node| {
        let uuid = node
            .get("uuid")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        !is_konvert_tree_uuid(uuid)
    });
    let mut changed = children.len() != before;

    for node in children.iter_mut() {
        if let Some(sub_children) = node.get_mut("children").and_then(|v| v.as_array_mut())
            && strip_konvert_tree_nodes(sub_children)
        {
            changed = true;
        }
    }

    changed
}

fn load_or_init_tree(path: &Path) -> Result<Value> {
    if path.exists() {
        let raw = fs::read_to_string(path)?;
        if !raw.trim().is_empty() {
            let mut val: Value = serde_json::from_str(&raw).with_context(|| {
                format!(
                    "{}: {}",
                    crate::i18n::t("err_invalid_actions_tree"),
                    path.display()
                )
            })?;
            if let Some(obj) = val.as_object_mut() {
                if !obj.contains_key("toplevel") {
                    obj.insert(
                        "toplevel".to_string(),
                        json!({
                            "uuid": "toplevel",
                            "type": "submenu",
                            "label": "toplevel",
                            "icon": "",
                            "children": []
                        }),
                    );
                }
                return Ok(val);
            }
        }
    }

    Ok(json!({
        "toplevel": {
            "uuid": "toplevel",
            "type": "submenu",
            "label": "toplevel",
            "icon": "",
            "children": []
        }
    }))
}

fn action_tree_leaf(uuid: String) -> Value {
    json!({
        "uuid": uuid,
        "type": "action",
        "user-label": null,
        "user-icon": null
    })
}

pub fn sync_nemo_actions_tree(
    enabled_action_ids: &[String],
    tree_path: Option<PathBuf>,
) -> Result<PathBuf> {
    let path = match tree_path {
        Some(p) => p,
        None => get_nemo_actions_tree_path()?,
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut root = load_or_init_tree(&path)?;
    let toplevel = root
        .get_mut("toplevel")
        .and_then(|v| v.as_object_mut())
        .context(crate::i18n::t("err_actions_tree_no_toplevel"))?;

    if !toplevel.get("children").is_some_and(|v| v.is_array()) {
        toplevel.insert("children".to_string(), json!([]));
    }

    let children = toplevel
        .get_mut("children")
        .and_then(|v| v.as_array_mut())
        .context(crate::i18n::t("err_actions_tree_bad_children"))?;

    strip_konvert_tree_nodes(children);

    let mut konvert_children = vec![
        action_tree_leaf("konvert_quick_convert.nemo_action".to_string()),
        action_tree_leaf("konvert_batch_add.nemo_action".to_string()),
    ];

    for group in MenuGroup::ALL {
        let group_actions: Vec<_> = ALL_ACTIONS
            .iter()
            .filter(|a| a.group == *group && enabled_action_ids.iter().any(|id| id == a.id))
            .collect();
        if group_actions.is_empty() {
            continue;
        }
        let sub_children: Vec<Value> = group_actions
            .iter()
            .map(|a| action_tree_leaf(action_file_name(a.id)))
            .collect();
        konvert_children.push(json!({
            "uuid": format!("konvert-group-{}", group.slug()),
            "type": "submenu",
            "label": group.label(),
            "icon": group.icon(),
            "children": sub_children
        }));
    }

    children.push(json!({
        "uuid": "konvert-root-submenu",
        "type": "submenu",
        "label": "Konvert",
        "icon": "konvert-symbolic",
        "children": konvert_children
    }));

    atomic_write_json(&path, &root)?;
    Ok(path)
}

fn clean_nemo_actions_tree(tree_path: Option<PathBuf>) -> Result<bool> {
    let path = match tree_path {
        Some(p) => p,
        None => get_nemo_actions_tree_path()?,
    };
    if !path.exists() {
        return Ok(false);
    }
    let raw = fs::read_to_string(&path)?;
    if raw.trim().is_empty() {
        return Ok(false);
    }
    let Ok(mut root) = serde_json::from_str::<Value>(&raw) else {
        return Ok(false);
    };
    let Some(children) = root
        .get_mut("toplevel")
        .and_then(|v| v.get_mut("children"))
        .and_then(|v| v.as_array_mut())
    else {
        return Ok(false);
    };
    if strip_konvert_tree_nodes(children) {
        atomic_write_json(&path, &root)?;
        return Ok(true);
    }
    Ok(false)
}

pub fn install_nemo_actions(custom_exec: Option<&str>) -> Result<PathBuf> {
    install_nemo_actions_with_options(custom_exec, None)
}

pub fn install_nemo_actions_with_options(
    custom_exec: Option<&str>,
    target_dir: Option<PathBuf>,
) -> Result<PathBuf> {
    let cfg = crate::config::Config::load();
    install_nemo_actions_with_actions(&cfg.context_menu.enabled_actions, custom_exec, target_dir)
}

const NEMO_ACTION_TEMPLATE: &str =
    include_str!("../../integration/cinnamon/konvert.nemo_action.in");

struct NemoActionParams<'a> {
    name_en: &'a str,
    name_tr: &'a str,
    name_de: &'a str,
    name_fr: &'a str,
    name_es: &'a str,
    name_it: &'a str,
    name_ru: &'a str,
    name_zh: &'a str,
    name_ja: &'a str,
    comment: &'a str,
    exec: &'a str,
    icon: &'a str,
    selection: &'a str,
    extensions: &'a str,
}

fn render_nemo_action(params: &NemoActionParams<'_>) -> String {
    NEMO_ACTION_TEMPLATE
        .replace("@NAME_EN@", params.name_en)
        .replace("@NAME_TR@", params.name_tr)
        .replace("@NAME_DE@", params.name_de)
        .replace("@NAME_FR@", params.name_fr)
        .replace("@NAME_ES@", params.name_es)
        .replace("@NAME_IT@", params.name_it)
        .replace("@NAME_RU@", params.name_ru)
        .replace("@NAME_ZH@", params.name_zh)
        .replace("@NAME_JA@", params.name_ja)
        .replace("@COMMENT@", params.comment)
        .replace("@EXEC@", params.exec)
        .replace("@ICON@", params.icon)
        .replace("@SELECTION@", params.selection)
        .replace("@EXTENSIONS@", params.extensions)
}

pub fn install_nemo_actions_with_actions(
    enabled_action_ids: &[String],
    custom_exec: Option<&str>,
    target_dir: Option<PathBuf>,
) -> Result<PathBuf> {
    let custom_tree = target_dir.as_ref().map(|d| d.join("actions-tree.json"));
    let dir = match target_dir {
        Some(d) => d,
        None => get_nemo_actions_dir()?,
    };
    fs::create_dir_all(&dir)?;

    let exec_parts = match custom_exec {
        Some(e) => vec![e.to_string()],
        None => resolve_exec_command("konvert"),
    };
    let quoted_exec = join_nemo_exec(&exec_parts);

    let mut generated_files = HashSet::new();

    let quick_exec = format!("{quoted_exec} --quick-convert %F");
    let quick_convert_content = render_nemo_action(&NemoActionParams {
        name_en: "Convert with Options...",
        name_tr: "Seçeneklerle Dönüştür...",
        name_de: "Mit Optionen konvertieren...",
        name_fr: "Convertir avec options...",
        name_es: "Convertir con opciones...",
        name_it: "Converti con opzioni...",
        name_ru: "Конвертировать с параметрами...",
        name_zh: "使用选项转换...",
        name_ja: "オプションを指定して変換...",
        comment: "Konvert: Convert with Options",
        exec: &quick_exec,
        icon: "konvert-symbolic",
        selection: "notnone",
        extensions: "any;",
    });
    let quick_name = "konvert_quick_convert.nemo_action";
    write_nemo_action_file(&dir.join(quick_name), &quick_convert_content)?;
    generated_files.insert(quick_name.to_string());

    let batch_exec = format!("{quoted_exec} --batch-add %F");
    let batch_add_content = render_nemo_action(&NemoActionParams {
        name_en: "Add to Batch Queue",
        name_tr: "Toplu İş Kuyruğuna Ekle",
        name_de: "Zur Stapelwarteschlange hinzufügen",
        name_fr: "Ajouter à la file de traitement",
        name_es: "Añadir a la cola por lotes",
        name_it: "Aggiungi alla coda batch",
        name_ru: "Добавить в очередь пакетов",
        name_zh: "添加到批处理队列",
        name_ja: "バッチキューに追加",
        comment: "Konvert: Add to Batch Queue",
        exec: &batch_exec,
        icon: "konvert-layers",
        selection: "notnone",
        extensions: "any;",
    });
    let batch_name = "konvert_batch_add.nemo_action";
    write_nemo_action_file(&dir.join(batch_name), &batch_add_content)?;
    generated_files.insert(batch_name.to_string());

    for action in ALL_ACTIONS {
        if !enabled_action_ids.iter().any(|id| id == action.id) {
            continue;
        }
        let selection = if action.min_urls.unwrap_or(1) >= 2 {
            "m"
        } else {
            "notnone"
        };
        let comment = format!("Konvert: {}", action.name_en);
        let action_exec = format!("{quoted_exec} {}", action.cmd_args);
        let content = render_nemo_action(&NemoActionParams {
            name_en: action.name_en,
            name_tr: action.name_tr,
            name_de: action.name_de,
            name_fr: action.name_fr,
            name_es: action.name_es,
            name_it: action.name_it,
            name_ru: action.name_ru,
            name_zh: action.name_zh,
            name_ja: action.name_ja,
            comment: &comment,
            exec: &action_exec,
            icon: action.icon,
            selection,
            extensions: nemo_extensions(action.category),
        });

        let fname = action_file_name(action.id);
        let path = dir.join(&fname);
        write_nemo_action_file(&path, &content)?;
        generated_files.insert(fname);
    }

    sync_nemo_actions_tree(enabled_action_ids, custom_tree)?;

    // Remove obsolete konvert_*.nemo_action files after writing the new set.
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if s.starts_with("konvert_")
            && s.ends_with(".nemo_action")
            && !generated_files.contains(s.as_ref())
        {
            fs::remove_file(entry.path())?;
        }
    }

    Ok(dir)
}

pub fn uninstall_nemo_actions() -> Result<bool> {
    uninstall_nemo_actions_with_options(None)
}

pub fn uninstall_nemo_actions_with_options(target_dir: Option<PathBuf>) -> Result<bool> {
    let custom_tree = target_dir.as_ref().map(|d| d.join("actions-tree.json"));
    let dir = match target_dir {
        Some(d) => d,
        None => get_nemo_actions_dir()?,
    };

    let mut removed = false;
    if dir.exists() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if s.starts_with("konvert_") && s.ends_with(".nemo_action") {
                fs::remove_file(entry.path())?;
                removed = true;
            }
        }
    }

    if clean_nemo_actions_tree(custom_tree)? {
        removed = true;
    }

    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_nemo_extensions_are_terminated() {
        for category in ["photos", "videos", "music", "documents", "subtitles"] {
            let exts = nemo_extensions(category);
            assert!(exts.ends_with(';'), "{category} list must end with ';'");
            assert!(
                !exts.contains(' '),
                "{category} list must not contain spaces"
            );
        }
        assert!(nemo_extensions("videos").contains("3gp;3g2;"));
        assert_eq!(nemo_extensions("subtitles"), "srt;vtt;");
    }

    #[test]
    fn test_action_file_name() {
        assert_eq!(action_file_name("to_webp"), "konvert_to_webp.nemo_action");
    }

    #[test]
    fn test_nemo_actions_selection_quote_and_filtering() {
        let temp_dir =
            std::env::temp_dir().join(format!("konvert_test_nemo_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).unwrap();
        fs::write(temp_dir.join("konvert_stale_old.nemo_action"), b"old").unwrap();

        let enabled = vec![
            "to_webp".to_string(),
            "strip_metadata_video".to_string(),
            "merge_pdfs".to_string(),
        ];
        install_nemo_actions_with_actions(
            &enabled,
            Some("/opt/my apps/konvert"),
            Some(temp_dir.clone()),
        )
        .expect("install nemo actions");

        assert!(!temp_dir.join("konvert_stale_old.nemo_action").exists());

        let webp_file = temp_dir.join("konvert_to_webp.nemo_action");
        assert!(webp_file.exists());
        assert!(!temp_dir.join("konvert_to_bmp.nemo_action").exists());

        let content = fs::read_to_string(&webp_file).unwrap();
        assert!(content.contains("Selection=notnone"));
        assert!(content.contains("Quote=double"));
        assert!(content.contains("Icon-Name=konvert-image"));
        assert!(content.contains("Exec=\"/opt/my apps/konvert\" -t webp %F"));
        assert!(content.contains("Name[tr]="));
        assert!(content.contains("Name[it]="));
        assert!(content.contains("Name[ru]="));
        assert!(content.contains("Name[zh]="));
        assert!(content.contains("Name[ja]="));

        let quick_file = temp_dir.join("konvert_quick_convert.nemo_action");
        let quick_content = fs::read_to_string(&quick_file).unwrap();
        assert!(quick_content.contains("Extensions=any;"));
        assert!(quick_content.contains("--quick-convert %F"));

        let batch_file = temp_dir.join("konvert_batch_add.nemo_action");
        let batch_content = fs::read_to_string(&batch_file).unwrap();
        assert!(batch_content.contains("Extensions=any;"));
        assert!(batch_content.contains("--batch-add %F"));

        let merge_file = temp_dir.join("konvert_merge_pdfs.nemo_action");
        let merge_content = fs::read_to_string(&merge_file).unwrap();
        assert!(merge_content.contains("Selection=m"));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_sync_nemo_actions_tree_preserves_user_nodes_and_cleans_on_uninstall() {
        let temp_dir =
            std::env::temp_dir().join(format!("konvert_test_nemo_tree_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).unwrap();

        let tree_path = temp_dir.join("actions-tree.json");
        let initial_tree = json!({
            "toplevel": {
                "uuid": "toplevel",
                "type": "submenu",
                "label": "toplevel",
                "icon": "",
                "children": [
                    {
                        "uuid": "user-custom-action.nemo_action",
                        "type": "action",
                        "user-label": null,
                        "user-icon": null
                    },
                    {
                        "uuid": "konvert-root-submenu",
                        "type": "submenu",
                        "label": "Konvert",
                        "icon": "konvert-symbolic",
                        "children": [
                            { "uuid": "konvert_old_stale.nemo_action", "type": "action" }
                        ]
                    }
                ]
            }
        });
        fs::write(
            &tree_path,
            serde_json::to_string_pretty(&initial_tree).unwrap(),
        )
        .unwrap();

        let enabled = vec!["to_webp".to_string(), "compress_photo".to_string()];
        sync_nemo_actions_tree(&enabled, Some(tree_path.clone())).unwrap();

        assert!(temp_dir.join("actions-tree.json.bak").exists());

        let updated: Value =
            serde_json::from_str(&fs::read_to_string(&tree_path).unwrap()).unwrap();
        let top_children = updated["toplevel"]["children"].as_array().unwrap();
        assert_eq!(top_children.len(), 2);
        assert_eq!(
            top_children[0]["uuid"].as_str().unwrap(),
            "user-custom-action.nemo_action"
        );
        assert_eq!(
            top_children[1]["uuid"].as_str().unwrap(),
            "konvert-root-submenu"
        );
        let konvert_children = top_children[1]["children"].as_array().unwrap();
        let uuids: Vec<&str> = konvert_children
            .iter()
            .filter_map(|v| v["uuid"].as_str())
            .collect();
        assert!(uuids.contains(&"konvert_quick_convert.nemo_action"));
        assert!(uuids.contains(&"konvert_batch_add.nemo_action"));
        assert!(uuids.contains(&"konvert-group-convert"));
        assert!(uuids.contains(&"konvert-group-compress"));
        assert!(!uuids.contains(&"konvert_old_stale.nemo_action"));

        let removed = uninstall_nemo_actions_with_options(Some(temp_dir.clone())).unwrap();
        assert!(removed);

        // Second sync must NOT overwrite existing actions-tree.json.bak
        let bak_before = fs::read_to_string(temp_dir.join("actions-tree.json.bak")).unwrap();
        sync_nemo_actions_tree(&["to_webp".to_string()], Some(tree_path.clone())).unwrap();
        assert_eq!(
            fs::read_to_string(temp_dir.join("actions-tree.json.bak")).unwrap(),
            bak_before
        );
        let _ = uninstall_nemo_actions_with_options(Some(temp_dir.clone())).unwrap();

        let after_uninstall: Value =
            serde_json::from_str(&fs::read_to_string(&tree_path).unwrap()).unwrap();
        let after_children = after_uninstall["toplevel"]["children"].as_array().unwrap();
        assert_eq!(after_children.len(), 1);
        assert_eq!(
            after_children[0]["uuid"].as_str().unwrap(),
            "user-custom-action.nemo_action"
        );

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_nemo_quote_exec_escaping() {
        assert_eq!(quote_exec("/usr/bin/konvert"), "/usr/bin/konvert");
        assert_eq!(
            quote_exec("/opt/My Apps/konvert$1"),
            "\"/opt/My Apps/konvert\\\\$1\""
        );
        assert_eq!(quote_exec("/opt/100%/konvert"), "/opt/100%%/konvert");
        assert_eq!(
            quote_exec("/opt/a\\b/\"c\"/`d`"),
            "\"/opt/a\\\\\\\\b/\\\\\"c\\\\\"/\\\\`d\\\\`\""
        );
    }
}
