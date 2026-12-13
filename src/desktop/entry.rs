use anyhow::{Context, Result};
use directories::BaseDirs;
use std::fs;
use std::path::PathBuf;

#[allow(dead_code)]
pub fn get_desktop_entry_path() -> Result<PathBuf> {
    let base_dirs = BaseDirs::new().context("Kullanıcı ev dizini bulunamadı")?;
    let path = base_dirs
        .data_local_dir()
        .join("applications")
        .join("io.github.enesehs.konvert.desktop");
    Ok(path)
}

pub(crate) fn format_desktop_entry(exec_parts: &[String]) -> String {
    let exec = super::join_desktop_exec(exec_parts);
    format!(
        r#"[Desktop Entry]
Name=Konvert
Comment=Fast, lightweight, native file conversion and processing settings
Comment[tr]=Dosya dönüştürme ve işleme ayarları
Comment[de]=Einstellungen für Dateikonvertierung und -verarbeitung
Comment[fr]=Paramètres de conversion et de traitement de fichiers
Comment[es]=Ajustes de conversión y procesamiento de archivos
Comment[it]=Impostazioni di conversione ed elaborazione dei file
Comment[ru]=Настройки конвертации и обработки файлов
Comment[zh_CN]=文件转换和处理设置
Comment[ja]=ファイル変換および処理の設定
Exec={exec}
Icon=konvert
StartupWMClass=konvert-settings
Terminal=false
Type=Application
Categories=Utility;
Keywords=convert;donusturucu;settings;ayar;konvertieren;conversion;
"#,
        exec = exec
    )
}

#[allow(dead_code)]
pub fn install_desktop_entry(exec_path: Option<&str>) -> Result<PathBuf> {
    let path = get_desktop_entry_path()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let exec_parts = match exec_path {
        Some(e) => vec![e.to_string()],
        None => super::resolve_exec_command("konvert-settings"),
    };
    let content = format_desktop_entry(&exec_parts);

    fs::write(&path, content)?;

    if let Ok(mut perms) = fs::metadata(&path).map(|m| m.permissions()) {
        use std::os::unix::fs::PermissionsExt;
        perms.set_mode(0o755);
        let _ = fs::set_permissions(&path, perms);
    }

    Ok(path)
}

pub fn uninstall_desktop_entry() -> Result<bool> {
    let path = get_desktop_entry_path()?;
    if path.exists() {
        fs::remove_file(&path)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_desktop_entry_quotes_special_exec_and_multi_part_cmd() {
        let appimage_entry = format_desktop_entry(&[
            "/opt/My Apps/Konvert$1.AppImage".to_string(),
            "--settings".to_string(),
        ]);
        assert!(appimage_entry.contains("Exec=\"/opt/My Apps/Konvert\\\\$1.AppImage\" --settings"));

        let flatpak_entry = format_desktop_entry(&[
            "flatpak".to_string(),
            "run".to_string(),
            "--command=konvert-settings".to_string(),
            "io.github.enesehs.konvert".to_string(),
        ]);
        assert!(
            flatpak_entry
                .contains("Exec=flatpak run --command=konvert-settings io.github.enesehs.konvert")
        );
    }
}
