use anyhow::Result;
use serde::{Deserialize, Serialize};

pub fn validate_custom_profile(name: &str, profile: &ProfileConfig) -> Result<String> {
    let trimmed = name.trim();
    anyhow::ensure!(!trimmed.is_empty(), "Profil adı boş olamaz");
    anyhow::ensure!(
        trimmed.len() <= 64,
        "Profil adı 64 karakteri aşamaz: '{}'",
        trimmed
    );
    anyhow::ensure!(
        trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
        "Profil adı yalnızca harf, rakam, '_' ve '-' içerebilir: '{}'",
        trimmed
    );
    let lower = trimmed.to_ascii_lowercase();
    anyhow::ensure!(
        !matches!(lower.as_str(), "web" | "balanced" | "archive" | "lossless"),
        "Yerleşik profil adı ('{}') üzerine yazılamaz",
        trimmed
    );
    anyhow::ensure!(
        profile.quality.is_some()
            || profile.crf.is_some()
            || profile.preset.is_some()
            || profile.bitrate.is_some()
            || profile.dpi.is_some()
            || profile.lossless.is_some(),
        "Profil en az bir ayar içermelidir (--quality, --crf, --preset, --bitrate, --dpi veya --lossless)"
    );
    Ok(trimmed.to_string())
}

#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
pub struct ProfileConfig {
    pub quality: Option<u8>,
    pub crf: Option<u8>,
    pub preset: Option<String>,
    pub bitrate: Option<String>,
    pub dpi: Option<u32>,
    pub lossless: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Config {
    pub general: GeneralConfig,
    pub context_menu: ContextMenuConfig,
    pub image: ImageConfig,
    pub video: VideoConfig,
    pub audio: AudioConfig,
    pub document: DocumentConfig,
    pub profiles: std::collections::HashMap<String, ProfileConfig>,
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, toml::Value>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct GeneralConfig {
    pub notification_enabled: bool,
    pub output_directory: Option<String>,
    /// Selected interface language (e.g. "tr", "en"). Empty means system locale.
    pub language: Option<String>,
    /// Output filename naming mode ("replace" or "append").
    pub naming_mode: String,
    /// Move original input files to desktop Trash after successful conversion.
    pub delete_original: bool,
    /// Skip input files whose extension already matches the target format.
    pub skip_same_ext: bool,
    /// Skip (and discard) outputs that are larger than or equal to the input file.
    pub skip_if_larger: bool,
    /// Configured target size limit for the `discord` preset (e.g. "10MB", "25MB", "50MB").
    pub discord_target_size: String,
    /// Automatically strip EXIF, GPS, and container metadata during conversions.
    pub auto_strip_metadata: bool,
    /// Policy when format conversions (`Convert(_)`) produce output >= input ("ask", "keep", "skip").
    pub larger_convert_policy: String,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            notification_enabled: true,
            output_directory: None,
            language: None,
            naming_mode: "replace".to_string(),
            delete_original: false,
            skip_same_ext: false,
            skip_if_larger: true,
            discord_target_size: "10MB".to_string(),
            auto_strip_metadata: false,
            larger_convert_policy: "ask".to_string(),
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct ContextMenuConfig {
    pub enabled_actions: Vec<String>,
    #[serde(default = "default_true")]
    pub dolphin_top_level: bool,
    #[serde(default)]
    pub dolphin_flat_menu: bool,
    #[serde(default)]
    pub pinned_actions: Vec<String>,
}

impl Default for ContextMenuConfig {
    fn default() -> Self {
        Self {
            // Tek kaynak: desktop::dolphin::ALL_ACTIONS (yalnızca default_enabled olanlar)
            enabled_actions: crate::desktop::dolphin::ALL_ACTIONS
                .iter()
                .filter(|action| action.default_enabled)
                .map(|action| action.id.to_string())
                .collect(),
            dolphin_top_level: true,
            dolphin_flat_menu: false,
            pinned_actions: Vec::new(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct ImageConfig {
    pub quality: u8,
    pub lossless: bool,
}

impl Default for ImageConfig {
    fn default() -> Self {
        Self {
            quality: 85,
            lossless: false,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct VideoConfig {
    pub crf: u8,
    pub preset: String,
    pub lossless: bool,
    pub hwaccel: String,
}

impl Default for VideoConfig {
    fn default() -> Self {
        Self {
            crf: 23,
            preset: "medium".into(),
            lossless: false,
            hwaccel: "auto".into(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct AudioConfig {
    pub bitrate: String,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            bitrate: "192k".into(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct DocumentConfig {
    pub pdf_dpi: u32,
}

impl Default for DocumentConfig {
    fn default() -> Self {
        Self { pdf_dpi: 300 }
    }
}

fn validate_quality(q: u8) -> Result<u8> {
    anyhow::ensure!(
        (1..=100).contains(&q),
        "Kalite 1 ile 100 arasında olmalıdır"
    );
    Ok(q)
}

fn validate_crf(crf: u8) -> Result<u8> {
    anyhow::ensure!(crf <= 51, "CRF 0 ile 51 arasında olmalıdır");
    Ok(crf)
}

fn validate_preset(preset: &str) -> Result<String> {
    let trimmed = preset.trim().to_ascii_lowercase();
    anyhow::ensure!(
        matches!(
            trimmed.as_str(),
            "ultrafast"
                | "superfast"
                | "veryfast"
                | "faster"
                | "fast"
                | "medium"
                | "slow"
                | "slower"
                | "veryslow"
                | "placebo"
        ),
        "Geçersiz video önayarı: '{}'",
        preset
    );
    Ok(trimmed)
}

fn validate_hwaccel(hwaccel: &str) -> Result<String> {
    let trimmed = hwaccel.trim().to_ascii_lowercase();
    anyhow::ensure!(
        matches!(
            trimmed.as_str(),
            "auto" | "vaapi" | "nvenc" | "none" | "cpu"
        ),
        "Geçersiz donanım hızlandırma kipi: '{}'",
        hwaccel
    );
    Ok(trimmed)
}

pub const PDF_DPI_MIN: u32 = 36;
pub const PDF_DPI_MAX: u32 = 1200;

pub fn validate_bitrate(bitrate: &str) -> Result<String> {
    let trimmed = bitrate.trim().to_ascii_lowercase();
    anyhow::ensure!(!trimmed.is_empty(), "bit hızı boş olamaz");
    let valid = if let Some(k_str) = trimmed.strip_suffix('k') {
        matches!(k_str.parse::<f64>(), Ok(n) if n.is_finite() && n > 0.0 && n <= 1024.0)
    } else if let Some(m_str) = trimmed.strip_suffix('m') {
        matches!(m_str.parse::<f64>(), Ok(n) if n.is_finite() && n > 0.0 && n <= 10.0)
    } else {
        false
    };
    anyhow::ensure!(
        valid,
        "geçersiz bit hızı: {} ('k' veya 'm' soneki gerekli, örnek: 128k, 192k, 1.5m)",
        bitrate
    );
    Ok(trimmed)
}

pub fn validate_pdf_dpi(dpi: u32) -> Result<u32> {
    anyhow::ensure!(
        (PDF_DPI_MIN..=PDF_DPI_MAX).contains(&dpi),
        "DPI {} ile {} arasında olmalıdır",
        PDF_DPI_MIN,
        PDF_DPI_MAX
    );
    Ok(dpi)
}

fn validate_language(lang: Option<String>) -> Result<Option<String>> {
    match lang {
        None => Ok(None),
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
                Ok(None)
            } else {
                anyhow::ensure!(
                    trimmed.len() <= 16
                        && trimmed
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
                    "Geçersiz dil kodu: '{}'",
                    raw
                );
                Ok(Some(trimmed.to_ascii_lowercase()))
            }
        }
    }
}

fn validate_naming_mode(raw: &str) -> Result<String> {
    let parsed = crate::converter::NamingMode::parse(raw)?;
    Ok(parsed.as_str().to_string())
}

pub fn validate_discord_target_size(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    let bytes = crate::converter::parse_size_bytes(trimmed)
        .ok_or_else(|| anyhow::anyhow!("Geçersiz Discord hedef boyutu: '{}'", raw))?;
    anyhow::ensure!(
        bytes > 0,
        "Discord hedef boyutu 0'dan büyük olmalıdır: '{}'",
        raw
    );
    Ok(trimmed.to_string())
}

pub fn validate_larger_convert_policy(raw: &str) -> Result<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    anyhow::ensure!(
        matches!(trimmed.as_str(), "ask" | "keep" | "skip"),
        "Geçersiz larger_convert_policy değeri: '{}' ('ask', 'keep' veya 'skip' olmalıdır)",
        raw
    );
    Ok(trimmed)
}

fn deserialize_double_option<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer).map(Some)
}

pub(super) fn migrate_action_list(actions: &mut Vec<String>) {
    let mut seen = std::collections::HashSet::with_capacity(actions.len());
    let mut migrated = Vec::with_capacity(actions.len());
    for action in actions.drain(..) {
        let normalized = match action.as_str() {
            "discord_20mb_video" | "discord_8mb_video" => "discord_video".to_string(),
            "discord_20mb_photo" | "discord_8mb_photo" => "discord_photo".to_string(),
            _ => action,
        };
        if seen.insert(normalized.clone()) {
            migrated.push(normalized);
        }
    }
    *actions = migrated;
}

impl Config {
    pub fn migrate_legacy_actions(&mut self) {
        migrate_action_list(&mut self.context_menu.enabled_actions);
        migrate_action_list(&mut self.context_menu.pinned_actions);
    }
    pub fn get_profile(&self, name: &str) -> Option<ProfileConfig> {
        if let Some(custom) = self.profiles.get(name) {
            return Some(custom.clone());
        }
        match name {
            "web" => Some(ProfileConfig {
                quality: Some(80),
                crf: Some(28),
                preset: Some("fast".into()),
                bitrate: Some("128k".into()),
                dpi: Some(150),
                lossless: Some(false),
            }),
            "balanced" => Some(ProfileConfig {
                quality: Some(85),
                crf: Some(23),
                preset: Some("medium".into()),
                bitrate: Some("192k".into()),
                dpi: Some(300),
                lossless: Some(false),
            }),
            "archive" => Some(ProfileConfig {
                quality: Some(95),
                crf: Some(18),
                preset: Some("slow".into()),
                bitrate: Some("320k".into()),
                dpi: Some(600),
                lossless: Some(false),
            }),
            "lossless" => Some(ProfileConfig {
                quality: None,
                crf: Some(0),
                preset: None,
                bitrate: Some("320k".into()),
                dpi: None,
                lossless: Some(true),
            }),
            _ => None,
        }
    }

    pub fn update_from_json(&mut self, json_str: &str) -> Result<()> {
        let payload: ConfigUpdatePayload = serde_json::from_str(json_str)
            .map_err(|e| anyhow::anyhow!("Geçersiz ayar JSON verisi: {:#}", e))?;
        self.apply_update(payload)
    }

    pub fn apply_update(&mut self, update: ConfigUpdatePayload) -> Result<()> {
        let mut next = self.clone();

        if let Some(general_cfg) = update.general {
            if let Some(notif) = general_cfg.notification_enabled {
                next.general.notification_enabled = notif;
            }
            if let Some(out_dir) = general_cfg.output_directory {
                next.general.output_directory = out_dir.and_then(|s| {
                    let t = s.trim();
                    if t.is_empty() {
                        None
                    } else {
                        Some(t.to_string())
                    }
                });
            }
            if let Some(lang) = general_cfg.language {
                next.general.language = validate_language(lang)?;
            }
            if let Some(naming) = general_cfg.naming_mode {
                next.general.naming_mode = validate_naming_mode(&naming)?;
            }
            if let Some(del) = general_cfg.delete_original {
                next.general.delete_original = del;
            }
            if let Some(skip) = general_cfg.skip_same_ext {
                next.general.skip_same_ext = skip;
            }
            if let Some(skip_larger) = general_cfg.skip_if_larger {
                next.general.skip_if_larger = skip_larger;
            }
            if let Some(discord_size) = general_cfg.discord_target_size {
                next.general.discord_target_size = validate_discord_target_size(&discord_size)?;
            }
            if let Some(auto_strip) = general_cfg.auto_strip_metadata {
                next.general.auto_strip_metadata = auto_strip;
            }
            if let Some(policy) = general_cfg.larger_convert_policy {
                next.general.larger_convert_policy = validate_larger_convert_policy(&policy)?;
            }
        }
        if let Some(ctx) = update.context_menu {
            if let Some(actions) = ctx.enabled_actions {
                next.context_menu.enabled_actions = actions;
            }
            if let Some(top_level) = ctx.dolphin_top_level {
                next.context_menu.dolphin_top_level = top_level;
            }
            if let Some(flat_menu) = ctx.dolphin_flat_menu {
                next.context_menu.dolphin_flat_menu = flat_menu;
            }
            if let Some(pinned) = ctx.pinned_actions {
                next.context_menu.pinned_actions = pinned;
            }
        }
        if let Some(img) = update.image {
            if let Some(q) = img.quality {
                next.image.quality = validate_quality(q)?;
            }
            if let Some(l) = img.lossless {
                next.image.lossless = l;
            }
        }
        if let Some(vid) = update.video {
            if let Some(crf) = vid.crf {
                next.video.crf = validate_crf(crf)?;
            }
            if let Some(preset) = vid.preset {
                next.video.preset = validate_preset(&preset)?;
            }
            if let Some(lossless) = vid.lossless {
                next.video.lossless = lossless;
            }
            if let Some(hwaccel) = vid.hwaccel {
                next.video.hwaccel = validate_hwaccel(&hwaccel)?;
            }
        }
        if let Some(aud) = update.audio
            && let Some(bitrate) = aud.bitrate
        {
            next.audio.bitrate = validate_bitrate(&bitrate)?;
        }
        if let Some(doc) = update.document
            && let Some(dpi) = doc.pdf_dpi
        {
            next.document.pdf_dpi = validate_pdf_dpi(dpi)?;
        }

        *self = next;
        Ok(())
    }

    pub fn set_key_value(&mut self, key: &str, value: &str) -> Result<()> {
        let trimmed_val = value.trim();
        match key {
            "general.notification_enabled" => {
                self.general.notification_enabled = trimmed_val
                    .parse::<bool>()
                    .map_err(|_| anyhow::anyhow!("Geçersiz boolean değer: '{}'", value))?;
            }
            "general.output_directory" => {
                self.general.output_directory = if trimmed_val.is_empty() {
                    None
                } else {
                    Some(trimmed_val.to_string())
                };
            }
            "general.language" => {
                self.general.language = validate_language(Some(trimmed_val.to_string()))?;
            }
            "general.naming_mode" => {
                self.general.naming_mode = validate_naming_mode(trimmed_val)?;
            }
            "general.delete_original" => {
                self.general.delete_original = trimmed_val
                    .parse::<bool>()
                    .map_err(|_| anyhow::anyhow!("Geçersiz boolean değer: '{}'", value))?;
            }
            "general.skip_same_ext" => {
                self.general.skip_same_ext = trimmed_val
                    .parse::<bool>()
                    .map_err(|_| anyhow::anyhow!("Geçersiz boolean değer: '{}'", value))?;
            }
            "general.skip_if_larger" => {
                self.general.skip_if_larger = trimmed_val
                    .parse::<bool>()
                    .map_err(|_| anyhow::anyhow!("Geçersiz boolean değer: '{}'", value))?;
            }
            "general.discord_target_size" => {
                self.general.discord_target_size = validate_discord_target_size(trimmed_val)?;
            }
            "general.auto_strip_metadata" => {
                self.general.auto_strip_metadata = trimmed_val
                    .parse::<bool>()
                    .map_err(|_| anyhow::anyhow!("Geçersiz boolean değer: '{}'", value))?;
            }
            "general.larger_convert_policy" => {
                self.general.larger_convert_policy = validate_larger_convert_policy(trimmed_val)?;
            }
            "image.quality" => {
                let q = trimmed_val
                    .parse::<u8>()
                    .map_err(|_| anyhow::anyhow!("Geçersiz kalite değeri (1-100): '{}'", value))?;
                self.image.quality = validate_quality(q)?;
            }
            "image.lossless" => {
                self.image.lossless = trimmed_val
                    .parse::<bool>()
                    .map_err(|_| anyhow::anyhow!("Geçersiz boolean değer: '{}'", value))?;
            }
            "video.crf" => {
                let crf = trimmed_val
                    .parse::<u8>()
                    .map_err(|_| anyhow::anyhow!("Geçersiz CRF değeri (0-51): '{}'", value))?;
                self.video.crf = validate_crf(crf)?;
            }
            "video.preset" => {
                self.video.preset = validate_preset(trimmed_val)?;
            }
            "video.lossless" => {
                self.video.lossless = trimmed_val
                    .parse::<bool>()
                    .map_err(|_| anyhow::anyhow!("Geçersiz boolean değer: '{}'", value))?;
            }
            "video.hwaccel" => {
                self.video.hwaccel = validate_hwaccel(trimmed_val)?;
            }
            "audio.bitrate" => {
                self.audio.bitrate = validate_bitrate(trimmed_val)?;
            }
            "document.pdf_dpi" => {
                let dpi = trimmed_val
                    .parse::<u32>()
                    .map_err(|_| anyhow::anyhow!("Geçersiz DPI değeri: '{}'", value))?;
                self.document.pdf_dpi = validate_pdf_dpi(dpi)?;
            }
            "context_menu.enabled_actions" => {
                self.context_menu.enabled_actions = trimmed_val
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "context_menu.dolphin_top_level" => {
                self.context_menu.dolphin_top_level = trimmed_val
                    .parse::<bool>()
                    .map_err(|_| anyhow::anyhow!("Geçersiz boolean değer: '{}'", value))?;
            }
            "context_menu.dolphin_flat_menu" => {
                self.context_menu.dolphin_flat_menu = trimmed_val
                    .parse::<bool>()
                    .map_err(|_| anyhow::anyhow!("Geçersiz boolean değer: '{}'", value))?;
            }
            "context_menu.pinned_actions" => {
                self.context_menu.pinned_actions = trimmed_val
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            _ => {
                anyhow::bail!("Bilinmeyen ayar anahtarı: '{}'", key);
            }
        }
        Ok(())
    }

    pub fn get_key_value(&self, key: &str) -> Option<String> {
        match key {
            "general.notification_enabled" => Some(self.general.notification_enabled.to_string()),
            "general.output_directory" => {
                Some(self.general.output_directory.clone().unwrap_or_default())
            }
            "general.language" => Some(
                self.general
                    .language
                    .clone()
                    .unwrap_or_else(|| "auto".to_string()),
            ),
            "general.naming_mode" => Some(self.general.naming_mode.clone()),
            "general.delete_original" => Some(self.general.delete_original.to_string()),
            "general.skip_same_ext" => Some(self.general.skip_same_ext.to_string()),
            "general.skip_if_larger" => Some(self.general.skip_if_larger.to_string()),
            "general.discord_target_size" => Some(self.general.discord_target_size.clone()),
            "general.auto_strip_metadata" => Some(self.general.auto_strip_metadata.to_string()),
            "general.larger_convert_policy" => Some(self.general.larger_convert_policy.clone()),
            "image.quality" => Some(self.image.quality.to_string()),
            "image.lossless" => Some(self.image.lossless.to_string()),
            "video.crf" => Some(self.video.crf.to_string()),
            "video.preset" => Some(self.video.preset.clone()),
            "video.lossless" => Some(self.video.lossless.to_string()),
            "video.hwaccel" => Some(self.video.hwaccel.clone()),
            "audio.bitrate" => Some(self.audio.bitrate.clone()),
            "document.pdf_dpi" => Some(self.document.pdf_dpi.to_string()),
            "context_menu.enabled_actions" => Some(self.context_menu.enabled_actions.join(",")),
            "context_menu.dolphin_top_level" => {
                Some(self.context_menu.dolphin_top_level.to_string())
            }
            "context_menu.dolphin_flat_menu" => {
                Some(self.context_menu.dolphin_flat_menu.to_string())
            }
            "context_menu.pinned_actions" => Some(self.context_menu.pinned_actions.join(",")),
            _ => None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct ConfigUpdatePayload {
    pub general: Option<GeneralConfigUpdate>,
    pub context_menu: Option<ContextMenuConfigUpdate>,
    pub image: Option<ImageConfigUpdate>,
    pub video: Option<VideoConfigUpdate>,
    pub audio: Option<AudioConfigUpdate>,
    pub document: Option<DocumentConfigUpdate>,
}

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct GeneralConfigUpdate {
    pub notification_enabled: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub output_directory: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub language: Option<Option<String>>,
    pub naming_mode: Option<String>,
    pub delete_original: Option<bool>,
    pub skip_same_ext: Option<bool>,
    pub skip_if_larger: Option<bool>,
    pub discord_target_size: Option<String>,
    pub auto_strip_metadata: Option<bool>,
    pub larger_convert_policy: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct ContextMenuConfigUpdate {
    pub enabled_actions: Option<Vec<String>>,
    pub dolphin_top_level: Option<bool>,
    pub dolphin_flat_menu: Option<bool>,
    pub pinned_actions: Option<Vec<String>>,
}

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct ImageConfigUpdate {
    pub quality: Option<u8>,
    pub lossless: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct VideoConfigUpdate {
    pub crf: Option<u8>,
    pub preset: Option<String>,
    pub lossless: Option<bool>,
    pub hwaccel: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct AudioConfigUpdate {
    pub bitrate: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct DocumentConfigUpdate {
    pub pdf_dpi: Option<u32>,
}
