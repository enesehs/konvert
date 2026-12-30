use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

pub fn ffmpeg_cmd_with_pre_args<I, S>(input: &Path, pre_args: I) -> std::process::Command
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let mut cmd = std::process::Command::new("ffmpeg");
    cmd.args(["-nostdin", "-y"]);
    cmd.args(pre_args);
    cmd.args(["-protocol_whitelist", "file,pipe", "-i"])
        .arg(sanitize_cli_path(input));
    cmd
}

/// Builds a hardened `ffmpeg` command for `input` (`-nostdin`, `-y`, `-protocol_whitelist file,pipe`).
pub fn ffmpeg_cmd(input: &Path) -> std::process::Command {
    ffmpeg_cmd_with_pre_args(input, std::iter::empty::<&std::ffi::OsStr>())
}

/// Builds a hardened `ffprobe` command with `-v error`, `-protocol_whitelist file,pipe`,
/// and sanitized input path as `OsStr`/`OsString`.
pub fn ffprobe_cmd(input: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new("ffprobe");
    cmd.args(["-v", "error", "-protocol_whitelist", "file,pipe", "-i"])
        .arg(sanitize_cli_path(input));
    cmd
}

/// Builds a Ghostscript command with clean non-shell, sandboxed defaults.
pub fn gs_cmd() -> std::process::Command {
    let mut cmd = std::process::Command::new("gs");
    cmd.args([
        "-dSAFER",
        "-dBATCH",
        "-dNOPAUSE",
        "-dQUIET",
        "-sDEVICE=pdfwrite",
    ]);
    cmd
}

pub fn sanitize_cli_path(path: &Path) -> PathBuf {
    if path.as_os_str().is_empty() {
        return PathBuf::from(".");
    }
    if path.as_os_str() == "-" {
        return PathBuf::from("-");
    }
    if path.is_absolute()
        || matches!(
            path.components().next(),
            Some(std::path::Component::CurDir | std::path::Component::ParentDir)
        )
    {
        return path.to_path_buf();
    }
    Path::new(".").join(path)
}

pub(super) fn sanitize_cli_dir(dir: &Path) -> PathBuf {
    if dir.as_os_str().is_empty() || dir.as_os_str() == "." {
        return PathBuf::from(".");
    }
    if dir.as_os_str() == "-" {
        return PathBuf::from("./-");
    }
    sanitize_cli_path(dir)
}

/// Escapes an input path argument for ImageMagick (`magick` / `convert`), neutralizing
/// leading `-` flags, relative `:` coder prefixes, and `[...]` / `*` / `?` globbing or
/// sub-image selection hazards.
pub fn im_input_arg(path: &Path) -> OsString {
    let sanitized = sanitize_cli_path(path);
    #[cfg(unix)]
    {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let bytes = sanitized.as_os_str().as_bytes();
        let mut out = Vec::with_capacity(bytes.len() + 4);
        for &b in bytes {
            if matches!(b, b'[' | b']' | b'*' | b'?') {
                out.push(b'\\');
            }
            out.push(b);
        }
        OsString::from_vec(out)
    }
    #[cfg(not(unix))]
    {
        let s = sanitized.to_string_lossy();
        let mut out = String::with_capacity(s.len() + 4);
        for ch in s.chars() {
            if matches!(ch, '[' | ']' | '*' | '?') {
                out.push('\\');
            }
            out.push(ch);
        }
        OsString::from(out)
    }
}

pub(super) fn safe_temp_dir_no_percent() -> PathBuf {
    let tmp = std::env::temp_dir();
    if tmp.to_string_lossy().contains('%') {
        PathBuf::from("/tmp")
    } else {
        tmp
    }
}

/// Returns a directory path safe for pattern-based CLI tools (`ffmpeg`, `gs`, `pdfseparate`,
/// `pdftoppm`). When `dir` contains `%`, allocates a unique staging directory path under the
/// system temp directory; otherwise sanitizes `dir` against leading `-` and `:`.
pub fn safe_dir_for_pattern(dir: &Path) -> PathBuf {
    if dir.to_string_lossy().contains('%') {
        static STAGE_COUNTER: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        let cnt = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
        return safe_temp_dir_no_percent().join(format!(
            "konvert-stage-{}-{}",
            std::process::id(),
            cnt
        ));
    }
    sanitize_cli_dir(dir)
}
