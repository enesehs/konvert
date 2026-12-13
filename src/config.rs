use anyhow::Result;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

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

fn validate_bitrate(bitrate: &str) -> Result<String> {
    let trimmed = bitrate.trim().to_ascii_lowercase();
    let num_part = trimmed
        .strip_suffix('k')
        .or_else(|| trimmed.strip_suffix('m'))
        .unwrap_or(&trimmed);
    let parsed: f64 = num_part
        .parse()
        .map_err(|_| anyhow::anyhow!("Geçersiz bit hızı değeri: '{}'", bitrate))?;
    anyhow::ensure!(
        parsed.is_finite() && parsed > 0.0 && parsed <= 1024.0,
        "Geçersiz bit hızı aralığı: '{}'",
        bitrate
    );
    Ok(trimmed)
}

fn validate_pdf_dpi(dpi: u32) -> Result<u32> {
    anyhow::ensure!(
        (1..=2400).contains(&dpi),
        "DPI 1 ile 2400 arasında olmalıdır"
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

fn deserialize_double_option<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer).map(Some)
}

fn migrate_action_list(actions: &mut Vec<String>) {
    let mut seen = std::collections::HashSet::with_capacity(actions.len());
    let mut migrated = Vec::with_capacity(actions.len());
    for action in actions.drain(..) {
        let normalized = match action.as_str() {
            "discord_8mb_video" => "discord_20mb_video".to_string(),
            "discord_8mb_photo" => "discord_20mb_photo".to_string(),
            _ => action,
        };
        if seen.insert(normalized.clone()) {
            migrated.push(normalized);
        }
    }
    *actions = migrated;
}

#[cfg(unix)]
fn acquire_config_lock(config_path: &Path, exclusive: bool) -> Result<fs::File> {
    use std::os::unix::io::AsRawFd;

    if let Some(parent) = config_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let lock_path = config_path.with_extension("toml.lock");
    let file = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)?;
    let op = if exclusive {
        libc::LOCK_EX
    } else {
        libc::LOCK_SH
    };
    loop {
        // SAFETY: `file.as_raw_fd()` is a valid open descriptor locked via POSIX `flock` and unlocked on drop.
        let rc = unsafe { libc::flock(file.as_raw_fd(), op) };
        if rc == 0 {
            break;
        }
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::EINTR) {
            continue;
        }
        return Err(err.into());
    }
    Ok(file)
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
    pub fn config_path() -> Option<PathBuf> {
        let proj_dirs = ProjectDirs::from("", "", "konvert")?;
        Some(proj_dirs.config_dir().join("config.toml"))
    }

    pub fn to_toml_string(&self) -> Result<String> {
        let mut scalar_extra = toml::Table::new();
        let mut table_extra = std::collections::BTreeMap::new();
        for (k, v) in &self.extra {
            let is_table_like = v.is_table()
                || matches!(v, toml::Value::Array(arr) if arr.iter().any(|item| item.is_table()));
            if is_table_like {
                table_extra.insert(k.clone(), v.clone());
            } else {
                scalar_extra.insert(k.clone(), v.clone());
            }
        }

        let clean_copy = Config {
            general: self.general.clone(),
            context_menu: self.context_menu.clone(),
            image: self.image.clone(),
            video: self.video.clone(),
            audio: self.audio.clone(),
            document: self.document.clone(),
            profiles: self.profiles.clone(),
            extra: table_extra,
        };
        let body = toml::to_string_pretty(&clean_copy)?;
        if scalar_extra.is_empty() {
            Ok(body)
        } else {
            let header = toml::to_string_pretty(&scalar_extra)?;
            Ok(format!("{}\n{}", header.trim_end(), body))
        }
    }

    pub fn load() -> Self {
        Self::load_inner(true)
    }

    pub fn load_readonly() -> Self {
        Self::load_inner(false)
    }

    pub fn load_from_path(path: &std::path::Path) -> Self {
        Self::load_inner_from_path(path, true)
    }

    pub fn load_readonly_from_path(path: &std::path::Path) -> Self {
        Self::load_inner_from_path(path, false)
    }

    fn load_inner(allow_writes: bool) -> Self {
        if let Some(path) = Self::config_path() {
            Self::load_inner_from_path(&path, allow_writes)
        } else {
            Self::default()
        }
    }

    fn load_inner_from_path(path: &std::path::Path, allow_writes: bool) -> Self {
        if path.exists() {
            match fs::read_to_string(path) {
                Ok(content) => match toml::from_str::<Config>(&content) {
                    Ok(mut cfg) => {
                        cfg.migrate_legacy_actions();
                        return cfg;
                    }
                    Err(err) => {
                        if !allow_writes {
                            eprintln!(
                                "Uyarı: {} ayrıştırılamadı ({}). Varsayılan ayarlar kullanılacak.",
                                path.display(),
                                err
                            );
                            return Self::default();
                        }

                        #[cfg(unix)]
                        let _lock_file = match acquire_config_lock(path, true) {
                            Ok(file) => file,
                            Err(lock_err) => {
                                eprintln!(
                                    "Uyarı: {} için kilit alınamadı ({}). Varsayılan ayarlar kullanılacak.",
                                    path.display(),
                                    lock_err
                                );
                                return Self::default();
                            }
                        };

                        if path.exists() {
                            if let Ok(rechecked) = fs::read_to_string(path)
                                && let Ok(mut cfg) = toml::from_str::<Config>(&rechecked)
                            {
                                cfg.migrate_legacy_actions();
                                return cfg;
                            }

                            // Bozuk ayar dosyasını sessizce ezmek yerine kilit altında yedekle.
                            let bak = path.with_extension("toml.bak");
                            eprintln!(
                                "Uyarı: {} ayrıştırılamadı ({}). Yedekleniyor: {}",
                                path.display(),
                                err,
                                bak.display()
                            );
                            if fs::rename(path, &bak).is_err() {
                                return Self::default();
                            }
                        }

                        let default_config = Self::default();
                        let _ = default_config.save_to_path_unlocked(path);
                        return default_config;
                    }
                },
                Err(err) => {
                    eprintln!(
                        "Uyarı: {} okunamadı ({}). Mevcut dosya korunarak varsayılan ayarlar kullanılacak.",
                        path.display(),
                        err
                    );
                    return Self::default();
                }
            }
        }

        let default_config = Self::default();
        if allow_writes {
            let _ = default_config.save_to_path(path);
        }
        default_config
    }

    pub fn save(&self) -> Result<()> {
        if let Some(path) = Self::config_path() {
            self.save_to_path(&path)?;
        }
        Ok(())
    }

    pub fn save_to_path(&self, path: &std::path::Path) -> Result<()> {
        #[cfg(unix)]
        let _lock_file = acquire_config_lock(path, true)?;

        self.save_to_path_unlocked(path)
    }

    fn save_to_path_unlocked(&self, path: &std::path::Path) -> Result<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let toml_str = self.to_toml_string()?;
        let tmp = path.with_extension(format!("toml.{}.tmp", std::process::id()));
        fs::write(&tmp, toml_str)?;
        fs::rename(&tmp, path)?;
        Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_toml(extra_general: &str) -> String {
        format!(
            "[general]\nnotification_enabled = true\n{extra_general}\n\
             [context_menu]\nenabled_actions = []\n\
             [image]\nquality = 85\nlossless = false\n\
             [video]\ncrf = 23\npreset = \"medium\"\nlossless = false\n\
             [audio]\nbitrate = \"320k\"\n\
             [document]\npdf_dpi = 300\n"
        )
    }

    #[test]
    fn test_config_parses_language_and_output_directory() {
        let raw = minimal_toml("language = \"de\"\noutput_directory = \"/tmp/out\"");
        let cfg: Config = toml::from_str(&raw).unwrap();
        assert_eq!(cfg.general.language.as_deref(), Some("de"));
        assert_eq!(cfg.general.output_directory.as_deref(), Some("/tmp/out"));
    }

    #[test]
    fn test_default_actions_exist_in_registry() {
        let cfg = Config::default();
        let expected_len = crate::desktop::dolphin::ALL_ACTIONS
            .iter()
            .filter(|a| a.default_enabled)
            .count();
        assert_eq!(cfg.context_menu.enabled_actions.len(), expected_len);
        for id in &cfg.context_menu.enabled_actions {
            assert!(
                crate::desktop::dolphin::find_action(id).is_some(),
                "kayıtta olmayan varsayılan action: {id}"
            );
        }
        assert!(
            cfg.context_menu
                .enabled_actions
                .contains(&"strip_metadata_video".to_string())
        );
        assert!(
            !cfg.context_menu
                .enabled_actions
                .contains(&"extract_frames".to_string())
        );
        assert!(
            !cfg.context_menu
                .enabled_actions
                .contains(&"to_bmp".to_string())
        );
    }

    #[test]
    fn test_config_language_is_optional() {
        let cfg: Config = toml::from_str(&minimal_toml("")).unwrap();
        assert_eq!(cfg.general.language, None);
    }

    #[test]
    fn test_config_video_hwaccel() {
        let def = Config::default();
        assert_eq!(def.video.hwaccel, "auto");

        let raw = minimal_toml("language = \"en\"");
        let cfg: Config = toml::from_str(&raw).unwrap();
        assert_eq!(cfg.video.hwaccel, "auto");

        let custom_toml = "[general]\nnotification_enabled = true\n\
             [context_menu]\nenabled_actions = []\n\
             [image]\nquality = 85\nlossless = false\n\
             [video]\ncrf = 23\npreset = \"medium\"\nlossless = false\nhwaccel = \"nvenc\"\n\
             [audio]\nbitrate = \"320k\"\n\
             [document]\npdf_dpi = 300\n";
        let cfg2: Config = toml::from_str(custom_toml).unwrap();
        assert_eq!(cfg2.video.hwaccel, "nvenc");
    }

    #[test]
    fn test_config_profiles_builtins_and_custom() {
        let mut cfg = Config::default();
        let web_profile = cfg.get_profile("web").expect("web profile must exist");
        assert_eq!(web_profile.quality, Some(80));
        assert_eq!(web_profile.crf, Some(28));

        // Custom override or new profile
        cfg.profiles.insert(
            "custom_photo".into(),
            ProfileConfig {
                quality: Some(99),
                ..Default::default()
            },
        );
        let custom = cfg
            .get_profile("custom_photo")
            .expect("custom_photo must exist");
        assert_eq!(custom.quality, Some(99));
        assert!(cfg.get_profile("non_existent").is_none());
    }

    #[test]
    fn test_config_roundtrip_preserves_profiles_and_extra_sections() {
        let raw = r#"
[general]
notification_enabled = true
language = "tr"

[context_menu]
enabled_actions = ["convert_webp", "convert_png"]

[image]
quality = 80
lossless = false

[video]
crf = 26
preset = "fast"
lossless = false
hwaccel = "vaapi"

[audio]
bitrate = "192k"

[document]
pdf_dpi = 150

[profiles.discord_preset]
quality = 70
bitrate = "96k"
lossless = false

[custom_external_section]
plugin_enabled = true
author = "custom"
"#;

        let mut cfg: Config = toml::from_str(raw).expect("TOML parse failed");
        // Verify loaded correctly
        assert_eq!(cfg.general.language.as_deref(), Some("tr"));
        assert!(cfg.profiles.contains_key("discord_preset"));
        assert_eq!(cfg.profiles["discord_preset"].quality, Some(70));
        assert!(cfg.extra.contains_key("custom_external_section"));

        // Mutate one standard field (e.g. user toggles notification in GUI)
        cfg.general.notification_enabled = false;
        cfg.image.quality = 92;

        // Serialize back
        let serialized = toml::to_string_pretty(&cfg).expect("Serialization failed");

        // Deserialize again
        let reloaded: Config = toml::from_str(&serialized).expect("Reload parse failed");
        assert!(!reloaded.general.notification_enabled);
        assert_eq!(reloaded.image.quality, 92);
        assert!(reloaded.profiles.contains_key("discord_preset"));
        assert_eq!(reloaded.profiles["discord_preset"].quality, Some(70));
        assert_eq!(
            reloaded.profiles["discord_preset"].bitrate.as_deref(),
            Some("96k")
        );
        assert!(reloaded.extra.contains_key("custom_external_section"));
    }

    #[test]
    fn test_config_set_get_and_json_update() {
        let mut cfg = Config::default();

        // Test set_key_value and get_key_value
        cfg.set_key_value("image.quality", "95").unwrap();
        assert_eq!(cfg.get_key_value("image.quality"), Some("95".to_string()));
        assert_eq!(cfg.image.quality, 95);

        cfg.set_key_value("general.notification_enabled", "false")
            .unwrap();
        assert_eq!(
            cfg.get_key_value("general.notification_enabled"),
            Some("false".to_string())
        );
        assert!(!cfg.general.notification_enabled);

        cfg.set_key_value("video.hwaccel", "nvenc").unwrap();
        assert_eq!(
            cfg.get_key_value("video.hwaccel"),
            Some("nvenc".to_string())
        );
        assert_eq!(cfg.video.hwaccel, "nvenc");

        assert!(cfg.set_key_value("image.quality", "150").is_err());
        assert!(cfg.set_key_value("unknown.key", "val").is_err());

        // Test update_from_json
        let json_update = r#"{
            "image": { "quality": 88, "lossless": true },
            "video": { "crf": 18, "preset": "slow", "hwaccel": "vaapi" },
            "context_menu": { "enabled_actions": ["convert_webp", "convert_avif"] }
        }"#;

        cfg.update_from_json(json_update).unwrap();
        assert_eq!(cfg.image.quality, 88);
        assert!(cfg.image.lossless);
        assert_eq!(cfg.video.crf, 18);
        assert_eq!(cfg.video.preset, "slow");
        assert_eq!(cfg.video.hwaccel, "vaapi");
        assert_eq!(
            cfg.context_menu.enabled_actions,
            vec!["convert_webp", "convert_avif"]
        );
    }

    #[test]
    fn test_config_json_null_clears_optional_fields_and_rejects_invalid_values() {
        let mut cfg = Config::default();
        cfg.general.output_directory = Some("/tmp/out".to_string());
        cfg.general.language = Some("tr".to_string());

        // Null resets both fields without wiping sibling keys
        cfg.update_from_json(r#"{"general": {"output_directory": null, "language": null}}"#)
            .unwrap();
        assert_eq!(cfg.general.output_directory, None);
        assert_eq!(cfg.general.language, None);

        // Omitting them does not alter newly set values
        cfg.general.output_directory = Some("/tmp/keep".to_string());
        cfg.update_from_json(r#"{"general": {"notification_enabled": false}}"#)
            .unwrap();
        assert_eq!(cfg.general.output_directory.as_deref(), Some("/tmp/keep"));

        // Invalid values fail atomically without partial mutation
        let prev_q = cfg.image.quality;
        assert!(
            cfg.update_from_json(r#"{"image": {"quality": 0}, "video": {"crf": 99}}"#)
                .is_err()
        );
        assert_eq!(cfg.image.quality, prev_q);
        assert!(cfg.set_key_value("video.preset", "invalid_preset").is_err());
        assert!(cfg.set_key_value("video.hwaccel", "vulkan").is_err());
        assert!(cfg.set_key_value("audio.bitrate", "0k").is_err());
    }

    #[test]
    fn test_config_partial_toml_and_top_level_scalar_extra_roundtrip() {
        let partial = r#"
z_scalar = 42
alpha_flag = true

[image]
quality = 77
"#;
        let cfg: Config = toml::from_str(partial).expect("Partial TOML must parse");
        assert_eq!(cfg.image.quality, 77);
        assert_eq!(cfg.video.preset, "medium");
        assert_eq!(cfg.document.pdf_dpi, 300);
        assert_eq!(cfg.extra.get("z_scalar"), Some(&toml::Value::Integer(42)));

        let serialized = cfg
            .to_toml_string()
            .expect("Top-level scalar extra must serialize before tables");
        let reloaded: Config = toml::from_str(&serialized).expect("Roundtrip parse failed");
        assert_eq!(reloaded.image.quality, 77);
        assert_eq!(
            reloaded.extra.get("z_scalar"),
            Some(&toml::Value::Integer(42))
        );
        assert_eq!(
            reloaded.extra.get("alpha_flag"),
            Some(&toml::Value::Boolean(true))
        );
    }

    #[test]
    fn test_validate_custom_profile_rejects_invalid_and_accepts_valid() {
        let valid_profile = ProfileConfig {
            quality: Some(88),
            crf: None,
            preset: None,
            bitrate: None,
            dpi: None,
            lossless: None,
        };
        assert!(validate_custom_profile("", &valid_profile).is_err());
        assert!(validate_custom_profile("   ", &valid_profile).is_err());
        assert!(validate_custom_profile("bad/name", &valid_profile).is_err());
        assert!(validate_custom_profile("has space", &valid_profile).is_err());
        assert!(validate_custom_profile(&"a".repeat(65), &valid_profile).is_err());

        for builtin in ["web", "balanced", "archive", "lossless", "WEB", "Balanced"] {
            assert!(validate_custom_profile(builtin, &valid_profile).is_err());
        }

        let empty_profile = ProfileConfig::default();
        assert!(validate_custom_profile("my_profile", &empty_profile).is_err());

        assert_eq!(
            validate_custom_profile("  social-hq_1  ", &valid_profile).unwrap(),
            "social-hq_1"
        );
    }

    #[test]
    fn test_config_regression_profile_preservation_under_json_update() {
        let raw_initial_toml = r#"
[general]
notification_enabled = true
language = "tr"

[context_menu]
enabled_actions = ["convert_webp", "convert_png"]

[image]
quality = 85
lossless = false

[video]
crf = 23
preset = "medium"
lossless = false
hwaccel = "auto"

[audio]
bitrate = "320k"

[document]
pdf_dpi = 300

[profiles.discord_preset]
quality = 70
bitrate = "96k"
lossless = false

[profiles.web_opt_extreme]
quality = 65
crf = 30
preset = "veryfast"
lossless = false

[custom_thirdparty_section]
feature_flag = true
version = 2
"#;

        let mut config: Config =
            toml::from_str(raw_initial_toml).expect("Failed to deserialize initial configuration");

        assert!(config.profiles.contains_key("discord_preset"));
        assert!(config.profiles.contains_key("web_opt_extreme"));
        assert!(config.extra.contains_key("custom_thirdparty_section"));

        let gui_save_payload = r#"{
            "general": {
                "notification_enabled": false,
                "language": "en"
            },
            "image": {
                "quality": 95,
                "lossless": true
            },
            "video": {
                "crf": 18,
                "preset": "slow",
                "lossless": false,
                "hwaccel": "nvenc"
            },
            "context_menu": {
                "enabled_actions": ["convert_avif", "convert_jxl"]
            }
        }"#;

        config
            .update_from_json(gui_save_payload)
            .expect("Failed to apply GUI update payload");

        let serialized_toml =
            toml::to_string_pretty(&config).expect("Failed to serialize updated configuration");

        let reloaded: Config =
            toml::from_str(&serialized_toml).expect("Failed to parse serialized TOML");

        assert!(!reloaded.general.notification_enabled);
        assert_eq!(reloaded.general.language.as_deref(), Some("en"));
        assert_eq!(reloaded.image.quality, 95);
        assert!(reloaded.image.lossless);
        assert_eq!(reloaded.video.crf, 18);
        assert_eq!(reloaded.video.preset, "slow");
        assert_eq!(reloaded.video.hwaccel, "nvenc");
        assert_eq!(
            reloaded.context_menu.enabled_actions,
            vec!["convert_avif", "convert_jxl"]
        );

        assert!(
            reloaded.profiles.contains_key("discord_preset"),
            "REGRESSION: discord_preset was deleted!"
        );
        assert_eq!(reloaded.profiles["discord_preset"].quality, Some(70));
        assert_eq!(
            reloaded.profiles["discord_preset"].bitrate.as_deref(),
            Some("96k")
        );

        assert!(
            reloaded.profiles.contains_key("web_opt_extreme"),
            "REGRESSION: web_opt_extreme was deleted!"
        );
        assert_eq!(reloaded.profiles["web_opt_extreme"].quality, Some(65));
        assert_eq!(reloaded.profiles["web_opt_extreme"].crf, Some(30));

        assert!(
            reloaded.extra.contains_key("custom_thirdparty_section"),
            "REGRESSION: custom_thirdparty_section was deleted!"
        );
    }

    #[test]
    fn test_config_regression_cli_set_preserves_profiles() {
        let raw_initial_toml = r#"
[general]
notification_enabled = true

[context_menu]
enabled_actions = []

[image]
quality = 85
lossless = false

[video]
crf = 23
preset = "medium"
lossless = false

[audio]
bitrate = "320k"

[document]
pdf_dpi = 300

[profiles.my_saved_preset]
quality = 45
lossless = true
"#;

        let mut config: Config = toml::from_str(raw_initial_toml).unwrap();
        assert!(config.profiles.contains_key("my_saved_preset"));

        config.set_key_value("image.quality", "50").unwrap();
        config.set_key_value("video.hwaccel", "vaapi").unwrap();

        let serialized = toml::to_string_pretty(&config).unwrap();
        let reloaded: Config = toml::from_str(&serialized).unwrap();

        assert_eq!(reloaded.image.quality, 50);
        assert_eq!(reloaded.video.hwaccel, "vaapi");
        assert!(
            reloaded.profiles.contains_key("my_saved_preset"),
            "REGRESSION: CLI set deleted my_saved_preset!"
        );
        assert_eq!(reloaded.profiles["my_saved_preset"].quality, Some(45));
    }

    #[test]
    fn test_config_v060_fields_defaults_set_get_and_json_update() {
        let cfg = Config::default();
        assert!(cfg.general.skip_if_larger);
        assert!(cfg.context_menu.dolphin_top_level);
        assert!(!cfg.context_menu.dolphin_flat_menu);
        assert!(cfg.context_menu.pinned_actions.is_empty());

        // Legacy TOML omitting new fields must retain defaults (including dolphin_top_level = true)
        let parsed: Config = toml::from_str(&minimal_toml("")).unwrap();
        assert!(parsed.general.skip_if_larger);
        assert!(parsed.context_menu.dolphin_top_level);
        assert!(!parsed.context_menu.dolphin_flat_menu);
        assert!(parsed.context_menu.pinned_actions.is_empty());

        let mut mut_cfg = Config::default();
        mut_cfg
            .set_key_value("general.skip_if_larger", "true")
            .unwrap();
        mut_cfg
            .set_key_value("context_menu.dolphin_top_level", "false")
            .unwrap();
        mut_cfg
            .set_key_value("context_menu.dolphin_flat_menu", "true")
            .unwrap();
        mut_cfg
            .set_key_value("context_menu.pinned_actions", "compress_photo, to_webp")
            .unwrap();

        assert_eq!(
            mut_cfg.get_key_value("general.skip_if_larger").as_deref(),
            Some("true")
        );
        assert_eq!(
            mut_cfg
                .get_key_value("context_menu.dolphin_top_level")
                .as_deref(),
            Some("false")
        );
        assert_eq!(
            mut_cfg
                .get_key_value("context_menu.dolphin_flat_menu")
                .as_deref(),
            Some("true")
        );
        assert_eq!(
            mut_cfg
                .get_key_value("context_menu.pinned_actions")
                .as_deref(),
            Some("compress_photo,to_webp")
        );

        let payload = r#"{
            "general": { "skip_if_larger": false },
            "context_menu": {
                "dolphin_top_level": true,
                "dolphin_flat_menu": false,
                "pinned_actions": ["to_avif"]
            }
        }"#;
        mut_cfg.update_from_json(payload).unwrap();
        assert!(!mut_cfg.general.skip_if_larger);
        assert!(mut_cfg.context_menu.dolphin_top_level);
        assert!(!mut_cfg.context_menu.dolphin_flat_menu);
        assert_eq!(mut_cfg.context_menu.pinned_actions, vec!["to_avif"]);
    }

    fn unique_config_test_dir(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "konvert_cfg_test_{}_{}_{}",
            tag,
            std::process::id(),
            CNT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_pinned_and_enabled_actions_migration_and_dedup_preserves_order() {
        let dir = unique_config_test_dir("migrate_dedup");
        let cfg_path = dir.join("config.toml");
        let raw = r#"
[context_menu]
enabled_actions = [
    "to_webp",
    "discord_8mb_video",
    "to_mp4",
    "discord_20mb_video",
    "discord_8mb_photo",
    "to_webp",
    "discord_20mb_photo"
]
pinned_actions = [
    "discord_8mb_photo",
    "to_avif",
    "discord_8mb_video",
    "discord_20mb_photo",
    "to_avif",
    "discord_20mb_video"
]
"#;
        fs::write(&cfg_path, raw).unwrap();

        let loaded = Config::load_from_path(&cfg_path);
        assert_eq!(
            loaded.context_menu.enabled_actions,
            vec![
                "to_webp",
                "discord_20mb_video",
                "to_mp4",
                "discord_20mb_photo"
            ]
        );
        assert_eq!(
            loaded.context_menu.pinned_actions,
            vec!["discord_20mb_photo", "to_avif", "discord_20mb_video"]
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_corrupt_config_backup_and_recovery_uses_lock() {
        let dir = unique_config_test_dir("corrupt_lock");
        let cfg_path = dir.join("config.toml");
        let bak_path = dir.join("config.toml.bak");
        let lock_path = dir.join("config.toml.lock");
        let corrupt_payload = "[[[ broken toml ===";
        fs::write(&cfg_path, corrupt_payload).unwrap();

        // Read-only load leaves corrupt file untouched and does not create backup.
        let ro = Config::load_readonly_from_path(&cfg_path);
        assert_eq!(ro.general.naming_mode, "replace");
        assert!(!bak_path.exists());
        assert_eq!(fs::read_to_string(&cfg_path).unwrap(), corrupt_payload);

        // Writable load backs up corrupt file under config.toml.lock and writes clean defaults.
        let recovered = Config::load_from_path(&cfg_path);
        assert_eq!(recovered.general.naming_mode, "replace");
        assert!(bak_path.exists());
        assert_eq!(fs::read_to_string(&bak_path).unwrap(), corrupt_payload);
        assert!(lock_path.exists());
        let valid_again: Config = toml::from_str(&fs::read_to_string(&cfg_path).unwrap()).unwrap();
        assert_eq!(valid_again.image.quality, 85);

        let _ = fs::remove_dir_all(&dir);
    }
}
