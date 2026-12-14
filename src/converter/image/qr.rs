use anyhow::{Result, bail};
use std::path::Path;
use std::process::{Command, Stdio};

use super::formats::open_dynamic_image;

fn copy_to_clipboard_best_effort(text: &str) -> bool {
    use std::io::Write;
    let candidates: &[(&str, &[&str])] = &[
        ("wl-copy", &[]),
        ("xclip", &["-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--input"]),
    ];
    for &(cmd_name, args) in candidates {
        if !crate::deps::command_exists(cmd_name) {
            continue;
        }
        let Ok(mut child) = Command::new(cmd_name)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        if let Ok(status) = child.wait()
            && status.success()
        {
            return true;
        }
    }
    false
}

/// Decodes QR code(s) from an image offline using `rqrr`, prints the payload to stdout,
/// and copies it to the system clipboard (via `wl-copy` / `xclip` / `xsel`) if available.
pub fn decode_qr_image(input_path: &Path) -> Result<String> {
    if !input_path.exists() {
        bail!(
            "{}: {}",
            crate::i18n::t("err_input_not_found"),
            input_path.display()
        );
    }

    let img = open_dynamic_image(input_path)?;
    let luma = img.to_luma8();
    let (w, h) = (luma.width() as usize, luma.height() as usize);
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| {
        luma.get_pixel(x as u32, y as u32)[0]
    });
    let grids = prepared.detect_grids();
    let mut payloads = Vec::new();
    for grid in grids {
        if let Ok((_, content)) = grid.decode()
            && !content.is_empty()
        {
            payloads.push(content);
        }
    }

    if payloads.is_empty() {
        bail!(
            "{}: {}",
            crate::i18n::t("err_no_qr_found"),
            input_path.display()
        );
    }

    let combined = payloads.join("\n");
    println!("{}", combined);
    let _ = copy_to_clipboard_best_effort(&combined);
    Ok(combined)
}
