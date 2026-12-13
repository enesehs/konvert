use super::actions::{ActionDef, MenuGroup};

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
        key: "photos",
        file_name: "konvert_photos.desktop",
        mime_types: "image/png;image/jpeg;image/webp;image/bmp;image/svg+xml;image/x-icon;image/vnd.microsoft.icon;image/tiff;image/avif;image/jxl;image/qoi;image/heic;image/heif;image/gif;",
    },
    CategoryInfo {
        key: "videos",
        file_name: "konvert_videos.desktop",
        mime_types: "video/mp4;video/webm;video/x-matroska;video/avi;video/quicktime;video/x-msvideo;video/x-flv;video/mp2t;video/x-ms-wmv;video/x-m4v;video/3gpp;video/3gpp2;",
    },
    CategoryInfo {
        key: "music",
        file_name: "konvert_music.desktop",
        mime_types: "audio/mpeg;audio/x-wav;audio/wav;audio/flac;audio/ogg;audio/opus;audio/mp4;audio/aac;audio/x-m4a;audio/x-ms-wma;audio/x-aiff;audio/x-opus+ogg;audio/x-vorbis+ogg;",
    },
    CategoryInfo {
        key: "pdf",
        file_name: "konvert_pdf.desktop",
        mime_types: "application/pdf;",
    },
    CategoryInfo {
        key: "udf",
        file_name: "konvert_udf.desktop",
        mime_types: "application/x-udf;",
    },
    CategoryInfo {
        key: "word",
        file_name: "konvert_word.desktop",
        mime_types: "application/vnd.openxmlformats-officedocument.wordprocessingml.document;",
    },
    CategoryInfo {
        key: "subtitles",
        file_name: "konvert_subtitles.desktop",
        mime_types: "application/x-subrip;text/vtt;",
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
Name[ru]=Конвертировать с параметрами...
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
Name[ru]=Добавить в очередь пакетов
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
Name[ru]=Настройки Konvert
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
Name[ru]={name_ru}
Icon={icon}
Exec={exec} {cmd_args}

"#,
        action_key = act.action_key,
        name_en = act.name_en,
        name_tr = act.name_tr,
        name_de = act.name_de,
        name_fr = act.name_fr,
        name_es = act.name_es,
        name_ru = act.name_ru,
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
