use anyhow::{Context, Result};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|m| (m.permissions().mode() & 0o111) != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Konvert Qt6 Ayarlar uygulamasını (`konvert-settings`) başlatır.
/// Çalıştırılabilir dosyayı sırasıyla mevcut ikilinin yanında, yerel dizinlerde ve sistem yollarında arar.
pub fn launch_settings_gui() -> Result<()> {
    launch_gui_with_args(&[])
}

/// Konvert Qt6 uygulamasını (`konvert-settings`) verilen CLI argümanlarıyla başlatır.
fn find_settings_binary() -> Option<PathBuf> {
    let mut candidates = Vec::new();

    if let Ok(exe) = std::env::current_exe() {
        candidates.push(exe.with_file_name("konvert-settings"));
        if let Some(parent) = exe.parent().and_then(|p| p.parent()) {
            candidates.push(parent.join("lib").join("konvert").join("konvert-settings"));
        }
    }

    if let Ok(home) = std::env::var("HOME") {
        let p = PathBuf::from(home);
        candidates.push(p.join(".local/bin/konvert-settings"));
        candidates.push(p.join(".local/lib/konvert/konvert-settings"));
    }

    candidates.push(PathBuf::from("/usr/lib/konvert/konvert-settings"));
    candidates.push(PathBuf::from("/usr/local/bin/konvert-settings"));
    candidates.push(PathBuf::from("/usr/bin/konvert-settings"));

    candidates.into_iter().find(|p| is_executable_file(p))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuiLargerAction {
    Keep,
    Skip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuiLargerPromptResponse {
    pub action: GuiLargerAction,
    pub remember: bool,
}

pub fn parse_larger_output_prompt_json(stdout: &str) -> Option<GuiLargerPromptResponse> {
    #[derive(serde::Deserialize)]
    struct RawResponse {
        action: String,
        #[serde(default)]
        remember: bool,
    }

    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed: RawResponse = serde_json::from_str(trimmed).ok()?;
    let action = match parsed.action.trim().to_ascii_lowercase().as_str() {
        "keep" => GuiLargerAction::Keep,
        "skip" => GuiLargerAction::Skip,
        _ => return None,
    };
    Some(GuiLargerPromptResponse {
        action,
        remember: parsed.remember,
    })
}

/// Invokes `konvert-settings --prompt-larger-output` in desktop sessions and parses
/// `{"action":"keep"|"skip","remember":bool}` from stdout. Returns `None` on failure
/// so callers safely fall back to keeping the output.
pub fn prompt_larger_output_gui(
    file_name: &str,
    orig_bytes: u64,
    out_bytes: u64,
) -> Option<GuiLargerPromptResponse> {
    let mut cmd = match find_settings_binary() {
        Some(path) => Command::new(path),
        None => Command::new("konvert-settings"),
    };
    cmd.args([
        "--prompt-larger-output",
        "--orig-bytes",
        &orig_bytes.to_string(),
        "--out-bytes",
        &out_bytes.to_string(),
        "--file",
        file_name,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());

    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_larger_output_prompt_json(&stdout)
}

pub fn launch_gui_with_args(args: &[String]) -> Result<()> {
    let mut cmd = match find_settings_binary() {
        Some(path) => Command::new(path),
        None => Command::new("konvert-settings"),
    };

    if !args.is_empty() {
        cmd.args(args);
    }

    let stderr_cfg = if std::io::stderr().is_terminal() {
        Stdio::inherit()
    } else {
        Stdio::null()
    };

    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr_cfg);

    cmd.spawn()
        .context("Failed to launch konvert settings GUI")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_executable_file_checks_type_and_mode() {
        let dir =
            std::env::temp_dir().join(format!("konvert_gui_exec_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        assert!(!is_executable_file(&dir));

        let plain = dir.join("plain.txt");
        std::fs::write(&plain, b"echo hi\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert!(!is_executable_file(&plain));

            std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(is_executable_file(&plain));
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
