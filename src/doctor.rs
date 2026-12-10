//! System dependency diagnostics and environment verification (`konvert --doctor`).

use std::process::Command;

#[derive(Debug, Clone, serde::Serialize)]
pub struct ToolCheck {
    pub name: &'static str,
    pub command: &'static str,
    pub required: bool,
    pub installed: bool,
    pub version: Option<String>,
    pub purpose: &'static str,
    pub arch_pkg: &'static str,
    pub deb_pkg: &'static str,
    pub fedora_pkg: &'static str,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DoctorReport {
    pub os: String,
    pub desktop: String,
    pub config_path: Option<String>,
    pub hwaccel: String,
    pub tools: Vec<ToolCheck>,
    pub all_required_installed: bool,
    pub missing_required: Vec<&'static str>,
    pub missing_optional: Vec<&'static str>,
}

pub const DIAGNOSTIC_TOOLS: &[(&str, &str, bool, &str, &str, &str, &str)] = &[
    (
        "FFmpeg",
        "ffmpeg",
        true,
        "doctor_purpose_ffmpeg",
        "ffmpeg",
        "ffmpeg",
        "ffmpeg",
    ),
    (
        "FFprobe",
        "ffprobe",
        true,
        "doctor_purpose_ffprobe",
        "ffmpeg",
        "ffmpeg",
        "ffmpeg",
    ),
    (
        "ImageMagick",
        "magick",
        false,
        "doctor_purpose_magick",
        "imagemagick",
        "imagemagick",
        "ImageMagick",
    ),
    (
        "Ghostscript",
        "gs",
        false,
        "doctor_purpose_gs",
        "ghostscript",
        "ghostscript",
        "ghostscript",
    ),
    (
        "QPDF",
        "qpdf",
        false,
        "doctor_purpose_qpdf",
        "qpdf",
        "qpdf",
        "qpdf",
    ),
    (
        "Poppler Utils",
        "pdftoppm",
        false,
        "doctor_purpose_pdftoppm",
        "poppler",
        "poppler-utils",
        "poppler-utils",
    ),
    (
        "LibreOffice",
        "soffice",
        false,
        "doctor_purpose_soffice",
        "libreoffice-fresh",
        "libreoffice",
        "libreoffice",
    ),
    (
        "JPEG XL Encoder",
        "cjxl",
        false,
        "doctor_purpose_cjxl",
        "libjxl",
        "libjxl-tools",
        "libjxl-utils",
    ),
    (
        "JPEG XL Decoder",
        "djxl",
        false,
        "doctor_purpose_djxl",
        "libjxl",
        "libjxl-tools",
        "libjxl-utils",
    ),
    (
        "Oxipng",
        "oxipng",
        false,
        "doctor_purpose_oxipng",
        "oxipng",
        "",
        "oxipng",
    ),
    (
        "Potrace",
        "potrace",
        false,
        "doctor_purpose_potrace",
        "potrace",
        "potrace",
        "potrace",
    ),
    (
        "cURL",
        "curl",
        false,
        "doctor_purpose_curl",
        "curl",
        "curl",
        "curl",
    ),
];

fn query_tool_version(cmd: &str) -> Option<String> {
    let out = match cmd {
        "ffmpeg" | "ffprobe" => Command::new(cmd).arg("-version").output().ok(),
        "magick" => Command::new("magick")
            .arg("-version")
            .output()
            .or_else(|_| Command::new("convert").arg("-version").output())
            .ok(),
        "gs" => Command::new("gs").arg("--version").output().ok(),
        "pdftoppm" => Command::new("pdftoppm").arg("-v").output().ok(),
        "soffice" => Command::new("soffice").arg("--version").output().ok(),
        "cjxl" => Command::new("cjxl").arg("--version").output().ok(),
        "djxl" => Command::new("djxl").arg("--version").output().ok(),
        "oxipng" => Command::new("oxipng").arg("--version").output().ok(),
        "potrace" => Command::new("potrace").arg("--version").output().ok(),
        _ => Command::new(cmd).arg("--version").output().ok(),
    };

    let output = out?;
    if !output.status.success() {
        return None;
    }
    let raw = if !output.stdout.is_empty() {
        String::from_utf8_lossy(&output.stdout).to_string()
    } else {
        String::from_utf8_lossy(&output.stderr).to_string()
    };

    let first_line = raw.lines().next().unwrap_or("").trim();
    if first_line.is_empty() {
        None
    } else {
        Some(first_line.to_string())
    }
}

pub fn diagnose() -> DoctorReport {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_else(|_| crate::i18n::t("doctor_unknown_desktop").to_string());
    let os = std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|content| {
            for line in content.lines() {
                if let Some(val) = line.strip_prefix("PRETTY_NAME=") {
                    return Some(val.trim_matches('"').to_string());
                }
            }
            None
        })
        .unwrap_or_else(|| "Linux".to_string());

    let config_path = crate::config::Config::config_path().map(|p| p.display().to_string());

    let mut tools = Vec::new();
    let mut missing_required = Vec::new();
    let mut missing_optional = Vec::new();

    for &(display_name, cmd, req, purpose, arch, deb, fedora) in DIAGNOSTIC_TOOLS {
        let is_installed = if cmd == "magick" {
            crate::deps::imagemagick_available()
        } else {
            crate::deps::command_exists(cmd)
        };

        let version = if is_installed {
            query_tool_version(cmd)
        } else {
            None
        };

        if !is_installed {
            if req {
                missing_required.push(cmd);
            } else {
                missing_optional.push(cmd);
            }
        }

        tools.push(ToolCheck {
            name: display_name,
            command: cmd,
            required: req,
            installed: is_installed,
            version,
            purpose: {
                let translated = crate::i18n::t(purpose);
                if translated.is_empty() && cmd == "qpdf" {
                    "Split and reorder PDF pages"
                } else {
                    translated
                }
            },
            arch_pkg: arch,
            deb_pkg: deb,
            fedora_pkg: fedora,
        });
    }

    let all_required_installed = missing_required.is_empty();
    let ffmpeg_installed = tools.iter().any(|t| t.command == "ffmpeg" && t.installed);
    let hwaccel = detect_hwaccel_summary(ffmpeg_installed);

    DoctorReport {
        os,
        desktop,
        config_path,
        hwaccel,
        tools,
        all_required_installed,
        missing_required,
        missing_optional,
    }
}

fn detect_hwaccel_summary(ffmpeg_installed: bool) -> String {
    if !ffmpeg_installed {
        return crate::i18n::t("doctor_hwaccel_no_ffmpeg").to_string();
    }
    let mut caps = Vec::new();
    if crate::converter::video::probe_nvenc() {
        if crate::converter::video::probe_av1_nvenc() {
            caps.push("NVENC (H.264/HEVC, AV1)".to_string());
        } else {
            caps.push("NVENC (H.264/HEVC)".to_string());
        }
    }
    if crate::converter::video::probe_vaapi() {
        let dev = crate::converter::video::probe_vaapi_device()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "VA-API".to_string());
        let mut codecs = vec!["H.264/HEVC"];
        if crate::converter::video::probe_vp9_vaapi() {
            codecs.push("VP9");
        }
        if crate::converter::video::probe_av1_vaapi() {
            codecs.push("AV1");
        }
        caps.push(format!("VA-API ({}: {})", dev, codecs.join("/")));
    }
    if caps.is_empty() {
        crate::i18n::t("doctor_hwaccel_cpu").to_string()
    } else {
        caps.join(" | ")
    }
}

fn collect_unique_packages<'a>(pkgs: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut unique = Vec::new();
    for pkg in pkgs {
        if !pkg.is_empty() && !unique.contains(&pkg) {
            unique.push(pkg);
        }
    }
    unique
}

pub fn print_doctor_report(report: &DoctorReport) {
    use crate::i18n::t;

    println!("{}", t("doctor_header"));
    println!("{} {}", t("doctor_os"), report.os);
    println!("{} {}", t("doctor_desktop"), report.desktop);
    println!("{} {}", t("doctor_hwaccel"), report.hwaccel);
    if let Some(cfg) = &report.config_path {
        println!("{} {}", t("doctor_config"), cfg);
    }
    println!();

    println!(
        "{:<20} {:<12} {:<10} {}",
        t("doctor_col_component"),
        t("doctor_col_status"),
        t("doctor_col_type"),
        t("doctor_col_detail")
    );
    println!("{:-<20} {:-<12} {:-<10} {:-<40}", "", "", "", "");

    for tool in &report.tools {
        let status_str = if tool.installed {
            "[PASS]"
        } else if tool.required {
            "[FAIL]"
        } else {
            "[OPTIONAL]"
        };

        let role_str = if tool.required {
            t("status_required")
        } else {
            t("status_optional")
        };

        let detail_str = if let Some(v) = &tool.version {
            v.as_str()
        } else {
            tool.purpose
        };

        println!(
            "{:<20} {:<12} {:<10} {}",
            tool.name, status_str, role_str, detail_str
        );
    }

    println!();

    if report.all_required_installed && report.missing_optional.is_empty() {
        println!("{}", t("doctor_all_ok"));
    } else if report.all_required_installed {
        println!("{}", t("doctor_missing_optional"));
    } else {
        println!("{}", t("doctor_missing_required"));
    }

    let all_missing: Vec<&ToolCheck> = report.tools.iter().filter(|t| !t.installed).collect();
    if !all_missing.is_empty() {
        println!();
        println!("{}", t("doctor_install_hint"));

        let arch_pkgs = collect_unique_packages(all_missing.iter().map(|t| t.arch_pkg));
        let deb_pkgs = collect_unique_packages(all_missing.iter().map(|t| t.deb_pkg));
        let fedora_pkgs = collect_unique_packages(all_missing.iter().map(|t| t.fedora_pkg));

        if !arch_pkgs.is_empty() {
            println!("  * Arch Linux:    sudo pacman -S {}", arch_pkgs.join(" "));
        }
        if !deb_pkgs.is_empty() {
            println!("  * Debian/Ubuntu: sudo apt install {}", deb_pkgs.join(" "));
        }
        if !fedora_pkgs.is_empty() {
            println!(
                "  * Fedora:        sudo dnf install {}",
                fedora_pkgs.join(" ")
            );
        }
    }

    if let Some(kf_ver) = detect_kf6_version()
        && is_kio_629_bug_affected(&kf_ver)
    {
        println!();
        println!(
            "[WARNING] KDE Frameworks {} detected (KIO 6.29.* may be affected by KDE Bug 524239 affecting Trash/file operations; upgrade to KF >= 6.30 if Trash fails).",
            kf_ver
        );
    }
}

fn detect_kf6_version() -> Option<String> {
    let out = Command::new("kf6-config").arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines() {
        if let Some(val) = line.strip_prefix("KDE Frameworks:") {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn is_kio_629_bug_affected(kf_version: &str) -> bool {
    let trimmed = kf_version.trim();
    trimmed == "6.29" || trimmed.starts_with("6.29.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_diagnose_produces_report() {
        let report = diagnose();
        assert!(!report.tools.is_empty());
        assert_eq!(report.tools.len(), DIAGNOSTIC_TOOLS.len());
        assert!(!report.hwaccel.is_empty());
    }

    #[test]
    fn test_query_tool_version_nonexistent() {
        assert!(query_tool_version("non_existent_tool_12345").is_none());
    }

    #[test]
    fn test_collect_unique_packages_dedups_and_skips_empty() {
        let res = collect_unique_packages(["ffmpeg", "ffmpeg", "", "libjxl", "libjxl", ""]);
        assert_eq!(res, vec!["ffmpeg", "libjxl"]);
    }

    #[test]
    fn test_doctor_includes_qpdf_and_kio_629_detection() {
        let report = diagnose();
        let qpdf = report.tools.iter().find(|t| t.command == "qpdf");
        assert!(qpdf.is_some(), "DIAGNOSTIC_TOOLS must include qpdf");
        assert!(!qpdf.unwrap().required);
        assert!(!qpdf.unwrap().purpose.is_empty());

        assert!(is_kio_629_bug_affected("6.29.0"));
        assert!(is_kio_629_bug_affected("6.29.1"));
        assert!(!is_kio_629_bug_affected("6.30.0"));
        assert!(!is_kio_629_bug_affected("6.28.0"));
    }
}
