use anyhow::Result;
use directories::ProjectDirs;
use std::fs;
use std::path::{Path, PathBuf};

use super::schema::Config;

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
}
