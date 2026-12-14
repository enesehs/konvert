use super::actions::{ActionDef, MenuGroup};
use crate::formats_generated::MediaCategory;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DolphinMenuOptions {
    pub top_level: bool,
    pub flat_menu: bool,
    pub pinned_actions: Vec<String>,
}

impl DolphinMenuOptions {
    pub fn from_config(cfg: &crate::config::Config) -> Self {
        Self {
            top_level: cfg.context_menu.dolphin_top_level,
            flat_menu: cfg.context_menu.dolphin_flat_menu,
            pinned_actions: cfg.context_menu.pinned_actions.clone(),
        }
    }
}

impl Default for DolphinMenuOptions {
    fn default() -> Self {
        Self {
            top_level: true,
            flat_menu: false,
            pinned_actions: Vec::new(),
        }
    }
}

pub(super) struct CategoryInfo {
    pub(super) key: &'static str,
    pub(super) file_name: &'static str,
    pub(super) mime_types: &'static str,
}

pub(super) const CATEGORIES: &[CategoryInfo] = &[
    CategoryInfo {
        key: MediaCategory::Photos.key(),
        file_name: MediaCategory::Photos.dolphin_desktop_file(),
        mime_types: MediaCategory::Photos.dolphin_mime_types_line(),
    },
    CategoryInfo {
        key: MediaCategory::Videos.key(),
        file_name: MediaCategory::Videos.dolphin_desktop_file(),
        mime_types: MediaCategory::Videos.dolphin_mime_types_line(),
    },
    CategoryInfo {
        key: MediaCategory::Music.key(),
        file_name: MediaCategory::Music.dolphin_desktop_file(),
        mime_types: MediaCategory::Music.dolphin_mime_types_line(),
    },
    CategoryInfo {
        key: MediaCategory::Pdf.key(),
        file_name: MediaCategory::Pdf.dolphin_desktop_file(),
        mime_types: MediaCategory::Pdf.dolphin_mime_types_line(),
    },
    CategoryInfo {
        key: MediaCategory::Udf.key(),
        file_name: MediaCategory::Udf.dolphin_desktop_file(),
        mime_types: MediaCategory::Udf.dolphin_mime_types_line(),
    },
    CategoryInfo {
        key: MediaCategory::Word.key(),
        file_name: MediaCategory::Word.dolphin_desktop_file(),
        mime_types: MediaCategory::Word.dolphin_mime_types_line(),
    },
    CategoryInfo {
        key: MediaCategory::Subtitles.key(),
        file_name: MediaCategory::Subtitles.dolphin_desktop_file(),
        mime_types: MediaCategory::Subtitles.dolphin_mime_types_line(),
    },
];

pub(super) fn format_quick_convert_action(quoted_exec: &str) -> String {
    format!(
        r#"[Desktop Action 00_quickConvert]
Name=Convert with Options...
Name[tr]=Seçeneklerle Dönüştür...
Name[de]=Mit Optionen konvertieren...
Name[fr]=Convertir avec options...
Name[es]=Convertir con opciones...
Name[it]=Converti con opzioni...
Name[ru]=Конвертировать с параметрами...
Name[zh]=使用选项转换...
Name[ja]=オプションを指定して変換...
Icon=konvert-symbolic
Exec={quoted_exec} --quick-convert %F

"#
    )
}

pub(super) fn format_batch_add_action(quoted_exec: &str) -> String {
    format!(
        r#"[Desktop Action 01_batchAdd]
Name=Add to Batch Queue
Name[tr]=Toplu İş Kuyruğuna Ekle
Name[de]=Zur Stapelwarteschlange hinzufügen
Name[fr]=Ajouter à la file de traitement
Name[es]=Añadir a la cola por lotes
Name[it]=Aggiungi alla coda batch
Name[ru]=Добавить в очередь пакетов
Name[zh]=添加到批处理队列
Name[ja]=バッチキューに追加
Icon=konvert-layers
Exec={quoted_exec} --batch-add %F

"#
    )
}

pub(super) fn format_open_settings_action(quoted_exec: &str) -> String {
    format!(
        r#"[Desktop Action 99_openSettings]
Name=Konvert Settings
Name[tr]=Konvert Ayarları
Name[de]=Konvert-Einstellungen
Name[fr]=Paramètres Konvert
Name[es]=Ajustes de Konvert
Name[it]=Impostazioni Konvert
Name[ru]=Настройки Konvert
Name[zh]=Konvert 设置
Name[ja]=Konvert 設定
Icon=konvert-symbolic
Exec={quoted_exec} -s

"#
    )
}

pub(super) fn format_desktop_action(act: &ActionDef, quoted_exec: &str) -> String {
    format!(
        r#"[Desktop Action {action_key}]
Name={name_en}
Name[tr]={name_tr}
Name[de]={name_de}
Name[fr]={name_fr}
Name[es]={name_es}
Name[it]={name_it}
Name[ru]={name_ru}
Name[zh]={name_zh}
Name[ja]={name_ja}
Icon={icon}
Exec={exec} {cmd_args}

"#,
        action_key = act.action_key,
        name_en = act.name_en,
        name_tr = act.name_tr,
        name_de = act.name_de,
        name_fr = act.name_fr,
        name_es = act.name_es,
        name_it = act.name_it,
        name_ru = act.name_ru,
        name_zh = act.name_zh,
        name_ja = act.name_ja,
        icon = act.icon,
        exec = quoted_exec,
        cmd_args = act.cmd_args,
    )
}

pub(super) fn build_grouped_actions(
    actions: &[&'static ActionDef],
) -> (Vec<String>, Vec<&'static ActionDef>) {
    let mut segments = Vec::new();
    let mut ordered = Vec::new();

    for group in MenuGroup::ALL {
        let group_actions: Vec<&'static ActionDef> = actions
            .iter()
            .copied()
            .filter(|a| a.group == *group)
            .collect();
        if group_actions.is_empty() {
            continue;
        }
        let keys: Vec<&str> = group_actions.iter().map(|a| a.action_key).collect();
        segments.push(keys.join(";"));
        ordered.extend(group_actions);
    }

    (segments, ordered)
}

pub(super) fn build_header(
    mime_types: &str,
    actions_line: &str,
    submenu: Option<&str>,
    top_level: bool,
    min_urls: Option<u32>,
) -> String {
    let mut header = format!(
        "[Desktop Entry]\nType=Service\nX-KDE-ServiceTypes=KonqPopupMenu/Plugin\nMimeType={mime_types}\nActions={actions_line}\nIcon=konvert-symbolic\n"
    );
    if let Some(sub) = submenu {
        header.push_str(&format!("X-KDE-Submenu={sub}\n"));
    }
    if top_level {
        header.push_str("X-KDE-Priority=TopLevel\n");
    }
    if let Some(min) = min_urls {
        header.push_str(&format!("X-KDE-MinNumberOfUrls={min}\n"));
    }
    header.push('\n');
    header
}
