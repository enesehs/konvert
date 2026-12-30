use anyhow::Result;
use directories::ProjectDirs;
use std::fs;
use std::path::{Path, PathBuf};

use super::schema::{Config, ProfileConfig};

fn ensure_table<'a>(doc: &'a mut toml_edit::DocumentMut, key: &str) -> &'a mut toml_edit::Table {
    if !doc.get(key).is_some_and(toml_edit::Item::is_table) {
        doc[key] = toml_edit::Item::Table(toml_edit::Table::new());
    }
    match doc[key].as_table_mut() {
        Some(table) => table,
        None => unreachable!("inserted a toml_edit::Table immediately above"),
    }
}

fn set_value_preserving_decor(table: &mut toml_edit::Table, key: &str, new_val: toml_edit::Value) {
    if let Some(existing_val) = table.get_mut(key).and_then(toml_edit::Item::as_value_mut) {
        let decor = existing_val.decor().clone();
        *existing_val = new_val;
        *existing_val.decor_mut() = decor;
    } else {
        table.insert(key, toml_edit::Item::Value(new_val));
    }
}

fn set_or_remove_opt_str(table: &mut toml_edit::Table, key: &str, val: Option<&str>) {
    match val {
        Some(s) => set_value_preserving_decor(table, key, toml_edit::Value::from(s)),
        None => {
            table.remove(key);
        }
    }
}

fn set_or_remove_opt_i64(table: &mut toml_edit::Table, key: &str, val: Option<i64>) {
    match val {
        Some(n) => set_value_preserving_decor(table, key, toml_edit::Value::from(n)),
        None => {
            table.remove(key);
        }
    }
}

fn set_or_remove_opt_bool(table: &mut toml_edit::Table, key: &str, val: Option<bool>) {
    match val {
        Some(b) => set_value_preserving_decor(table, key, toml_edit::Value::from(b)),
        None => {
            table.remove(key);
        }
    }
}

fn build_string_array(items: &[String]) -> toml_edit::Array {
    let mut arr = toml_edit::Array::new();
    let multiline = items.len() > 4;
    for item in items {
        let mut val = toml_edit::Value::from(item.as_str());
        if multiline {
            val.decor_mut().set_prefix("\n    ");
        }
        arr.push_formatted(val);
    }
    if multiline {
        arr.set_trailing_comma(true);
        arr.set_trailing("\n");
    }
    arr
}

fn apply_profile_table(table: &mut toml_edit::Table, profile: &ProfileConfig) {
    set_or_remove_opt_i64(table, "quality", profile.quality.map(i64::from));
    set_or_remove_opt_i64(table, "crf", profile.crf.map(i64::from));
    set_or_remove_opt_str(table, "preset", profile.preset.as_deref());
    set_or_remove_opt_str(table, "bitrate", profile.bitrate.as_deref());
    set_or_remove_opt_i64(table, "dpi", profile.dpi.map(i64::from));
    set_or_remove_opt_bool(table, "lossless", profile.lossless);
}

fn acquire_config_lock(config_path: &Path, exclusive: bool) -> Result<crate::process::FileLock> {
    let lock_path = config_path.with_extension("toml.lock");
    if exclusive {
        crate::process::FileLock::lock_exclusive(&lock_path)
    } else {
        crate::process::FileLock::lock_shared(&lock_path)
    }
}

impl Config {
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

    /// Serializes `self` into TOML, updating an existing `config.toml` document in place
    /// via `toml_edit::DocumentMut` so user `#` comments, blank lines, and custom section
    /// ordering are preserved (ADR-0001). Falls back to [`Self::to_toml_string`] when no
    /// valid existing document is provided.
    pub fn to_toml_preserving(&self, existing: Option<&str>) -> Result<String> {
        let Some(raw) = existing else {
            return self.to_toml_string();
        };
        let Ok(mut doc) = raw.parse::<toml_edit::DocumentMut>() else {
            return self.to_toml_string();
        };

        // Ensure all extra keys carried on `self` exist in the document before updating known tables.
        for (k, v) in &self.extra {
            if doc.get(k).is_none()
                && let Ok(serialized) = toml::to_string_pretty(&toml::Value::Table(
                    [(k.clone(), v.clone())].into_iter().collect(),
                ))
                && let Ok(extra_doc) = serialized.parse::<toml_edit::DocumentMut>()
                && let Some(item) = extra_doc.get(k)
            {
                doc.insert(k, item.clone());
            }
        }

        {
            let general = ensure_table(&mut doc, "general");
            set_value_preserving_decor(
                general,
                "notification_enabled",
                toml_edit::Value::from(self.general.notification_enabled),
            );
            set_or_remove_opt_str(
                general,
                "output_directory",
                self.general.output_directory.as_deref(),
            );
            set_or_remove_opt_str(general, "language", self.general.language.as_deref());
            set_value_preserving_decor(
                general,
                "naming_mode",
                toml_edit::Value::from(self.general.naming_mode.as_str()),
            );
            set_value_preserving_decor(
                general,
                "delete_original",
                toml_edit::Value::from(self.general.delete_original),
            );
            set_value_preserving_decor(
                general,
                "skip_same_ext",
                toml_edit::Value::from(self.general.skip_same_ext),
            );
            set_value_preserving_decor(
                general,
                "skip_if_larger",
                toml_edit::Value::from(self.general.skip_if_larger),
            );
            set_value_preserving_decor(
                general,
                "discord_target_size",
                toml_edit::Value::from(self.general.discord_target_size.as_str()),
            );
            set_value_preserving_decor(
                general,
                "auto_strip_metadata",
                toml_edit::Value::from(self.general.auto_strip_metadata),
            );
            set_value_preserving_decor(
                general,
                "larger_convert_policy",
                toml_edit::Value::from(self.general.larger_convert_policy.as_str()),
            );
        }

        {
            let cm = ensure_table(&mut doc, "context_menu");
            set_value_preserving_decor(
                cm,
                "enabled_actions",
                toml_edit::Value::Array(build_string_array(&self.context_menu.enabled_actions)),
            );
            set_value_preserving_decor(
                cm,
                "dolphin_top_level",
                toml_edit::Value::from(self.context_menu.dolphin_top_level),
            );
            set_value_preserving_decor(
                cm,
                "dolphin_flat_menu",
                toml_edit::Value::from(self.context_menu.dolphin_flat_menu),
            );
            set_value_preserving_decor(
                cm,
                "pinned_actions",
                toml_edit::Value::Array(build_string_array(&self.context_menu.pinned_actions)),
            );
        }

        {
            let img = ensure_table(&mut doc, "image");
            set_value_preserving_decor(
                img,
                "quality",
                toml_edit::Value::from(i64::from(self.image.quality)),
            );
            set_value_preserving_decor(
                img,
                "lossless",
                toml_edit::Value::from(self.image.lossless),
            );
        }

        {
            let vid = ensure_table(&mut doc, "video");
            set_value_preserving_decor(
                vid,
                "crf",
                toml_edit::Value::from(i64::from(self.video.crf)),
            );
            set_value_preserving_decor(
                vid,
                "preset",
                toml_edit::Value::from(self.video.preset.as_str()),
            );
            set_value_preserving_decor(
                vid,
                "lossless",
                toml_edit::Value::from(self.video.lossless),
            );
            set_value_preserving_decor(
                vid,
                "hwaccel",
                toml_edit::Value::from(self.video.hwaccel.as_str()),
            );
        }

        {
            let aud = ensure_table(&mut doc, "audio");
            set_value_preserving_decor(
                aud,
                "bitrate",
                toml_edit::Value::from(self.audio.bitrate.as_str()),
            );
        }

        {
            let doc_sec = ensure_table(&mut doc, "document");
            set_value_preserving_decor(
                doc_sec,
                "pdf_dpi",
                toml_edit::Value::from(i64::from(self.document.pdf_dpi)),
            );
        }

        if self.profiles.is_empty() {
            if let Some(profiles_tbl) = doc
                .get_mut("profiles")
                .and_then(toml_edit::Item::as_table_mut)
            {
                let keys: Vec<String> = profiles_tbl.iter().map(|(k, _)| k.to_string()).collect();
                for k in keys {
                    profiles_tbl.remove(&k);
                }
            }
        } else {
            if !doc.get("profiles").is_some_and(toml_edit::Item::is_table) {
                let mut tbl = toml_edit::Table::new();
                tbl.set_implicit(true);
                doc["profiles"] = toml_edit::Item::Table(tbl);
            }
            if let Some(profiles_tbl) = doc
                .get_mut("profiles")
                .and_then(toml_edit::Item::as_table_mut)
            {
                let stale_keys: Vec<String> = profiles_tbl
                    .iter()
                    .map(|(k, _)| k.to_string())
                    .filter(|k| !self.profiles.contains_key(k))
                    .collect();
                for k in stale_keys {
                    profiles_tbl.remove(&k);
                }

                let mut sorted_names: Vec<&String> = self.profiles.keys().collect();
                sorted_names.sort();
                for name in sorted_names {
                    let profile = &self.profiles[name];
                    if !profiles_tbl
                        .get(name)
                        .is_some_and(toml_edit::Item::is_table)
                    {
                        profiles_tbl.insert(name, toml_edit::Item::Table(toml_edit::Table::new()));
                    }
                    if let Some(sub) = profiles_tbl
                        .get_mut(name)
                        .and_then(toml_edit::Item::as_table_mut)
                    {
                        apply_profile_table(sub, profile);
                    }
                }
            }
        }

        Ok(doc.to_string())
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
                                "{}: {} ({}).",
                                crate::i18n::t("warn_config_parse_defaults"),
                                path.display(),
                                err
                            );
                            return Self::default();
                        }

                        let _lock_file = match acquire_config_lock(path, true) {
                            Ok(file) => file,
                            Err(lock_err) => {
                                eprintln!(
                                    "{}: {} ({}).",
                                    crate::i18n::t("warn_config_lock_defaults"),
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

                            // Back up corrupt config file under lock instead of silently overwriting it.
                            let bak = path.with_extension("toml.bak");
                            eprintln!(
                                "{}: {} ({}) -> {}",
                                crate::i18n::t("warn_config_parse_backup"),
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
                        "{}: {} ({}).",
                        crate::i18n::t("warn_config_read_defaults"),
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
        let _lock_file = acquire_config_lock(path, true)?;

        self.save_to_path_unlocked(path)
    }

    fn save_to_path_unlocked(&self, path: &std::path::Path) -> Result<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let existing = fs::read_to_string(path).ok();
        let toml_str = self.to_toml_preserving(existing.as_deref())?;
        let tmp = path.with_extension(format!("toml.{}.tmp", std::process::id()));
        let tmp_guard = crate::converter::TempFileGuard::new(tmp.clone());
        fs::write(&tmp, toml_str)?;
        fs::rename(&tmp, path)?;
        tmp_guard.disarm();
        Ok(())
    }
}
