//! External tool dependency availability checks with PATH-aware caching.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

struct PathLookupCache {
    path_var: OsString,
    entries: HashMap<String, bool>,
}

fn path_cache() -> &'static RwLock<PathLookupCache> {
    static CACHE: OnceLock<RwLock<PathLookupCache>> = OnceLock::new();
    CACHE.get_or_init(|| {
        RwLock::new(PathLookupCache {
            path_var: OsString::new(),
            entries: HashMap::new(),
        })
    })
}

/// Checks whether an executable command exists in PATH.
///
/// Results are cached per `(PATH, name)` so batch conversions avoid repeated
/// `stat()` walks across every directory in `$PATH`. Changing `$PATH`
/// automatically invalidates cached entries.
pub fn command_exists(name: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };

    if let Ok(guard) = path_cache().read()
        && guard.path_var == path_var
        && let Some(&found) = guard.entries.get(name)
    {
        return found;
    }

    let found = command_exists_in_paths(name, &path_var);

    if let Ok(mut guard) = path_cache().write() {
        if guard.path_var != path_var {
            guard.path_var = path_var;
            guard.entries.clear();
        }
        guard.entries.insert(name.to_string(), found);
    }

    found
}

fn command_exists_in_paths(name: &str, path_var: &OsStr) -> bool {
    std::env::split_paths(path_var).any(|dir| {
        let candidate: PathBuf = dir.join(name);
        let Ok(meta) = std::fs::metadata(&candidate) else {
            return false;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            meta.is_file() && (meta.permissions().mode() & 0o111 != 0)
        }
        #[cfg(not(unix))]
        {
            meta.is_file()
        }
    })
}

/// Accepts `convert` (ImageMagick 6) if `magick` is not installed.
pub fn imagemagick_available() -> bool {
    command_exists("magick") || command_exists("convert")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_known_command_exists() {
        // `sh` is present in PATH on virtually every Unix/Linux system.
        assert!(command_exists("sh"));
        assert!(!command_exists("konvert-olmayan-bir-arac"));
    }

    #[cfg(unix)]
    #[test]
    fn test_command_exists_requires_executable_bit() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("konvert_deps_exec_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let non_exec = dir.join("not_exec_tool");
        std::fs::write(&non_exec, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&non_exec, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!command_exists_in_paths("not_exec_tool", dir.as_os_str()));

        let exec = dir.join("exec_tool");
        std::fs::write(&exec, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&exec, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(command_exists_in_paths("exec_tool", dir.as_os_str()));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn test_command_exists_cache_invalidates_on_path_change() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("konvert_deps_cache_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let tool = dir.join("konvert_fake_cached_tool_xyz");
        std::fs::write(&tool, b"#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();

        assert!(command_exists_in_paths(
            "konvert_fake_cached_tool_xyz",
            dir.as_os_str()
        ));
        assert!(!command_exists_in_paths(
            "konvert_fake_cached_tool_xyz",
            OsStr::new("")
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
