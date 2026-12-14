use std::sync::OnceLock;

static CURRENT_LANG: OnceLock<Language> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    En,
    Tr,
    De,
    Fr,
    Es,
    It,
    Ru,
    Zh,
    Ja,
}

impl Language {
    pub fn current() -> Self {
        *CURRENT_LANG.get_or_init(Self::detect_from_env)
    }

    /// Applies the configured language (if any); otherwise falls back to system locale.
    /// Calls after the first initialization are ignored (`OnceLock`).
    pub fn init(language_code: Option<&str>) {
        let lang = language_code
            .and_then(Self::from_code)
            .unwrap_or_else(Self::detect_from_env);
        let _ = CURRENT_LANG.set(lang);
    }

    fn from_code(code: &str) -> Option<Self> {
        let code = code.trim().to_lowercase();
        let code = code.split([':', '.', '@']).next().unwrap_or("");
        let code = code.split(['_', '-']).next().unwrap_or("");
        match code {
            "tr" => Some(Language::Tr),
            "de" => Some(Language::De),
            "fr" => Some(Language::Fr),
            "es" => Some(Language::Es),
            "it" => Some(Language::It),
            "ru" => Some(Language::Ru),
            "zh" => Some(Language::Zh),
            "ja" => Some(Language::Ja),
            "en" => Some(Language::En),
            _ => None,
        }
    }

    fn is_c_posix_locale(val: &str) -> bool {
        let upper = val.trim().to_ascii_uppercase();
        upper == "C" || upper == "POSIX" || upper.starts_with("C.") || upper.starts_with("POSIX.")
    }

    fn detect_from_env() -> Self {
        Self::detect_from_env_with(|k| std::env::var(k).ok())
    }

    fn detect_from_env_with<F>(get: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        // GNU gettext precedence: if LC_ALL / LC_MESSAGES / LANG is C or POSIX, ignore LANGUAGE.
        let base_locale = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|key| {
            get(key)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        });
        if base_locale.as_deref().is_some_and(Self::is_c_posix_locale) {
            return Language::En;
        }

        if let Some(language_list) = get("LANGUAGE") {
            for candidate in language_list.split(':') {
                let trimmed = candidate.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if Self::is_c_posix_locale(trimmed) {
                    return Language::En;
                }
                if let Some(lang) = Self::from_code(trimmed) {
                    return lang;
                }
            }
        }

        base_locale
            .as_deref()
            .and_then(Self::from_code)
            .unwrap_or(Language::En)
    }
}

/// Applies the configured language (if any). Must be called before `t()`.
pub fn init(language_code: Option<&str>) {
    Language::init(language_code);
}

pub fn t(key: &str) -> &str {
    t_lang(key, Language::current())
}

pub fn t_lang(key: &str, lang: Language) -> &str {
    crate::i18n_generated::lookup(key, lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_language_from_code() {
        assert_eq!(Language::from_code("tr_TR.UTF-8"), Some(Language::Tr));
        assert_eq!(Language::from_code("de_DE"), Some(Language::De));
        assert_eq!(Language::from_code("zh_CN"), Some(Language::Zh));
        assert_eq!(Language::from_code("ja"), Some(Language::Ja));
        assert_eq!(Language::from_code("tr:de"), Some(Language::Tr));
        assert_eq!(Language::from_code("en_US"), Some(Language::En));
        assert_eq!(Language::from_code("xx_YY"), None);
        assert_eq!(Language::from_code(""), None);
    }

    #[test]
    fn test_detect_from_env_gnu_gettext_rules() {
        let lang_fallback = Language::detect_from_env_with(|k| match k {
            "LANGUAGE" => Some("pt_BR:es:en".to_string()),
            _ => None,
        });
        assert_eq!(lang_fallback, Language::Es);

        let lc_all_c = Language::detect_from_env_with(|k| match k {
            "LANGUAGE" => Some("tr".to_string()),
            "LC_ALL" => Some("C".to_string()),
            _ => None,
        });
        assert_eq!(lc_all_c, Language::En);

        let lc_all_posix = Language::detect_from_env_with(|k| match k {
            "LANGUAGE" => Some("tr".to_string()),
            "LC_ALL" => Some("POSIX".to_string()),
            _ => None,
        });
        assert_eq!(lc_all_posix, Language::En);

        let empty_lc_all = Language::detect_from_env_with(|k| match k {
            "LC_ALL" => Some("".to_string()),
            "LANG" => Some("tr_TR.UTF-8".to_string()),
            _ => None,
        });
        assert_eq!(empty_lc_all, Language::Tr);
    }

    #[test]
    fn test_t_lang_translations() {
        assert_eq!(t_lang("status_ok", Language::En), "OK");
        assert_eq!(t_lang("status_missing", Language::Tr), "EKSİK");
        assert_eq!(t_lang("status_missing", Language::En), "MISSING");
        assert_eq!(t_lang("action_compress", Language::Tr), "Sıkıştırma");
        assert_eq!(t_lang("action_compress", Language::En), "Compress");
        assert_eq!(
            t_lang("action_to_svg", Language::Tr),
            "SVG Olarak Vektörleştir"
        );
        assert_eq!(
            t_lang("action_to_svg", Language::En),
            "Trace to SVG (Vectorize)"
        );
        assert_eq!(
            t_lang("doctor_purpose_curl", Language::En),
            "Online GitHub release update checks (--check-update)"
        );
    }

    #[test]
    fn test_unknown_key_returns_key() {
        let key = "nonexistent_i18n_key_xyz";
        assert_eq!(t_lang(key, Language::En), key);
        assert_eq!(t_lang(key, Language::Tr), key);
        assert_eq!(t_lang(key, Language::Ja), key);
        assert_eq!(t(key), key);
    }
}
