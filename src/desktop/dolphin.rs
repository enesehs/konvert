use anyhow::{Context, Result};
use directories::BaseDirs;
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static STAGING_COUNTER: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuGroup {
    Convert,
    Compress,
    RotateFlip,
    Transform,
    Extract,
    Tools,
}

impl MenuGroup {
    pub const ALL: &'static [MenuGroup] = &[
        MenuGroup::Convert,
        MenuGroup::Compress,
        MenuGroup::RotateFlip,
        MenuGroup::Transform,
        MenuGroup::Extract,
        MenuGroup::Tools,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            MenuGroup::Convert => "Convert",
            MenuGroup::Compress => "Compress",
            MenuGroup::RotateFlip => "Rotate & Flip",
            MenuGroup::Transform => "Transform",
            MenuGroup::Extract => "Extract",
            MenuGroup::Tools => "Tools",
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            MenuGroup::Convert => "convert",
            MenuGroup::Compress => "compress",
            MenuGroup::RotateFlip => "rotate-flip",
            MenuGroup::Transform => "transform",
            MenuGroup::Extract => "extract",
            MenuGroup::Tools => "tools",
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            MenuGroup::Convert => "konvert-zap",
            MenuGroup::Compress => "konvert-compress",
            MenuGroup::RotateFlip => "konvert-scaling",
            MenuGroup::Transform => "konvert-monitor",
            MenuGroup::Extract => "konvert-folder",
            MenuGroup::Tools => "konvert-shield",
        }
    }
}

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

pub struct ActionDef {
    pub id: &'static str,
    pub action_key: &'static str,
    pub category: &'static str, // "photos", "videos", "music", "pdf", "udf", "word", "subtitles"
    pub group: MenuGroup,
    pub name_en: &'static str,
    pub name_tr: &'static str,
    pub name_de: &'static str,
    pub name_fr: &'static str,
    pub name_es: &'static str,
    pub name_ru: &'static str,
    pub icon: &'static str,
    pub cmd_args: &'static str,
    pub default_enabled: bool,
    pub min_urls: Option<u32>,
}

pub const ALL_ACTIONS: &[ActionDef] = &[
    // PHOTOS - Core Optimization & Privacy (Default Enabled)
    ActionDef {
        id: "compress_photo",
        action_key: "01_compressPhoto",
        category: "photos",
        group: MenuGroup::Compress,
        name_en: "Compress Image",
        name_tr: "Görseli Sıkıştır",
        name_de: "Bild komprimieren",
        name_fr: "Compresser l'image",
        name_es: "Comprimir imagen",
        name_ru: "Сжать изображение",
        icon: "konvert-compress",
        cmd_args: "-t compress %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "web_opt",
        action_key: "02_webOpt",
        category: "photos",
        group: MenuGroup::Compress,
        name_en: "Optimize for Web",
        name_tr: "Web İçin Optimize Et",
        name_de: "Für Web optimieren",
        name_fr: "Optimiser pour le Web",
        name_es: "Optimizar para la Web",
        name_ru: "Оптимизировать для веба",
        icon: "konvert-globe",
        cmd_args: "-t web_opt %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "strip_metadata",
        action_key: "03_stripMetadata",
        category: "photos",
        group: MenuGroup::Tools,
        name_en: "Strip Metadata",
        name_tr: "Metadata Temizle",
        name_de: "Metadaten entfernen",
        name_fr: "Supprimer les métadonnées",
        name_es: "Eliminar metadatos",
        name_ru: "Удалить метаданные",
        icon: "konvert-shield",
        cmd_args: "-t strip-metadata %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "resize_1080p",
        action_key: "04_resize1080p",
        category: "photos",
        group: MenuGroup::Transform,
        name_en: "Resize to 1080p",
        name_tr: "1080p'ye Ölçekle",
        name_de: "Auf 1080p skalieren",
        name_fr: "Redimensionner en 1080p",
        name_es: "Escalar a 1080p",
        name_ru: "Изменить размер до 1080p",
        icon: "konvert-monitor",
        cmd_args: "-t resize_1080p %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "merge_to_pdf",
        action_key: "05_mergeToPDF",
        category: "photos",
        group: MenuGroup::Tools,
        name_en: "Merge to PDF",
        name_tr: "PDF Olarak Birleştir",
        name_de: "In ein PDF zusammenführen",
        name_fr: "Fusionner en un seul PDF",
        name_es: "Combinar en un solo PDF",
        name_ru: "Объединить в PDF",
        icon: "konvert-layers",
        cmd_args: "--merge-pdf %F",
        default_enabled: true,
        min_urls: None,
    },
    // PHOTOS - Core Popular Formats (Default Enabled)
    ActionDef {
        id: "to_webp",
        action_key: "06_toWebP",
        category: "photos",
        group: MenuGroup::Convert,
        name_en: "Convert to WebP",
        name_tr: "WebP'ye Dönüştür",
        name_de: "In WebP umwandeln",
        name_fr: "Convertir en WebP",
        name_es: "Convertir a WebP",
        name_ru: "Конвертировать в WebP",
        icon: "konvert-image",
        cmd_args: "-t webp %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "to_jpg",
        action_key: "07_toJPG",
        category: "photos",
        group: MenuGroup::Convert,
        name_en: "Convert to JPG",
        name_tr: "JPG'ye Dönüştür",
        name_de: "In JPG umwandeln",
        name_fr: "Convertir en JPG",
        name_es: "Convertir a JPG",
        name_ru: "Конвертировать в JPG",
        icon: "konvert-image",
        cmd_args: "-t jpg %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "to_png",
        action_key: "08_toPNG",
        category: "photos",
        group: MenuGroup::Convert,
        name_en: "Convert to PNG",
        name_tr: "PNG'ye Dönüştür",
        name_de: "In PNG umwandeln",
        name_fr: "Convertir en PNG",
        name_es: "Convertir a PNG",
        name_ru: "Конвертировать в PNG",
        icon: "konvert-image",
        cmd_args: "-t png %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "to_avif",
        action_key: "09_toAVIF",
        category: "photos",
        group: MenuGroup::Convert,
        name_en: "Convert to AVIF",
        name_tr: "AVIF'e Dönüştür",
        name_de: "In AVIF umwandeln",
        name_fr: "Convertir en AVIF",
        name_es: "Convertir a AVIF",
        name_ru: "Конвертировать в AVIF",
        icon: "konvert-image",
        cmd_args: "-t avif %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "to_jxl",
        action_key: "10_toJXL",
        category: "photos",
        group: MenuGroup::Convert,
        name_en: "Convert to JXL",
        name_tr: "JXL'e Dönüştür",
        name_de: "In JXL umwandeln",
        name_fr: "Convertir en JXL",
        name_es: "Convertir a JXL",
        name_ru: "Конвертировать в JXL",
        icon: "konvert-image",
        cmd_args: "-t jxl %F",
        default_enabled: true,
        min_urls: None,
    },
    // PHOTOS - Opt-in Niche Formats & Presets (Toggleable in Settings)
    ActionDef {
        id: "to_svg",
        action_key: "11_toSVG",
        category: "photos",
        group: MenuGroup::Convert,
        name_en: "Trace to SVG",
        name_tr: "SVG'ye Vektörleştir",
        name_de: "In SVG vektorisieren",
        name_fr: "Vectoriser en SVG",
        name_es: "Vectorizar a SVG",
        name_ru: "Трассировать в SVG",
        icon: "konvert-image",
        cmd_args: "-t svg %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "to_ico",
        action_key: "12_toICO",
        category: "photos",
        group: MenuGroup::Convert,
        name_en: "Convert to ICO",
        name_tr: "ICO'ya Dönüştür",
        name_de: "In ICO umwandeln",
        name_fr: "Convertir en ICO",
        name_es: "Convertir a ICO",
        name_ru: "Конвертировать в ICO",
        icon: "konvert-image",
        cmd_args: "-t ico %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "to_heic",
        action_key: "13_toHEIC",
        category: "photos",
        group: MenuGroup::Convert,
        name_en: "Convert to HEIC",
        name_tr: "HEIC'e Dönüştür",
        name_de: "In HEIC umwandeln",
        name_fr: "Convertir en HEIC",
        name_es: "Convertir a HEIC",
        name_ru: "Конвертировать в HEIC",
        icon: "konvert-image",
        cmd_args: "-t heic %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "to_bmp",
        action_key: "14_toBMP",
        category: "photos",
        group: MenuGroup::Convert,
        name_en: "Convert to BMP",
        name_tr: "BMP'ye Dönüştür",
        name_de: "In BMP umwandeln",
        name_fr: "Convertir en BMP",
        name_es: "Convertir a BMP",
        name_ru: "Конвертировать в BMP",
        icon: "konvert-image",
        cmd_args: "-t bmp %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "to_jxl_lossless",
        action_key: "15_toJXLLossless",
        category: "photos",
        group: MenuGroup::Convert,
        name_en: "Convert to Lossless JXL",
        name_tr: "Kayıpsız JXL'e Dönüştür",
        name_de: "In JXL umwandeln (Verlustfrei)",
        name_fr: "Convertir en JXL (Sans perte)",
        name_es: "Convertir a JXL (Sin pérdidas)",
        name_ru: "Конвертировать в JXL (без потерь)",
        icon: "konvert-image",
        cmd_args: "-t jxl --lossless %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "resize_50",
        action_key: "16_resize50",
        category: "photos",
        group: MenuGroup::Transform,
        name_en: "Resize 50%",
        name_tr: "%50 Küçült",
        name_de: "Um 50 % verkleinern",
        name_fr: "Redimensionner de 50 %",
        name_es: "Redimensionar al 50%",
        name_ru: "Уменьшить на 50%",
        icon: "konvert-scaling",
        cmd_args: "-t resize_50 %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "discord_20mb_photo",
        action_key: "17_discord20MBPhoto",
        category: "photos",
        group: MenuGroup::Compress,
        name_en: "Compress for Discord (20 MB)",
        name_tr: "Discord İçin Sıkıştır (20 MB)",
        name_de: "Für Discord komprimieren (20 MB)",
        name_fr: "Compresser pour Discord (20 Mo)",
        name_es: "Comprimir para Discord (20 MB)",
        name_ru: "Сжать для Discord (20 МБ)",
        icon: "konvert-mail",
        cmd_args: "-t discord_20mb %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "email_25mb_photo",
        action_key: "18_email25MBPhoto",
        category: "photos",
        group: MenuGroup::Compress,
        name_en: "Compress for Email (25 MB)",
        name_tr: "E-Posta İçin Sıkıştır (25 MB)",
        name_de: "Für E-Mail komprimieren (25 MB)",
        name_fr: "Compresser pour e-mail (25 Mo)",
        name_es: "Comprimir para correo (25 MB)",
        name_ru: "Сжать для эл. почты (25 МБ)",
        icon: "konvert-mail",
        cmd_args: "-t email_25mb %F",
        default_enabled: false,
        min_urls: None,
    },
    // PHOTOS - Rotate & Flip (v0.6.0)
    ActionDef {
        id: "rotate_90",
        action_key: "19_rotate90",
        category: "photos",
        group: MenuGroup::RotateFlip,
        name_en: "Rotate 90° Right",
        name_tr: "90° Sağa Döndür",
        name_de: "Um 90° nach rechts drehen",
        name_fr: "Pivoter de 90° à droite",
        name_es: "Rotar 90° a la derecha",
        name_ru: "Повернуть на 90° вправо",
        icon: "konvert-scaling",
        cmd_args: "-t rotate-90 %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "rotate_270",
        action_key: "20_rotate270",
        category: "photos",
        group: MenuGroup::RotateFlip,
        name_en: "Rotate 90° Left",
        name_tr: "90° Sola Döndür",
        name_de: "Um 90° nach links drehen",
        name_fr: "Pivoter de 90° à gauche",
        name_es: "Rotar 90° a la izquierda",
        name_ru: "Повернуть на 90° влево",
        icon: "konvert-scaling",
        cmd_args: "-t rotate-270 %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "rotate_180",
        action_key: "21_rotate180",
        category: "photos",
        group: MenuGroup::RotateFlip,
        name_en: "Rotate 180°",
        name_tr: "180° Döndür",
        name_de: "Um 180° drehen",
        name_fr: "Pivoter de 180°",
        name_es: "Rotar 180°",
        name_ru: "Повернуть на 180°",
        icon: "konvert-scaling",
        cmd_args: "-t rotate-180 %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "flip_h",
        action_key: "22_flipH",
        category: "photos",
        group: MenuGroup::RotateFlip,
        name_en: "Flip Horizontal",
        name_tr: "Yatay Çevir",
        name_de: "Horizontal spiegeln",
        name_fr: "Retourner horizontalement",
        name_es: "Voltear horizontalmente",
        name_ru: "Отразить по горизонтали",
        icon: "konvert-scaling",
        cmd_args: "-t flip-h %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "flip_v",
        action_key: "23_flipV",
        category: "photos",
        group: MenuGroup::RotateFlip,
        name_en: "Flip Vertical",
        name_tr: "Dikey Çevir",
        name_de: "Vertikal spiegeln",
        name_fr: "Retourner verticalement",
        name_es: "Voltear verticalmente",
        name_ru: "Отразить по вертикали",
        icon: "konvert-scaling",
        cmd_args: "-t flip-v %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "decode_qr",
        action_key: "24_decodeQR",
        category: "photos",
        group: MenuGroup::Tools,
        name_en: "Decode QR Code",
        name_tr: "QR Kodu Çöz",
        name_de: "QR-Code dekodieren",
        name_fr: "Décoder le code QR",
        name_es: "Decodificar código QR",
        name_ru: "Распознать QR-код",
        icon: "konvert-shield",
        cmd_args: "-t decode-qr %F",
        default_enabled: false,
        min_urls: None,
    },
    // VIDEOS
    ActionDef {
        id: "compress_video",
        action_key: "01_compressVideo",
        category: "videos",
        group: MenuGroup::Compress,
        name_en: "Compress Video",
        name_tr: "Videoyu Sıkıştır",
        name_de: "Video komprimieren",
        name_fr: "Compresser la vidéo",
        name_es: "Comprimir video",
        name_ru: "Сжать видео",
        icon: "konvert-compress",
        cmd_args: "-t compress %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "discord_20mb_video",
        action_key: "02_discord20MBVideo",
        category: "videos",
        group: MenuGroup::Compress,
        name_en: "Compress for Discord (20 MB)",
        name_tr: "Discord İçin Sıkıştır (20 MB)",
        name_de: "Für Discord komprimieren (20 MB)",
        name_fr: "Compresser pour Discord (20 Mo)",
        name_es: "Comprimir para Discord (20 MB)",
        name_ru: "Сжать для Discord (20 МБ)",
        icon: "konvert-mail",
        cmd_args: "-t discord_20mb %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "email_25mb_video",
        action_key: "03_email25MBVideo",
        category: "videos",
        group: MenuGroup::Compress,
        name_en: "Compress for Email (25 MB)",
        name_tr: "E-Posta İçin Sıkıştır (25 MB)",
        name_de: "Für E-Mail komprimieren (25 MB)",
        name_fr: "Compresser pour e-mail (25 Mo)",
        name_es: "Comprimir para correo (25 MB)",
        name_ru: "Сжать для эл. почты (25 МБ)",
        icon: "konvert-mail",
        cmd_args: "-t email_25mb %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "strip_metadata_video",
        action_key: "04_stripMetadataVideo",
        category: "videos",
        group: MenuGroup::Tools,
        name_en: "Strip Metadata",
        name_tr: "Metadata Temizle",
        name_de: "Metadaten entfernen",
        name_fr: "Supprimer les métadonnées",
        name_es: "Eliminar metadatos",
        name_ru: "Удалить метаданные",
        icon: "konvert-shield",
        cmd_args: "-t strip-metadata %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "extract_audio",
        action_key: "05_extractAudio",
        category: "videos",
        group: MenuGroup::Extract,
        name_en: "Extract Audio",
        name_tr: "Videodan Sesi Ayıkla",
        name_de: "Audio extrahieren",
        name_fr: "Extraire l'audio",
        name_es: "Extraer audio",
        name_ru: "Извлечь аудио",
        icon: "konvert-audio",
        cmd_args: "-t extract-audio %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "to_mp4",
        action_key: "06_toMP4",
        category: "videos",
        group: MenuGroup::Convert,
        name_en: "Convert to MP4",
        name_tr: "MP4'e Dönüştür",
        name_de: "In MP4 umwandeln",
        name_fr: "Convertir en MP4",
        name_es: "Convertir a MP4",
        name_ru: "Конвертировать в MP4",
        icon: "konvert-video",
        cmd_args: "-t mp4 %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "to_av1",
        action_key: "07_toAV1",
        category: "videos",
        group: MenuGroup::Convert,
        name_en: "Convert to AV1",
        name_tr: "AV1'e Dönüştür",
        name_de: "In AV1 umwandeln",
        name_fr: "Convertir en AV1",
        name_es: "Convertir a AV1",
        name_ru: "Конвертировать в AV1",
        icon: "konvert-video",
        cmd_args: "-t av1 %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "to_webm",
        action_key: "08_toWebM",
        category: "videos",
        group: MenuGroup::Convert,
        name_en: "Convert to WebM",
        name_tr: "WebM'ye Dönüştür",
        name_de: "In WebM umwandeln",
        name_fr: "Convertir en WebM",
        name_es: "Convertir a WebM",
        name_ru: "Конвертировать в WebM",
        icon: "konvert-video",
        cmd_args: "-t webm %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "to_mkv",
        action_key: "09_toMKV",
        category: "videos",
        group: MenuGroup::Convert,
        name_en: "Convert to MKV",
        name_tr: "MKV'ye Dönüştür",
        name_de: "In MKV umwandeln",
        name_fr: "Convertir en MKV",
        name_es: "Convertir a MKV",
        name_ru: "Конвертировать в MKV",
        icon: "konvert-video",
        cmd_args: "-t mkv %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "to_gif",
        action_key: "10_toGIF",
        category: "videos",
        group: MenuGroup::Convert,
        name_en: "Convert to GIF",
        name_tr: "GIF'e Dönüştür",
        name_de: "In GIF umwandeln",
        name_fr: "Convertir en GIF",
        name_es: "Convertir a GIF",
        name_ru: "Конвертировать в GIF",
        icon: "konvert-video",
        cmd_args: "-t gif %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "extract_frames",
        action_key: "11_extractFrames",
        category: "videos",
        group: MenuGroup::Extract,
        name_en: "Export Frames",
        name_tr: "Kareleri Klasöre Aktar",
        name_de: "Frames in Ordner exportieren",
        name_fr: "Exporter les images vers un dossier",
        name_es: "Exportar fotogramas a carpeta",
        name_ru: "Экспортировать кадры",
        icon: "konvert-folder",
        cmd_args: "--extract-frames %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "to_3gp",
        action_key: "12_to3GP",
        category: "videos",
        group: MenuGroup::Convert,
        name_en: "Convert to 3GP",
        name_tr: "3GP'ye Dönüştür",
        name_de: "In 3GP umwandeln",
        name_fr: "Convertir en 3GP",
        name_es: "Convertir a 3GP",
        name_ru: "Конвертировать в 3GP",
        icon: "konvert-video",
        cmd_args: "-t 3gp %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "remove_audio",
        action_key: "13_removeAudio",
        category: "videos",
        group: MenuGroup::Transform,
        name_en: "Remove Audio Track",
        name_tr: "Ses İzini Kaldır",
        name_de: "Audiospur entfernen",
        name_fr: "Supprimer la piste audio",
        name_es: "Eliminar pista de audio",
        name_ru: "Удалить аудиодорожку",
        icon: "konvert-video",
        cmd_args: "-t remove-audio %F",
        default_enabled: false,
        min_urls: None,
    },
    // MUSIC / AUDIO
    ActionDef {
        id: "to_mp3",
        action_key: "01_toMP3",
        category: "music",
        group: MenuGroup::Convert,
        name_en: "Convert to MP3",
        name_tr: "MP3'e Dönüştür",
        name_de: "In MP3 umwandeln",
        name_fr: "Convertir en MP3",
        name_es: "Convertir a MP3",
        name_ru: "Конвертировать в MP3",
        icon: "konvert-audio",
        cmd_args: "-t mp3 %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "to_opus",
        action_key: "02_toOpus",
        category: "music",
        group: MenuGroup::Convert,
        name_en: "Convert to Opus",
        name_tr: "Opus'a Dönüştür",
        name_de: "In Opus umwandeln",
        name_fr: "Convertir en Opus",
        name_es: "Convertir a Opus",
        name_ru: "Конвертировать в Opus",
        icon: "konvert-audio",
        cmd_args: "-t opus %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "to_flac",
        action_key: "03_toFLAC",
        category: "music",
        group: MenuGroup::Convert,
        name_en: "Convert to FLAC",
        name_tr: "FLAC'a Dönüştür",
        name_de: "In FLAC umwandeln",
        name_fr: "Convertir en FLAC",
        name_es: "Convertir a FLAC",
        name_ru: "Конвертировать в FLAC",
        icon: "konvert-audio",
        cmd_args: "-t flac %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "to_wav",
        action_key: "04_toWAV",
        category: "music",
        group: MenuGroup::Convert,
        name_en: "Convert to WAV",
        name_tr: "WAV'a Dönüştür",
        name_de: "In WAV umwandeln",
        name_fr: "Convertir en WAV",
        name_es: "Convertir a WAV",
        name_ru: "Конвертировать в WAV",
        icon: "konvert-audio",
        cmd_args: "-t wav %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "to_ogg",
        action_key: "05_toOGG",
        category: "music",
        group: MenuGroup::Convert,
        name_en: "Convert to OGG",
        name_tr: "OGG'ye Dönüştür",
        name_de: "In OGG umwandeln",
        name_fr: "Convertir en OGG",
        name_es: "Convertir a OGG",
        name_ru: "Конвертировать в OGG",
        icon: "konvert-audio",
        cmd_args: "-t ogg %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "to_aac",
        action_key: "06_toAAC",
        category: "music",
        group: MenuGroup::Convert,
        name_en: "Convert to AAC",
        name_tr: "AAC'ye Dönüştür",
        name_de: "In AAC umwandeln",
        name_fr: "Convertir en AAC",
        name_es: "Convertir a AAC",
        name_ru: "Конвертировать в AAC",
        icon: "konvert-audio",
        cmd_args: "-t aac %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "to_m4a",
        action_key: "07_toM4A",
        category: "music",
        group: MenuGroup::Convert,
        name_en: "Convert to M4A",
        name_tr: "M4A'ya Dönüştür",
        name_de: "In M4A umwandeln",
        name_fr: "Convertir en M4A",
        name_es: "Convertir a M4A",
        name_ru: "Конвертировать в M4A",
        icon: "konvert-audio",
        cmd_args: "-t m4a %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "audio_to_video",
        action_key: "08_audioToVideo",
        category: "music",
        group: MenuGroup::Convert,
        name_en: "Convert to Video",
        name_tr: "Videoya Dönüştür",
        name_de: "In Video umwandeln",
        name_fr: "Convertir en vidéo",
        name_es: "Convertir a video",
        name_ru: "Конвертировать в видео",
        icon: "konvert-video",
        cmd_args: "-t audio-to-video %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "normalize_audio",
        action_key: "09_normalizeAudio",
        category: "music",
        group: MenuGroup::Transform,
        name_en: "Normalize Volume",
        name_tr: "Ses Seviyesini Dengele",
        name_de: "Lautstärke normalisieren",
        name_fr: "Normaliser le volume",
        name_es: "Normalizar volumen",
        name_ru: "Нормализовать громкость",
        icon: "konvert-audio",
        cmd_args: "-t normalize %F",
        default_enabled: false,
        min_urls: None,
    },
    // DOCUMENTS - PDF
    ActionDef {
        id: "compress_doc",
        action_key: "01_compressDoc",
        category: "pdf",
        group: MenuGroup::Compress,
        name_en: "Compress PDF",
        name_tr: "PDF Sıkıştır",
        name_de: "PDF komprimieren",
        name_fr: "Compresser le PDF",
        name_es: "Comprimir PDF",
        name_ru: "Сжать PDF",
        icon: "konvert-compress",
        cmd_args: "-t compress %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "pdf_to_images",
        action_key: "02_pdfToImages",
        category: "pdf",
        group: MenuGroup::Extract,
        name_en: "Extract Pages to PNG",
        name_tr: "Sayfaları PNG'ye Çıkar",
        name_de: "Seiten als PNG extrahieren",
        name_fr: "Extraire les pages en PNG",
        name_es: "Extraer páginas a PNG",
        name_ru: "Извлечь страницы в PNG",
        icon: "konvert-image",
        cmd_args: "-t png %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "split_pdf",
        action_key: "03_splitPDF",
        category: "pdf",
        group: MenuGroup::Extract,
        name_en: "Split PDF Pages",
        name_tr: "PDF Sayfalarını Ayır",
        name_de: "PDF-Seiten aufteilen",
        name_fr: "Diviser les pages PDF",
        name_es: "Dividir páginas PDF",
        name_ru: "Разделить PDF по страницам",
        icon: "konvert-document",
        cmd_args: "-t split-pdf %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "merge_pdfs",
        action_key: "04_mergePDFs",
        category: "pdf",
        group: MenuGroup::Tools,
        name_en: "Merge PDFs",
        name_tr: "PDF'leri Birleştir",
        name_de: "PDFs zusammenführen",
        name_fr: "Fusionner les PDF",
        name_es: "Combinar PDFs",
        name_ru: "Объединить PDF",
        icon: "konvert-layers",
        cmd_args: "--merge-pdf %F",
        default_enabled: true,
        min_urls: Some(2),
    },
    // DOCUMENTS - UDF
    ActionDef {
        id: "udf_to_pdf",
        action_key: "01_udfToPDF",
        category: "udf",
        group: MenuGroup::Convert,
        name_en: "Convert UDF to PDF",
        name_tr: "UDF'i PDF'e Dönüştür",
        name_de: "UDF in PDF umwandeln",
        name_fr: "Convertir UDF en PDF",
        name_es: "Convertir UDF a PDF",
        name_ru: "Конвертировать UDF в PDF",
        icon: "konvert-document",
        cmd_args: "-t pdf %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "udf_to_txt",
        action_key: "02_udfToTXT",
        category: "udf",
        group: MenuGroup::Convert,
        name_en: "Convert UDF to Text",
        name_tr: "UDF'i Metne Dönüştür",
        name_de: "UDF in Text umwandeln",
        name_fr: "Convertir UDF en Texte",
        name_es: "Convertir UDF a Texto",
        name_ru: "Конвертировать UDF в текст",
        icon: "konvert-document",
        cmd_args: "-t txt %F",
        default_enabled: false,
        min_urls: None,
    },
    // DOCUMENTS - WORD
    ActionDef {
        id: "docx_to_pdf",
        action_key: "01_docxToPDF",
        category: "word",
        group: MenuGroup::Convert,
        name_en: "Convert DOCX to PDF",
        name_tr: "DOCX'i PDF'e Dönüştür",
        name_de: "DOCX in PDF umwandeln",
        name_fr: "Convertir DOCX en PDF",
        name_es: "Convertir DOCX a PDF",
        name_ru: "Конвертировать DOCX в PDF",
        icon: "konvert-document",
        cmd_args: "-t pdf %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "docx_to_txt",
        action_key: "02_docxToTXT",
        category: "word",
        group: MenuGroup::Convert,
        name_en: "Convert DOCX to Text",
        name_tr: "DOCX'i Metne Dönüştür",
        name_de: "DOCX in Text umwandeln",
        name_fr: "Convertir DOCX en Texte",
        name_es: "Convertir DOCX a Texto",
        name_ru: "Конвертировать DOCX в текст",
        icon: "konvert-document",
        cmd_args: "-t txt %F",
        default_enabled: true,
        min_urls: None,
    },
    // SUBTITLES
    ActionDef {
        id: "sub_to_txt",
        action_key: "01_subToTXT",
        category: "subtitles",
        group: MenuGroup::Extract,
        name_en: "Extract Subtitle Text",
        name_tr: "Altyazı Metnini Çıkar",
        name_de: "Untertiteltext extrahieren",
        name_fr: "Extraire le texte des sous-titres",
        name_es: "Extraer texto de subtítulos",
        name_ru: "Извлечь текст из субтитров",
        icon: "konvert-document",
        cmd_args: "-t txt %F",
        default_enabled: true,
        min_urls: None,
    },
    ActionDef {
        id: "sub_to_srt",
        action_key: "02_subToSRT",
        category: "subtitles",
        group: MenuGroup::Convert,
        name_en: "Convert to SRT",
        name_tr: "SRT'ye Dönüştür",
        name_de: "In SRT umwandeln",
        name_fr: "Convertir en SRT",
        name_es: "Convertir a SRT",
        name_ru: "Конвертировать в SRT",
        icon: "konvert-document",
        cmd_args: "-t srt %F",
        default_enabled: false,
        min_urls: None,
    },
    ActionDef {
        id: "sub_to_vtt",
        action_key: "03_subToVTT",
        category: "subtitles",
        group: MenuGroup::Convert,
        name_en: "Convert to VTT",
        name_tr: "VTT'ye Dönüştür",
        name_de: "In VTT umwandeln",
        name_fr: "Convertir en VTT",
        name_es: "Convertir a VTT",
        name_ru: "Конвертировать в VTT",
        icon: "konvert-document",
        cmd_args: "-t vtt %F",
        default_enabled: false,
        min_urls: None,
    },
];

/// Nautilus/Thunar gibi basit entegrasyonlarda sunulan ortak action kümesi.
/// Tek kaynak: `ALL_ACTIONS` (isim, ikon ve komutlar oradan gelir).
pub const QUICK_ACTION_IDS: &[&str] = &[
    "to_webp", "to_png", "to_jpg", "to_avif", "to_mp3", "to_opus", "to_flac", "to_gif",
];

pub fn find_action(id: &str) -> Option<&'static ActionDef> {
    ALL_ACTIONS.iter().find(|action| action.id == id)
}

const DOLPHIN_PLUGIN_FILENAME: &str = "konvertfileitemaction.so";

const SYSTEM_DOLPHIN_PLUGIN_PATHS: &[&str] = &[
    "/usr/lib/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
    "/usr/lib64/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
    "/usr/lib/x86_64-linux-gnu/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
    "/usr/lib/aarch64-linux-gnu/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
    "/usr/local/lib/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
    "/usr/local/lib64/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
    "/usr/local/lib/x86_64-linux-gnu/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
    "/usr/local/lib/aarch64-linux-gnu/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so",
];

const SYSTEM_LEGACY_SERVICE_MENU_SENTINEL: &str =
    "/usr/share/kio/servicemenus/konvert_photos.desktop";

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

fn resolve_dolphin_native_plugin_path(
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

pub(crate) fn has_legacy_system_service_menus() -> bool {
    Path::new(SYSTEM_LEGACY_SERVICE_MENU_SENTINEL).exists()
}

fn remove_konvert_desktop_files_in_dir(dir: &Path) -> bool {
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
    let base_dirs = BaseDirs::new().context("Kullanıcı ev dizini bulunamadı")?;
    let path = base_dirs.data_local_dir().join("kio").join("servicemenus");
    Ok(path)
}

pub(crate) fn has_user_service_menu_files() -> bool {
    let Ok(dir) = get_service_menus_dir() else {
        return false;
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        let name = e.file_name();
        let s = name.to_string_lossy();
        is_konvert_desktop_file(&s)
    })
}

pub fn is_dolphin_installed() -> bool {
    is_dolphin_native_plugin_active() || has_user_service_menu_files()
}

struct CategoryInfo {
    key: &'static str,
    file_name: &'static str,
    mime_types: &'static str,
}

use super::{join_desktop_exec, resolve_exec_command};

const CATEGORIES: &[CategoryInfo] = &[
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

fn format_quick_convert_action(quoted_exec: &str) -> String {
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

fn format_batch_add_action(quoted_exec: &str) -> String {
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

fn format_open_settings_action(quoted_exec: &str) -> String {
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

fn format_desktop_action(act: &ActionDef, quoted_exec: &str) -> String {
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

fn build_grouped_actions(actions: &[&'static ActionDef]) -> (Vec<String>, Vec<&'static ActionDef>) {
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

fn build_header(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quick_actions_exist_in_registry() {
        for id in QUICK_ACTION_IDS {
            assert!(find_action(id).is_some(), "kayıtta olmayan action: {id}");
        }
    }

    #[test]
    fn test_all_action_ids_are_unique() {
        let mut ids: Vec<&str> = ALL_ACTIONS.iter().map(|action| action.id).collect();
        let total = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), total, "yinelenen action id'si var");
    }

    #[test]
    fn test_all_actions_have_russian_labels() {
        for act in ALL_ACTIONS {
            assert!(
                !act.name_ru.trim().is_empty(),
                "action {} missing name_ru",
                act.id
            );
        }
    }

    #[test]
    fn test_dolphin_first_action_uses_konvert_symbolic_and_numeric_order() {
        let temp_dir =
            std::env::temp_dir().join(format!("konvert_test_dolphin_menu_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp_dir);
        let default_ids: Vec<String> = ALL_ACTIONS
            .iter()
            .filter(|a| a.default_enabled)
            .map(|a| a.id.to_string())
            .collect();
        install_dolphin_service_with_options(
            &default_ids,
            Some("/usr/bin/konvert"),
            Some(temp_dir.clone()),
        )
        .expect("dolphin service install");

        for fname in [
            "konvert_photos.desktop",
            "konvert_videos.desktop",
            "konvert_pdf.desktop",
            "konvert_subtitles.desktop",
        ] {
            let content = fs::read_to_string(temp_dir.join(fname)).unwrap();
            let header_block = content.split("[Desktop Action ").next().unwrap();
            assert!(
                header_block.contains("Icon=konvert-symbolic"),
                "{fname} submenu entry must use konvert-symbolic"
            );
            assert!(header_block.contains("X-KDE-Priority=TopLevel"));
            assert!(header_block.contains("X-KDE-Submenu=Konvert"));
            assert!(content.contains("X-KDE-ServiceTypes=KonqPopupMenu/Plugin"));
            assert!(content.contains("Name[ru]="));
            let first_action_block = content.split("[Desktop Action ").nth(1).unwrap();
            assert!(
                first_action_block.starts_with("00_quickConvert]")
                    && first_action_block.contains("Icon=konvert-symbolic"),
                "{fname} first action must be 00_quickConvert with konvert-symbolic"
            );
            let second_action_block = content.split("[Desktop Action ").nth(2).unwrap();
            assert!(
                second_action_block.starts_with("01_batchAdd]"),
                "{fname} second action must be 01_batchAdd"
            );
            assert!(content.contains("[Desktop Action 99_openSettings]"));
        }

        let photos_content = fs::read_to_string(temp_dir.join("konvert_photos.desktop")).unwrap();
        assert!(photos_content.contains("01_compressPhoto"));
        assert!(photos_content.contains("19_rotate90"));
        assert!(photos_content.contains("_SEPARATOR_"));
        assert!(!photos_content.contains("toSVG"));

        let videos_content = fs::read_to_string(temp_dir.join("konvert_videos.desktop")).unwrap();
        assert!(videos_content.contains("04_stripMetadataVideo"));
        assert!(videos_content.contains("video/x-m4v;"));
        assert!(videos_content.contains("video/3gpp;video/3gpp2;"));

        let music_content = fs::read_to_string(temp_dir.join("konvert_music.desktop")).unwrap();
        assert!(music_content.contains("audio/wav;"));
        assert!(music_content.contains("audio/x-opus+ogg;"));

        let pdf_multi = fs::read_to_string(temp_dir.join("konvert_pdf_multi.desktop")).unwrap();
        assert!(pdf_multi.contains("X-KDE-MinNumberOfUrls=2"));
        assert!(pdf_multi.contains("04_mergePDFs"));

        let mixed = fs::read_to_string(temp_dir.join("konvert_mixed.desktop")).unwrap();
        assert!(mixed.contains("X-KDE-MinNumberOfUrls=2"));
        assert!(mixed.contains("X-KDE-Submenu=Konvert (Batch)"));
        assert!(mixed.contains("Actions=00_quickConvert;01_batchAdd;"));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_dolphin_flat_menu_pinned_actions_and_stale_cleanup() {
        let temp_dir =
            std::env::temp_dir().join(format!("konvert_test_dolphin_opts_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).unwrap();
        fs::write(temp_dir.join("konvert_stale_old.desktop"), b"old").unwrap();
        fs::write(temp_dir.join("konvert_pinned_videos.desktop"), b"old").unwrap();

        let enabled = vec![
            "to_webp".to_string(),
            "compress_photo".to_string(),
            "rotate_90".to_string(),
        ];
        let opts = DolphinMenuOptions {
            top_level: false,
            flat_menu: true,
            pinned_actions: vec!["to_webp".to_string()],
        };

        install_dolphin_service_with_menu_options(
            &enabled,
            &opts,
            Some("/usr/bin/konvert"),
            Some(temp_dir.clone()),
        )
        .unwrap();

        assert!(!temp_dir.join("konvert_stale_old.desktop").exists());
        assert!(!temp_dir.join("konvert_pinned_videos.desktop").exists());

        let photos = fs::read_to_string(temp_dir.join("konvert_photos.desktop")).unwrap();
        assert!(!photos.contains("X-KDE-Submenu="));
        assert!(!photos.contains("X-KDE-Priority=TopLevel"));
        assert!(photos.contains("_SEPARATOR_"));

        let pinned_photos =
            fs::read_to_string(temp_dir.join("konvert_pinned_photos.desktop")).unwrap();
        assert!(pinned_photos.contains("X-KDE-Priority=TopLevel"));
        assert!(!pinned_photos.contains("X-KDE-Submenu="));
        assert!(pinned_photos.contains("06_toWebP"));

        let mixed = fs::read_to_string(temp_dir.join("konvert_mixed.desktop")).unwrap();
        assert!(
            !mixed.contains("X-KDE-Submenu="),
            "konvert_mixed.desktop must honor flat_menu=true"
        );
        assert!(!mixed.contains("X-KDE-Priority=TopLevel"));

        // Re-run with empty pinned_actions to verify stale pinned file is removed
        let opts_empty = DolphinMenuOptions {
            top_level: true,
            flat_menu: false,
            pinned_actions: vec![],
        };
        install_dolphin_service_with_menu_options(
            &enabled,
            &opts_empty,
            Some("/usr/bin/konvert"),
            Some(temp_dir.clone()),
        )
        .unwrap();
        assert!(!temp_dir.join("konvert_pinned_photos.desktop").exists());

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_quote_desktop_exec_handles_spaces_and_special_chars() {
        use super::super::quote_desktop_exec;
        assert_eq!(quote_desktop_exec("/usr/bin/konvert"), "/usr/bin/konvert");
        assert_eq!(
            quote_desktop_exec("/opt/My Apps/konvert$1"),
            "\"/opt/My Apps/konvert\\\\$1\""
        );
        assert_eq!(
            quote_desktop_exec("/opt/100%/konvert"),
            "/opt/100%%/konvert"
        );
    }

    #[test]
    fn test_dolphin_pinned_min_urls_does_not_hide_single_file_actions() {
        let temp_dir = std::env::temp_dir().join(format!(
            "konvert_test_dolphin_pinned_split_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&temp_dir);

        let enabled = vec!["compress_doc".to_string(), "merge_pdfs".to_string()];
        let opts = DolphinMenuOptions {
            top_level: true,
            flat_menu: false,
            pinned_actions: vec!["compress_doc".to_string(), "merge_pdfs".to_string()],
        };
        install_dolphin_service_with_menu_options(
            &enabled,
            &opts,
            Some("/usr/bin/konvert"),
            Some(temp_dir.clone()),
        )
        .unwrap();

        let pinned_single =
            fs::read_to_string(temp_dir.join("konvert_pinned_pdf.desktop")).unwrap();
        assert!(pinned_single.contains("01_compressDoc"));
        assert!(!pinned_single.contains("04_mergePDFs"));
        assert!(!pinned_single.contains("X-KDE-MinNumberOfUrls="));

        let pinned_multi =
            fs::read_to_string(temp_dir.join("konvert_pinned_pdf_multi.desktop")).unwrap();
        assert!(pinned_multi.contains("04_mergePDFs"));
        assert!(pinned_multi.contains("X-KDE-MinNumberOfUrls=2"));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_dolphin_subtitles_and_usr_local_plugin_paths() {
        let subs = CATEGORIES.iter().find(|c| c.key == "subtitles").unwrap();
        assert!(!subs.mime_types.contains("text/x-ssa"));
        assert!(subs.mime_types.contains("application/x-subrip;"));
        assert!(subs.mime_types.contains("text/vtt;"));

        assert!(
            SYSTEM_DOLPHIN_PLUGIN_PATHS
                .iter()
                .any(|p| p.starts_with("/usr/local/lib/"))
        );
        assert!(
            SYSTEM_DOLPHIN_PLUGIN_PATHS
                .iter()
                .any(|p| p.starts_with("/usr/local/lib64/"))
        );
    }

    #[test]
    fn test_rotate_flip_menu_group_and_default_actions() {
        assert_eq!(MenuGroup::RotateFlip.label(), "Rotate & Flip");
        assert_eq!(MenuGroup::RotateFlip.slug(), "rotate-flip");
        assert!(MenuGroup::ALL.contains(&MenuGroup::RotateFlip));

        let expected = ["rotate_90", "rotate_270", "rotate_180", "flip_h", "flip_v"];
        for id in expected {
            let act = find_action(id).unwrap_or_else(|| panic!("missing action {id}"));
            assert_eq!(
                act.group,
                MenuGroup::RotateFlip,
                "action {id} must belong to MenuGroup::RotateFlip"
            );
            assert!(
                act.default_enabled,
                "action {id} must be enabled by default"
            );
        }

        let actual: Vec<&str> = ALL_ACTIONS
            .iter()
            .filter(|a| a.group == MenuGroup::RotateFlip)
            .map(|a| a.id)
            .collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn test_is_plugin_dir_in_qt_plugin_path_variants() {
        let target = Path::new("/home/alice/.local/lib/qt6/plugins");

        assert!(!is_plugin_dir_in_qt_plugin_path(target, ""));
        assert!(!is_plugin_dir_in_qt_plugin_path(target, ":::"));
        assert!(!is_plugin_dir_in_qt_plugin_path(
            target,
            "/usr/lib/qt6/plugins:/opt/qt6/plugins"
        ));
        assert!(!is_plugin_dir_in_qt_plugin_path(
            target,
            "/home/alice/.local/lib/qt6/plugins2"
        ));
        assert!(!is_plugin_dir_in_qt_plugin_path(
            target,
            "/home/alice/.local/lib/qt6/plugins/kf6"
        ));

        assert!(is_plugin_dir_in_qt_plugin_path(
            target,
            "/home/alice/.local/lib/qt6/plugins"
        ));
        assert!(is_plugin_dir_in_qt_plugin_path(
            target,
            "/home/alice/.local/lib/qt6/plugins/"
        ));
        assert!(is_plugin_dir_in_qt_plugin_path(
            target,
            "/home/alice/.local/lib/qt6/plugins///"
        ));
        assert!(is_plugin_dir_in_qt_plugin_path(
            target,
            "/usr/lib/qt6/plugins:/home/alice/.local/lib/qt6/plugins:/opt/qt6/plugins"
        ));
        assert!(is_plugin_dir_in_qt_plugin_path(
            target,
            ":/usr/lib/qt6/plugins::/home/alice/.local/lib/qt6/plugins/:"
        ));
    }

    #[test]
    fn test_resolve_dolphin_native_plugin_path_priority_and_env_gate() {
        let base = std::env::temp_dir().join(format!(
            "konvert_test_dolphin_native_plugin_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);

        let sys_so = base.join("sys/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so");
        let user_root = base.join("user/.local/lib/qt6/plugins");
        let user_so = user_root.join("kf6/kfileitemaction/konvertfileitemaction.so");

        let sys_paths = [sys_so.as_path()];
        let user_candidates = vec![(user_root.clone(), user_so.clone())];

        // Neither plugin exists
        assert_eq!(
            resolve_dolphin_native_plugin_path(
                &sys_paths,
                &user_candidates,
                Some(&user_root.to_string_lossy()),
            ),
            None
        );

        // User plugin exists, but QT_PLUGIN_PATH is absent or does not include user_root
        fs::create_dir_all(user_so.parent().unwrap()).unwrap();
        fs::write(&user_so, b"fake-so").unwrap();
        assert_eq!(
            resolve_dolphin_native_plugin_path(&sys_paths, &user_candidates, None),
            None
        );
        assert_eq!(
            resolve_dolphin_native_plugin_path(
                &sys_paths,
                &user_candidates,
                Some("/usr/lib/qt6/plugins"),
            ),
            None
        );

        // User plugin active when QT_PLUGIN_PATH includes user_root (even with trailing slash)
        let qt_env = format!("/usr/lib/qt6/plugins:{}/", user_root.display());
        assert_eq!(
            resolve_dolphin_native_plugin_path(&sys_paths, &user_candidates, Some(&qt_env)),
            Some(user_so.clone())
        );

        // System plugin takes priority regardless of QT_PLUGIN_PATH
        fs::create_dir_all(sys_so.parent().unwrap()).unwrap();
        fs::write(&sys_so, b"fake-sys-so").unwrap();
        assert_eq!(
            resolve_dolphin_native_plugin_path(&sys_paths, &user_candidates, None),
            Some(sys_so.clone())
        );
        assert_eq!(
            resolve_dolphin_native_plugin_path(&sys_paths, &user_candidates, Some(&qt_env)),
            Some(sys_so)
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn test_remove_konvert_desktop_files_in_dir_preserves_other_menus() {
        let dir = std::env::temp_dir().join(format!(
            "konvert_test_dolphin_cleanup_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        fs::write(dir.join("konvert.desktop"), b"legacy").unwrap();
        fs::write(dir.join("konvert_photos.desktop"), b"photos").unwrap();
        fs::write(dir.join("konvert_mixed.desktop"), b"mixed").unwrap();
        fs::write(dir.join("ark_extract.desktop"), b"keep").unwrap();

        assert!(remove_konvert_desktop_files_in_dir(&dir));
        assert!(!dir.join("konvert.desktop").exists());
        assert!(!dir.join("konvert_photos.desktop").exists());
        assert!(!dir.join("konvert_mixed.desktop").exists());
        assert!(dir.join("ark_extract.desktop").exists());
        assert!(!remove_konvert_desktop_files_in_dir(&dir));

        let _ = fs::remove_dir_all(&dir);
    }
}
