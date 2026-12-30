use anyhow::{Context, Result, bail};
use directories::BaseDirs;
use std::fs;
use std::path::{Path, PathBuf};

pub fn get_thunar_uca_path() -> Result<PathBuf> {
    let base_dirs = BaseDirs::new().context(crate::i18n::t("err_home_dir_not_found"))?;
    let path = base_dirs.config_dir().join("Thunar").join("uca.xml");
    Ok(path)
}

pub fn is_thunar_installed() -> bool {
    if let Ok(path) = get_thunar_uca_path()
        && path.exists()
        && let Ok(content) = fs::read_to_string(&path)
    {
        return content.contains("<unique-id>konvert-");
    }
    false
}

fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn quote_exec_for_shell(exec: &str) -> String {
    if !exec.is_empty()
        && exec
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.' | '+' | ':'))
    {
        exec.to_string()
    } else {
        format!("'{}'", exec.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
fn generate_thunar_actions_with_cmd(
    exec_parts: &[String],
    enabled_action_ids: &[String],
) -> String {
    generate_thunar_actions_with_cmd_and_lang(
        exec_parts,
        enabled_action_ids,
        crate::i18n::Language::En,
    )
}

const THUNAR_UCA_ACTION_TEMPLATE: &str =
    include_str!("../../integration/xfce/konvert_uca_action.xml.in");

struct ThunarActionParams<'a> {
    icon: &'a str,
    name: &'a str,
    submenu: &'a str,
    unique_id: &'a str,
    command: &'a str,
    description: &'a str,
    patterns: &'a str,
    range_tag: &'a str,
    file_types: &'a str,
}

fn render_thunar_action(params: &ThunarActionParams<'_>) -> String {
    THUNAR_UCA_ACTION_TEMPLATE
        .replace("@ICON@", params.icon)
        .replace("@NAME@", params.name)
        .replace("@SUBMENU@", params.submenu)
        .replace("@UNIQUE_ID@", params.unique_id)
        .replace("@COMMAND@", params.command)
        .replace("@DESCRIPTION@", params.description)
        .replace("@PATTERNS@", params.patterns)
        .replace("@RANGE_TAG@", params.range_tag)
        .replace("@FILE_TYPES@", params.file_types)
}

fn generate_thunar_actions_with_cmd_and_lang(
    exec_parts: &[String],
    enabled_action_ids: &[String],
    lang: crate::i18n::Language,
) -> String {
    use crate::desktop::dolphin::ALL_ACTIONS;
    use crate::i18n::t_lang;

    let escaped_exec = exec_parts
        .iter()
        .map(|part| xml_escape(&quote_exec_for_shell(part).replace('%', "%%")))
        .collect::<Vec<_>>()
        .join(" ");
    let mut out = String::new();

    let all_file_types = "    <image-files/>\n    <video-files/>\n    <audio-files/>\n    <text-files/>\n    <other-files/>\n";
    let quick_label = xml_escape(t_lang("menu_quick_convert", lang));
    let batch_label = xml_escape(t_lang("menu_batch_add", lang));
    out.push_str(&render_thunar_action(&ThunarActionParams {
        icon: "konvert-symbolic",
        name: &quick_label,
        submenu: "Konvert",
        unique_id: "konvert-quick-convert",
        command: &format!("{escaped_exec} --quick-convert %F"),
        description: &format!("Konvert: {quick_label}"),
        patterns: "*",
        range_tag: "",
        file_types: all_file_types,
    }));
    out.push_str(&render_thunar_action(&ThunarActionParams {
        icon: "konvert-layers",
        name: &batch_label,
        submenu: "Konvert",
        unique_id: "konvert-batch-add",
        command: &format!("{escaped_exec} --batch-add %F"),
        description: &format!("Konvert: {batch_label}"),
        patterns: "*",
        range_tag: "",
        file_types: all_file_types,
    }));

    for action in ALL_ACTIONS {
        if !enabled_action_ids.iter().any(|id| id == action.id) {
            continue;
        }
        let (patterns, file_type) =
            crate::formats_generated::MediaCategory::from_key(action.category)
                .map_or(("*", "    <other-files/>\n"), |cat| {
                    (cat.thunar_patterns(), cat.thunar_file_types())
                });
        let range_tag = action
            .min_urls
            .map(|min| format!("    <range>{min}-</range>\n"))
            .unwrap_or_default();
        let name = xml_escape(action.name_for(lang));
        let group = xml_escape(action.group.label_for(lang));
        out.push_str(&render_thunar_action(&ThunarActionParams {
            icon: &xml_escape(action.icon),
            name: &name,
            submenu: &format!("Konvert/{group}"),
            unique_id: &format!("konvert-{}", xml_escape(action.id)),
            command: &format!("{} {}", escaped_exec, xml_escape(action.cmd_args)),
            description: &format!("Konvert: {name}"),
            patterns: &xml_escape(patterns),
            range_tag: &range_tag,
            file_types: file_type,
        }));
    }
    out
}

/// Returns the byte length of an XML comment (`<!--...-->`), CDATA (`<![CDATA[...]]>`)
/// or processing instruction (`<?...?>`); returns `Some(byte_len)` on match or
/// `Some(usize::MAX)` if unterminated.
fn xml_non_element_len(rest: &str) -> Option<usize> {
    for (open, close) in [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>")] {
        if let Some(body) = rest.strip_prefix(open) {
            return Some(
                body.find(close)
                    .map(|end| open.len() + end + close.len())
                    .unwrap_or(usize::MAX),
            );
        }
    }
    None
}

/// Returns the starting byte position of an `<action>` tag.
///
/// Skips XML comments (`<!-- ... -->`), CDATA sections, and processing instructions;
/// matches only complete `<action>` / `<action ...>` tags.
fn find_action_start(s: &str) -> Option<usize> {
    let mut i = 0usize;
    while let Some(rel) = s[i..].find('<') {
        let pos = i + rel;
        let rest = &s[pos..];
        if let Some(skip) = xml_non_element_len(rest) {
            if skip == usize::MAX {
                return None;
            }
            i = pos + skip;
        } else if let Some(after_tag) = rest.strip_prefix("<action") {
            let after = after_tag.chars().next();
            let is_tag = match after {
                Some('>') | Some('/') => true,
                Some(c) => c.is_whitespace(),
                None => false,
            };
            if is_tag {
                return Some(pos);
            }
            i = pos + "<action".len();
        } else {
            i = pos + 1;
        }
    }
    None
}

fn find_action_end(s: &str) -> Option<usize> {
    let mut i = 0usize;
    while let Some(rel) = s[i..].find('<') {
        let pos = i + rel;
        let rest = &s[pos..];
        if let Some(skip) = xml_non_element_len(rest) {
            if skip == usize::MAX {
                return None;
            }
            i = pos + skip;
        } else if rest.starts_with("</action>") {
            return Some(pos);
        } else {
            i = pos + 1;
        }
    }
    None
}

fn block_has_konvert_unique_id(block: &str) -> bool {
    let mut i = 0usize;
    while i < block.len() {
        if let Some(rel) = block[i..].find("<!--") {
            let comment_start = i + rel;
            if block[i..comment_start].contains("<unique-id>konvert-") {
                return true;
            }
            if let Some(end_rel) = block[comment_start + 4..].find("-->") {
                i = comment_start + 4 + end_rel + 3;
            } else {
                return false;
            }
        } else {
            return block[i..].contains("<unique-id>konvert-");
        }
    }
    false
}

/// Removes `<action>` blocks whose `unique-id` starts with `konvert-`.
///
/// Everything outside those blocks (XML declaration, `<actions>` root, XML comments,
/// user actions) is preserved; blank lines left by removed blocks are cleaned up.
/// If a malformed block missing a closing tag is encountered, the remaining content
/// is left untouched.
fn strip_konvert_actions(content: &str) -> String {
    let mut out = String::with_capacity(content.len());
    let mut cursor = 0usize;

    while let Some(start_rel) = find_action_start(&content[cursor..]) {
        let start = cursor + start_rel;
        out.push_str(&content[cursor..start]);

        let Some(end_rel) = find_action_end(&content[start..]) else {
            out.push_str(&content[start..]);
            return out;
        };
        let mut end = start + end_rel + "</action>".len();
        let block = &content[start..end];
        if !block_has_konvert_unique_id(block) {
            out.push_str(block);
        } else {
            // Clean up indentation on the removed <action> line and trailing newline.
            let line_start = out.rfind('\n').map(|idx| idx + 1).unwrap_or(0);
            let at_line_start = out[line_start..].chars().all(|c| c == ' ' || c == '\t');
            if at_line_start {
                out.truncate(line_start);
                let rest = &content[end..];
                let ws_len = rest
                    .bytes()
                    .take_while(|b| *b == b' ' || *b == b'\t')
                    .count();
                let after_ws = &rest[ws_len..];
                if after_ws.starts_with("\r\n") {
                    end += ws_len + 2;
                } else if after_ws.starts_with('\n') {
                    end += ws_len + 1;
                }
            }
        }
        cursor = end;
    }

    out.push_str(&content[cursor..]);
    out
}

fn atomic_write(path: &Path, content: &str) -> Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static TMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

    if path.exists() {
        let bak = path.with_extension("xml.bak");
        if !bak.exists() {
            fs::copy(path, &bak).with_context(|| {
                format!("{}: {}", crate::i18n::t("err_create_backup"), bak.display())
            })?;
        }
    }

    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("xml.{}.{}.tmp", std::process::id(), seq));
    fs::write(&tmp, content).with_context(|| {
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

pub fn install_thunar_actions(custom_exec: Option<&str>) -> Result<PathBuf> {
    let cfg = crate::config::Config::load();
    install_thunar_actions_with_actions(&cfg.context_menu.enabled_actions, custom_exec)
}

pub fn install_thunar_actions_with_actions(
    enabled_action_ids: &[String],
    custom_exec: Option<&str>,
) -> Result<PathBuf> {
    let path = get_thunar_uca_path()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let exec_parts = match custom_exec {
        Some(e) => vec![e.to_string()],
        None => super::resolve_exec_command("konvert"),
    };

    let cfg = crate::config::Config::load();
    if let Some(ref lang_code) = cfg.general.language {
        crate::i18n::init(Some(lang_code));
    }
    let actions_snippet = generate_thunar_actions_with_cmd_and_lang(
        &exec_parts,
        enabled_action_ids,
        crate::i18n::Language::current(),
    );

    if path.exists() {
        let content = fs::read_to_string(&path)?;
        if !content.contains("</actions>") {
            bail!(
                "{}: {}",
                crate::i18n::t("err_thunar_no_actions_close"),
                path.display()
            );
        }

        // On update, strip old Konvert actions and append fresh ones so paths stay current.
        let cleaned = strip_konvert_actions(&content);
        let insert_at = cleaned
            .rfind("</actions>")
            .context(crate::i18n::t("err_thunar_no_actions_close"))?;

        let mut new_content = String::with_capacity(cleaned.len() + actions_snippet.len() + 1);
        new_content.push_str(&cleaned[..insert_at]);
        if !cleaned[..insert_at].ends_with('\n') {
            new_content.push('\n');
        }
        new_content.push_str(&actions_snippet);
        new_content.push_str(&cleaned[insert_at..]);
        atomic_write(&path, &new_content)?;
    } else {
        let new_content = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<actions>\n{}</actions>\n",
            actions_snippet
        );
        atomic_write(&path, &new_content)?;
    }

    Ok(path)
}

pub fn uninstall_thunar_actions() -> Result<bool> {
    let path = get_thunar_uca_path()?;
    if !path.exists() {
        return Ok(false);
    }

    let content = fs::read_to_string(&path)?;
    if !content.contains("<unique-id>konvert-") {
        return Ok(false);
    }

    let cleaned = strip_konvert_actions(&content);
    if cleaned == content {
        return Ok(false);
    }

    atomic_write(&path, &cleaned)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<actions>
  <action>
    <icon>utilities-terminal</icon>
    <name>Open Terminal Here</name>
    <unique-id>user-terminal-1</unique-id>
    <command>exo-open --launch TerminalEmulator</command>
    <patterns>*</patterns>
    <directories/>
  </action>
  <action>
    <icon>image-x-generic-symbolic</icon>
    <name>WebP'ye Dönüştür</name>
    <unique-id>konvert-webp</unique-id>
    <command>/usr/bin/konvert -t webp %F</command>
    <patterns>*</patterns>
    <image-files/>
  </action>
  <action>
    <icon>audio-x-generic-symbolic</icon>
    <name>MP3'e Dönüştür</name>
    <unique-id>konvert-mp3</unique-id>
    <command>/usr/bin/konvert -t mp3 %F</command>
    <patterns>*</patterns>
    <audio-files/>
  </action>
</actions>
"#;

    #[test]
    fn test_strip_konvert_actions_preserves_xml_root_and_user_actions() {
        let cleaned = strip_konvert_actions(FIXTURE);

        assert!(cleaned.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(cleaned.contains("<actions>"));
        assert!(cleaned.contains("</actions>"));
        assert!(cleaned.contains("user-terminal-1"));
        assert!(cleaned.contains("Open Terminal Here"));

        assert!(!cleaned.contains("konvert-webp"));
        assert!(!cleaned.contains("konvert-mp3"));
        assert!(!cleaned.contains("<unique-id>konvert-"));
    }

    #[test]
    fn test_strip_konvert_actions_only_konvert_left() {
        let only_konvert = FIXTURE
            .replace("user-terminal-1", "konvert-x")
            .replace("Open Terminal Here", "X");
        let cleaned = strip_konvert_actions(&only_konvert);

        // Root and XML declaration must be preserved, with no Konvert actions remaining inside.
        assert!(cleaned.contains("<actions>"));
        assert!(cleaned.contains("</actions>"));
        assert!(!cleaned.contains("<unique-id>konvert-"));
    }

    #[test]
    fn test_strip_handles_missing_closing_tag() {
        let broken = "<actions>\n<action>\n<unique-id>konvert-x</unique-id>\n";
        let cleaned = strip_konvert_actions(broken);
        // If closing tag is missing, leave content untouched to avoid data loss.
        assert_eq!(cleaned, broken);
    }

    #[test]
    fn test_find_action_start_ignores_actions_root() {
        assert_eq!(find_action_start("<actions>\n<action>"), Some(10));
        assert_eq!(find_action_start("<actions></actions>"), None);
    }

    #[test]
    fn test_generate_thunar_actions_quotes_exec_and_matches_doc_categories() {
        let ids = vec![
            "compress_doc".to_string(),
            "udf_to_pdf".to_string(),
            "docx_to_pdf".to_string(),
            "sub_to_txt".to_string(),
            "rotate_90".to_string(),
            "resize_1080p".to_string(),
            "merge_pdfs".to_string(),
            "to_mp3".to_string(),
        ];
        let xml =
            generate_thunar_actions_with_cmd(&["/opt/My Apps/100%/konvert".to_string()], &ids);
        assert!(xml.contains("&apos;/opt/My Apps/100%%/konvert&apos;"));
        assert!(xml.contains("<unique-id>konvert-quick-convert</unique-id>"));
        assert!(xml.contains("<unique-id>konvert-batch-add</unique-id>"));
        assert!(xml.contains("<submenu>Konvert/Compress</submenu>"));
        assert!(xml.contains("<submenu>Konvert/Convert</submenu>"));
        assert!(xml.contains("<submenu>Konvert/Rotate &amp; Flip</submenu>"));
        assert!(xml.contains("<submenu>Konvert/Transform</submenu>"));
        assert!(xml.contains("<submenu>Konvert/Extract</submenu>"));
        assert!(xml.contains("<submenu>Konvert/Tools</submenu>"));
        assert!(xml.contains("<patterns>*.pdf;*.PDF</patterns>\n    <other-files/>"));
        assert!(xml.contains("<patterns>*.udf;*.UDF</patterns>\n    <other-files/>"));
        assert!(xml.contains("<patterns>*.docx;*.DOCX</patterns>\n    <other-files/>"));
        assert!(!xml.contains("*.doc;"));
        assert!(xml.contains(
            "<patterns>*.srt;*.SRT;*.vtt;*.VTT</patterns>\n    <text-files/>\n    <other-files/>"
        ));
        assert!(xml.contains(
            "<patterns>*.pdf;*.PDF</patterns>\n    <range>2-</range>\n    <other-files/>"
        ));

        let mp3_block = xml
            .split("<unique-id>konvert-to_mp3</unique-id>")
            .nth(1)
            .unwrap()
            .split("</action>")
            .next()
            .unwrap();
        assert!(mp3_block.contains("<audio-files/>"));
        assert!(!mp3_block.contains("<video-files/>"));
    }

    #[test]
    fn test_generate_thunar_actions_localizes_it_zh_ja() {
        let ids = vec!["to_webp".to_string()];
        let it_xml = generate_thunar_actions_with_cmd_and_lang(
            &["/usr/bin/konvert".to_string()],
            &ids,
            crate::i18n::Language::It,
        );
        assert!(it_xml.contains("<name>Converti con opzioni...</name>"));
        assert!(it_xml.contains("<name>Converti in WebP</name>"));
        assert!(it_xml.contains("<submenu>Konvert/Converti</submenu>"));

        let zh_xml = generate_thunar_actions_with_cmd_and_lang(
            &["/usr/bin/konvert".to_string()],
            &ids,
            crate::i18n::Language::Zh,
        );
        assert!(zh_xml.contains("<name>使用选项转换...</name>"));
        assert!(zh_xml.contains("<name>转换为 WebP</name>"));
        assert!(zh_xml.contains("<submenu>Konvert/转换</submenu>"));

        let ja_xml = generate_thunar_actions_with_cmd_and_lang(
            &["/usr/bin/konvert".to_string()],
            &ids,
            crate::i18n::Language::Ja,
        );
        assert!(ja_xml.contains("<name>オプションを指定して変換...</name>"));
        assert!(ja_xml.contains("<name>WebP に変換</name>"));
        assert!(ja_xml.contains("<submenu>Konvert/変換</submenu>"));
    }

    #[test]
    fn test_strip_konvert_actions_no_blank_line_leak_and_preserves_comments() {
        let with_comment = r#"<?xml version="1.0" encoding="UTF-8"?>
<actions>
  <!-- <action><unique-id>konvert-in-comment</unique-id></action> -->
  <!-- unfinished <action> inside comment -->
  <action>
    <icon>utilities-terminal</icon>
    <name>User Action</name>
    <unique-id>user-1</unique-id>
    <command>true</command>
    <patterns>*</patterns>
  </action>
  <action>
    <icon>konvert-image</icon>
    <name>WebP</name>
    <unique-id>konvert-webp</unique-id>
    <command>/usr/bin/konvert -t webp %F</command>
    <patterns>*</patterns>
    <image-files/>
  </action>
  <action>
    <icon>konvert-audio</icon>
    <name>MP3</name>
    <unique-id>konvert-mp3</unique-id>
    <command>/usr/bin/konvert -t mp3 %F</command>
    <patterns>*</patterns>
    <audio-files/>
  </action>
</actions>
"#;
        let cleaned = strip_konvert_actions(with_comment);
        assert!(
            cleaned.contains("<!-- <action><unique-id>konvert-in-comment</unique-id></action> -->")
        );
        assert!(cleaned.contains("<!-- unfinished <action> inside comment -->"));
        assert!(cleaned.contains("<unique-id>user-1</unique-id>"));
        assert!(!cleaned.contains("konvert-webp"));
        assert!(!cleaned.contains("konvert-mp3"));
        assert!(
            !cleaned.contains("\n\n"),
            "strip_konvert_actions must not leak blank lines:\n{cleaned}"
        );
    }

    #[test]
    fn test_atomic_write_creates_backup_and_preserves_existing_backup() {
        let dir =
            std::env::temp_dir().join(format!("konvert_test_thunar_bak_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("uca.xml");
        fs::write(&target, FIXTURE).unwrap();

        let cleaned = strip_konvert_actions(FIXTURE);
        atomic_write(&target, &cleaned).unwrap();

        let bak = dir.join("uca.xml.bak");
        assert!(bak.exists(), "existing uca.xml must be backed up");
        assert_eq!(fs::read_to_string(&bak).unwrap(), FIXTURE);
        assert_eq!(fs::read_to_string(&target).unwrap(), cleaned);

        // Second atomic_write must NOT overwrite existing uca.xml.bak
        atomic_write(&target, "<actions></actions>\n").unwrap();
        assert_eq!(fs::read_to_string(&bak).unwrap(), FIXTURE);
        assert_eq!(
            fs::read_to_string(&target).unwrap(),
            "<actions></actions>\n"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
