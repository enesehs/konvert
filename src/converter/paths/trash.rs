use anyhow::{Result, bail};
use std::fs;
use std::path::{Path, PathBuf};

use super::{NamingMode, claimed_outputs, normalize_logical_path, paths_refer_to_same_target};

pub(super) fn percent_encode_trash_bytes(raw: &[u8]) -> String {
    let mut out = String::with_capacity(raw.len());
    for &byte in raw {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(byte as char);
            }
            b => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn trash_absolute_path_no_deref(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        normalize_logical_path(path)
    } else if let Ok(cwd) = std::env::current_dir() {
        normalize_logical_path(&cwd.join(path))
    } else {
        normalize_logical_path(path)
    };
    if let (Some(parent), Some(file_name)) = (abs.parent(), abs.file_name())
        && let Ok(canon_parent) = fs::canonicalize(parent)
    {
        return canon_parent.join(file_name);
    }
    abs
}

fn move_path_to_trash_dest(path: &Path, dest_path: &Path, info_path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    match fs::rename(path, dest_path) {
        Ok(()) => Ok(()),
        Err(rename_err) => {
            #[cfg(unix)]
            let is_exdev = rename_err.raw_os_error() == Some(libc::EXDEV);
            #[cfg(not(unix))]
            let is_exdev = true;

            if !is_exdev {
                let _ = fs::remove_file(info_path);
                return Err(rename_err.into());
            }

            if meta.file_type().is_symlink() {
                let target = fs::read_link(path).inspect_err(|_| {
                    let _ = fs::remove_file(info_path);
                })?;
                #[cfg(unix)]
                if let Err(e) = std::os::unix::fs::symlink(&target, dest_path) {
                    let _ = fs::remove_file(info_path);
                    let _ = fs::remove_file(dest_path);
                    return Err(e.into());
                }
                #[cfg(not(unix))]
                {
                    let _ = target;
                    let _ = fs::remove_file(info_path);
                    bail!("{}", crate::i18n::t("err_trash_symlink_cross_fs"));
                }
                if let Err(e) = fs::remove_file(path) {
                    let _ = fs::remove_file(info_path);
                    let _ = fs::remove_file(dest_path);
                    return Err(e.into());
                }
                return Ok(());
            }

            if meta.is_dir() {
                let _ = fs::remove_file(info_path);
                return Err(rename_err.into());
            }

            if let Err(e) = fs::copy(path, dest_path) {
                let _ = fs::remove_file(info_path);
                let _ = fs::remove_file(dest_path);
                return Err(e.into());
            }
            if let Err(e) = fs::remove_file(path) {
                let _ = fs::remove_file(info_path);
                let _ = fs::remove_file(dest_path);
                return Err(e.into());
            }
            Ok(())
        }
    }
}

/// Moves `path` into the specified FreeDesktop Trash directory (`files/` + `info/*.trashinfo`)
/// following the FreeDesktop Trash Spec v1.0. Never permanently deletes without a Trash copy.
pub fn move_to_trash_in_dir(path: &Path, trash_dir: &Path) -> Result<PathBuf> {
    if fs::symlink_metadata(path).is_err() {
        bail!(
            "{}: {}",
            crate::i18n::t("err_trash_missing_file"),
            path.display()
        );
    }
    let files_dir = trash_dir.join("files");
    let info_dir = trash_dir.join("info");
    fs::create_dir_all(&files_dir)?;
    fs::create_dir_all(&info_dir)?;

    let abs_path = trash_absolute_path_no_deref(path);

    let base_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "file".to_string());
    let base_stem = Path::new(&base_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&base_name);
    let base_ext = Path::new(&base_name).extension().and_then(|e| e.to_str());

    let deletion_date = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    #[cfg(unix)]
    let encoded_path = {
        use std::os::unix::ffi::OsStrExt;
        percent_encode_trash_bytes(abs_path.as_os_str().as_bytes())
    };
    #[cfg(not(unix))]
    let encoded_path = percent_encode_trash_bytes(abs_path.to_string_lossy().as_bytes());
    let trashinfo_body = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        encoded_path, deletion_date
    );

    // Atomically reserve a unique `.trashinfo` entry first (per FreeDesktop Trash Spec).
    let mut chosen_name: Option<(String, PathBuf, PathBuf)> = None;
    for idx in 0..=9999u32 {
        let candidate_name = if idx == 0 {
            base_name.clone()
        } else if let Some(ext) = base_ext {
            format!("{}_{}.{}", base_stem, idx + 1, ext)
        } else {
            format!("{}_{}", base_stem, idx + 1)
        };
        let info_path = info_dir.join(format!("{}.trashinfo", candidate_name));
        let dest_path = files_dir.join(&candidate_name);
        if fs::symlink_metadata(&dest_path).is_ok() {
            continue;
        }
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&info_path)
        {
            Ok(mut f) => {
                use std::io::Write;
                if let Err(e) = f.write_all(trashinfo_body.as_bytes()) {
                    let _ = fs::remove_file(&info_path);
                    return Err(e.into());
                }
                chosen_name = Some((candidate_name, info_path, dest_path));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }

    let (_, info_path, dest_path) = chosen_name
        .ok_or_else(|| anyhow::anyhow!("{}", crate::i18n::t("err_trash_unique_entry")))?;

    move_path_to_trash_dest(path, &dest_path, &info_path)?;

    Ok(dest_path)
}

/// Safely moves `path` to the desktop Trash (never permanently deletes).
/// Prefers `gio trash` / `kioclient` / `trash-put` and falls back to native XDG Trash Spec.
pub fn move_to_trash(path: &Path) -> Result<()> {
    if fs::symlink_metadata(path).is_err() {
        return Ok(());
    }

    if crate::deps::command_exists("gio")
        && let Ok(status) = std::process::Command::new("gio")
            .arg("trash")
            .arg("--")
            .arg(path)
            .status()
        && status.success()
    {
        return Ok(());
    }

    if crate::deps::command_exists("kioclient")
        && let Ok(status) = std::process::Command::new("kioclient")
            .arg("move")
            .arg("--")
            .arg(path)
            .arg("trash:/")
            .status()
        && status.success()
    {
        return Ok(());
    }

    if crate::deps::command_exists("trash-put")
        && let Ok(status) = std::process::Command::new("trash-put")
            .arg("--")
            .arg(path)
            .status()
        && status.success()
    {
        return Ok(());
    }

    let trash_dir = directories::BaseDirs::new()
        .map(|d| d.data_local_dir().join("Trash"))
        .ok_or_else(|| anyhow::anyhow!("{}", crate::i18n::t("err_trash_dir_resolve")))?;
    move_to_trash_in_dir(path, &trash_dir)?;
    Ok(())
}

/// Moves `input_path` to Trash only when `output_path` is distinct, exists, and is non-empty.
pub fn trash_original_after_success(input_path: &Path, output_path: &Path) -> Result<()> {
    if paths_refer_to_same_target(input_path, output_path) {
        return Ok(());
    }
    if !output_path.exists() {
        bail!("{}", crate::i18n::t("err_trash_output_missing"));
    }
    let output_non_empty = if output_path.is_dir() {
        fs::read_dir(output_path)
            .map(|mut it| it.next().is_some())
            .unwrap_or(false)
    } else {
        fs::metadata(output_path)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
    };
    if !output_non_empty {
        bail!("{}", crate::i18n::t("err_trash_output_empty"));
    }
    move_to_trash(input_path)
}

/// Restores `<orig_stem>.<out_ext>` (or `<file_name>.<out_ext>` in Append mode when extension changed)
/// after `trash_original_after_success` has moved `input_path` to Trash.
/// Only renames when `custom_output_dir` is `None`, `input_path` no longer exists, both share
/// the same parent directory, `output_path` is a file, and the clean target path does not exist.
pub fn restore_clean_name_after_trash(
    input_path: &Path,
    output_path: &Path,
    custom_output_dir: Option<&Path>,
    naming: NamingMode,
) -> PathBuf {
    if custom_output_dir.is_some()
        || fs::symlink_metadata(input_path).is_ok()
        || !output_path.exists()
        || output_path.is_dir()
    {
        return output_path.to_path_buf();
    }

    let in_parent = input_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let out_parent = output_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !paths_refer_to_same_target(in_parent, out_parent) {
        return output_path.to_path_buf();
    }

    let Some(orig_stem) = input_path.file_stem().and_then(|s| s.to_str()) else {
        return output_path.to_path_buf();
    };
    let orig_ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let Some(out_ext) = output_path.extension().and_then(|e| e.to_str()) else {
        return output_path.to_path_buf();
    };

    let clean_name = match naming {
        NamingMode::Append if !orig_ext.is_empty() && !orig_ext.eq_ignore_ascii_case(out_ext) => {
            let file_name = input_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(orig_stem);
            format!("{}.{}", file_name, out_ext)
        }
        _ => format!("{}.{}", orig_stem, out_ext),
    };

    let clean_path = out_parent.join(clean_name);
    if paths_refer_to_same_target(&clean_path, output_path) {
        return output_path.to_path_buf();
    }

    let mut claimed = match claimed_outputs().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if !claimed.contains(&clean_path)
        && fs::symlink_metadata(&clean_path).is_err()
        && fs::rename(output_path, &clean_path).is_ok()
    {
        claimed.remove(output_path);
        claimed.insert(clean_path.clone());
        return clean_path;
    }

    output_path.to_path_buf()
}
