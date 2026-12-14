use anyhow::{Context, Result, bail};

fn parse_semver(version: &str) -> Option<(u64, u64, u64)> {
    let clean = version.trim().trim_start_matches('v');
    let core = clean.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn is_newer_version(remote: &str, current: &str) -> bool {
    match (parse_semver(remote), parse_semver(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

fn validate_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= 64
        && tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// Queries GitHub Releases for a newer version of Konvert.
pub fn check_for_updates() -> Result<()> {
    let current_version = env!("CARGO_PKG_VERSION");
    println!(
        "{} (v{})",
        crate::i18n::t("update_checking"),
        current_version
    );

    let output = std::process::Command::new("curl")
        .args([
            "-fsSL",
            "--connect-timeout",
            "5",
            "--max-time",
            "10",
            "-H",
            "User-Agent: konvert",
            "https://api.github.com/repos/enesehs/konvert/releases/latest",
        ])
        .output()
        .with_context(|| crate::i18n::t("err_update_curl"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "{} ({}): {}",
            crate::i18n::t("err_update_query"),
            output.status,
            stderr.trim()
        );
    }

    let payload: serde_json::Value = serde_json::from_slice(&output.stdout)
        .with_context(|| crate::i18n::t("err_update_json"))?;
    let tag = payload
        .get("tag_name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| validate_tag(s))
        .ok_or_else(|| anyhow::anyhow!("{}", crate::i18n::t("err_update_tag")))?;

    if is_newer_version(tag, current_version) {
        println!(
            "\n[UPDATE] {}: {} (v{})",
            crate::i18n::t("update_available"),
            tag,
            current_version
        );
        println!("{}", crate::i18n::t("update_download_hint"));
        println!("  https://github.com/enesehs/konvert/releases/tag/{}", tag);
    } else {
        println!(
            "{} (v{}).",
            crate::i18n::t("update_up_to_date"),
            current_version
        );
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_parsing_and_comparison() {
        assert_eq!(parse_semver("v0.4.0"), Some((0, 4, 0)));
        assert_eq!(parse_semver("0.5.1-rc1"), Some((0, 5, 1)));
        assert!(is_newer_version("v0.5.0", "0.4.0"));
        assert!(!is_newer_version("v0.4.0", "0.4.0"));
        assert!(!is_newer_version("v0.3.9", "0.4.0"));
        assert!(!is_newer_version("v0.4.0", "0.5.0"));
    }

    #[test]
    fn test_validate_tag_rejects_control_chars() {
        assert!(validate_tag("v0.4.0"));
        assert!(validate_tag("v0.5.0-rc.1"));
        assert!(!validate_tag(""));
        assert!(!validate_tag("v0.4.0\nrm -rf /"));
    }
}
