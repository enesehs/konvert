use crate::converter::{self, ConvertOptions};
use crate::process::{remove_pid_lock, write_pid_lock};
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

const MAX_STDIN_BYTES: u64 = 512 * 1024 * 1024;

struct PidLockGuard;

impl PidLockGuard {
    fn acquire() -> Self {
        write_pid_lock();
        Self
    }
}

impl Drop for PidLockGuard {
    fn drop(&mut self) {
        remove_pid_lock();
    }
}

struct TempPathGuard(PathBuf);

impl Drop for TempPathGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn read_stdin_prefix(reader: &mut impl std::io::Read, max_bytes: usize) -> Result<Vec<u8>> {
    let mut buf = Vec::with_capacity(max_bytes);
    let mut chunk = [0u8; 1024];
    while buf.len() < max_bytes {
        let to_read = (max_bytes - buf.len()).min(chunk.len());
        let n = reader
            .read(&mut chunk[..to_read])
            .context("Failed to read from stdin")?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Ok(buf)
}

fn create_private_stdin_temp(ext: &str) -> Result<(PathBuf, std::fs::File)> {
    let temp_dir = std::env::temp_dir();
    let pid = std::process::id();
    for attempt in 0..16u32 {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = temp_dir.join(format!(
            "konvert_stdin_{}_{}_{}.{}",
            pid, unique, attempt, ext
        ));
        let mut open_opts = std::fs::OpenOptions::new();
        open_opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            open_opts.mode(0o600);
        }
        match open_opts.open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    bail!("Failed to create secure temporary file for stdin conversion")
}

fn target_produces_dir(action: &converter::TargetAction, detected: &str) -> bool {
    matches!(
        action,
        converter::TargetAction::Frames | converter::TargetAction::SplitPdf
    ) || matches!(
        action,
        converter::TargetAction::Convert(fmt)
            if detected == "pdf" && matches!(fmt.as_str(), "png" | "jpg" | "jpeg")
    )
}

fn copy_stdin_with_limit(
    prefix: &[u8],
    reader: &mut impl std::io::Read,
    writer: &mut impl std::io::Write,
    max_bytes: u64,
) -> Result<u64> {
    use std::io::Read;

    let prefix_len = prefix.len() as u64;
    if prefix_len > max_bytes {
        bail!(
            "Stdin input exceeds maximum allowed size of {} bytes",
            max_bytes
        );
    }

    writer.write_all(prefix)?;
    let remaining = max_bytes - prefix_len;
    let mut limited = reader.take(remaining);
    let copied =
        std::io::copy(&mut limited, writer).context("Failed to stream stdin to temporary file")?;

    if copied == remaining {
        let mut extra = [0u8; 1];
        loop {
            match reader.read(&mut extra) {
                Ok(0) => break,
                Ok(_) => bail!(
                    "Stdin input exceeds maximum allowed size of {} bytes",
                    max_bytes
                ),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e).context("Failed to stream stdin to temporary file"),
            }
        }
    }

    Ok(prefix_len + copied)
}

fn handle_stdin_output(
    action: &converter::TargetAction,
    output_path: &Path,
    piped_stdout: bool,
    out: &mut impl std::io::Write,
) -> Result<()> {
    if matches!(action, converter::TargetAction::DecodeQr) {
        // `decode_qr_image` already emitted the decoded QR payload to stdout.
        return Ok(());
    }

    if piped_stdout {
        if output_path.is_dir() {
            let _ = std::fs::remove_dir_all(output_path);
            bail!("Target produced a directory which cannot be streamed to stdout");
        }
        let _out_guard = TempPathGuard(output_path.to_path_buf());
        let mut out_file = std::fs::File::open(output_path)?;
        std::io::copy(&mut out_file, out)?;
        out.flush()?;
    } else {
        println!("Converted stdin -> {}", output_path.display());
    }

    Ok(())
}

/// Stdin üzerinden gelen baytları hedef formata dönüştürür.
pub fn run_stdin_conversion(
    opts: &ConvertOptions,
    dry_run: bool,
    output_dir: Option<&Path>,
) -> Result<()> {
    use std::io::{IsTerminal, Write};

    let mut stdin_lock = std::io::stdin().lock();
    let prefix = read_stdin_prefix(&mut stdin_lock, 4096)?;
    if prefix.is_empty() {
        bail!("Error: stdin was empty.");
    }

    let detected = converter::detect_extension_from_bytes(&prefix);
    let action = converter::TargetAction::parse(&opts.target)?;
    let piped_stdout = !std::io::stdout().is_terminal() && output_dir.is_none();

    if piped_stdout && target_produces_dir(&action, detected) {
        bail!(
            "Target '{}' produces a folder and cannot be streamed to stdout; pass -o <dir> instead",
            opts.target
        );
    }

    if dry_run {
        println!(
            "[Dry Run] Planning stdin conversion: detected format .{} -> target: {}",
            detected, opts.target
        );
        return Ok(());
    }

    let _pid_guard = PidLockGuard::acquire();
    let (temp_file, mut temp_handle) = create_private_stdin_temp(detected)?;
    let _in_guard = TempPathGuard(temp_file.clone());

    copy_stdin_with_limit(&prefix, &mut stdin_lock, &mut temp_handle, MAX_STDIN_BYTES)?;
    temp_handle.flush()?;
    drop(temp_handle);
    drop(stdin_lock);

    let mut effective_opts = opts.clone();
    effective_opts.delete_original = false;
    effective_opts.skip_same_ext = false;
    effective_opts.skip_if_larger = false;
    effective_opts.custom_output_dir = if piped_stdout {
        None
    } else {
        output_dir.map(Path::to_path_buf)
    };

    let output_path = converter::convert_single(&temp_file, &effective_opts)
        .map_err(|e| anyhow::anyhow!("Stdin conversion failed: {:#}", e))?;

    let mut out = std::io::stdout().lock();
    handle_stdin_output(&action, &output_path, piped_stdout, &mut out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_target_produces_dir_includes_split_pdf_and_frames() {
        assert!(target_produces_dir(
            &converter::TargetAction::SplitPdf,
            "pdf"
        ));
        assert!(target_produces_dir(&converter::TargetAction::Frames, "mp4"));
        assert!(target_produces_dir(
            &converter::TargetAction::Convert("png".to_string()),
            "pdf"
        ));
        assert!(!target_produces_dir(
            &converter::TargetAction::Convert("png".to_string()),
            "jpg"
        ));
        assert!(!target_produces_dir(
            &converter::TargetAction::DecodeQr,
            "png"
        ));
    }

    #[test]
    fn test_copy_stdin_with_limit_enforces_cap() {
        let prefix = b"1234";
        let mut reader = std::io::Cursor::new(b"5678".to_vec());
        let mut writer = Vec::new();
        let written = copy_stdin_with_limit(prefix, &mut reader, &mut writer, 8).unwrap();
        assert_eq!(written, 8);
        assert_eq!(writer, b"12345678");

        let mut reader_over = std::io::Cursor::new(b"56789".to_vec());
        let mut writer_over = Vec::new();
        let err = copy_stdin_with_limit(prefix, &mut reader_over, &mut writer_over, 8).unwrap_err();
        assert!(err.to_string().contains("maximum allowed size"));
    }

    #[test]
    fn test_handle_stdin_output_decode_qr_does_not_stream_raw_png() {
        let dir = std::env::temp_dir().join(format!(
            "konvert_stdin_test_{}_{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let png_path = dir.join("qr.png");
        std::fs::write(&png_path, b"\x89PNG\r\n\x1a\nRAW_PNG_BYTES").unwrap();

        let mut stdout_buf = Vec::new();
        handle_stdin_output(
            &converter::TargetAction::DecodeQr,
            &png_path,
            true,
            &mut stdout_buf,
        )
        .unwrap();
        assert!(
            stdout_buf.is_empty(),
            "DecodeQr piped mode must not write raw PNG bytes to stdout"
        );
        assert!(png_path.exists());

        // Normal converted output IS streamed to stdout and cleaned up
        let webp_path = dir.join("out.webp");
        std::fs::write(&webp_path, b"WEBP_DATA").unwrap();
        handle_stdin_output(
            &converter::TargetAction::Convert("webp".to_string()),
            &webp_path,
            true,
            &mut stdout_buf,
        )
        .unwrap();
        assert_eq!(stdout_buf, b"WEBP_DATA");
        assert!(!webp_path.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
