use anyhow::{Context, Result, bail};
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use super::{TEMP_DOC_COUNTER, TempDirGuard, TempFileGuard};
use crate::converter::OutputPolicy;
use std::sync::MutexGuard;

static SOFFICE_MUTEX: Mutex<()> = Mutex::new(());

pub(super) fn acquire_soffice_lock() -> MutexGuard<'static, ()> {
    SOFFICE_MUTEX.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
pub(super) fn reset_soffice_lock_poison() {
    SOFFICE_MUTEX.clear_poison();
}

pub(super) fn encode_file_uri(path: &Path) -> String {
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes()
    };
    #[cfg(not(unix))]
    let bytes = path.to_string_lossy().into_owned().into_bytes();

    let mut out = String::from("file://");
    for &b in bytes {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub(super) fn build_soffice_pdf_command(
    input_path: &Path,
    profile_dir: &Path,
    out_dir: &Path,
) -> Command {
    let mut cmd = Command::new("soffice");
    cmd.arg(format!(
        "-env:UserInstallation={}",
        encode_file_uri(profile_dir)
    ))
    .arg("--headless")
    .arg("--convert-to")
    .arg("pdf")
    .arg("--outdir")
    .arg(crate::converter::sanitize_cli_path(out_dir))
    .arg(crate::converter::sanitize_cli_path(input_path));
    cmd
}

pub fn convert_to_pdf_via_soffice(
    input_path: &Path,
    output_path: &Path,
    target_dir: &Path,
) -> Result<PathBuf> {
    convert_to_pdf_via_soffice_with_policy(
        input_path,
        output_path,
        target_dir,
        OutputPolicy::default(),
    )
}

pub fn convert_to_pdf_via_soffice_with_policy(
    input_path: &Path,
    output_path: &Path,
    _target_dir: &Path,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    let count = TEMP_DOC_COUNTER.fetch_add(1, Ordering::Relaxed);
    let ts = chrono::Local::now().timestamp_nanos_opt().unwrap_or(0);
    let raw_profile = std::env::temp_dir().join(format!(
        "konvert_soffice_{}_{}_{}",
        std::process::id(),
        ts,
        count
    ));
    let temp_profile = if !raw_profile.is_absolute()
        && let Ok(cwd) = std::env::current_dir()
    {
        cwd.join(&raw_profile)
    } else {
        raw_profile
    };
    let temp_outdir = std::env::temp_dir().join(format!(
        "konvert_soffice_out_{}_{}_{}",
        std::process::id(),
        ts,
        count
    ));
    fs::create_dir_all(&temp_profile)?;
    fs::create_dir_all(&temp_outdir)?;
    let _profile_guard = TempDirGuard::new(temp_profile.clone());
    let _outdir_guard = TempDirGuard::new(temp_outdir.clone());

    // Paralel LibreOffice kilit çatışmasını önlemek için süreç içi kilit ve bağımsız profil
    let lock = acquire_soffice_lock();
    let mut cmd = build_soffice_pdf_command(input_path, &temp_profile, &temp_outdir);
    let output = crate::process::run_tracked_output(&mut cmd);
    drop(lock);

    let out = match output {
        Ok(o) if o.status.success() => o,
        Ok(o) => {
            let detail = String::from_utf8_lossy(&o.stderr);
            let trimmed = detail.trim();
            if trimmed.is_empty() {
                bail!("{}", crate::i18n::t("err_soffice_failed"));
            }
            bail!("{}: {}", crate::i18n::t("err_soffice_failed"), trimmed);
        }
        Err(err) => {
            if crate::process::is_cancelled_error(&err) {
                return Err(err);
            }
            bail!("{}", crate::i18n::t("err_soffice_failed"));
        }
    };
    let _ = out;

    let input_stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| anyhow::anyhow!("Geçersiz dosya adı"))?;
    let expected_pdf = temp_outdir.join(format!("{}.pdf", input_stem));
    let generated = if expected_pdf.exists() {
        expected_pdf
    } else {
        fs::read_dir(&temp_outdir)?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .find(|p| {
                p.extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
            })
            .ok_or_else(|| anyhow::anyhow!("{}", crate::i18n::t("err_soffice_failed")))?
    };

    let pending = crate::converter::PendingOutput::new(output_path);
    fs::rename(&generated, pending.path()).or_else(|_| {
        fs::copy(&generated, pending.path())?;
        Ok::<(), anyhow::Error>(())
    })?;
    pending.commit_with_policy(policy)
}

pub fn write_html_document(
    title: &str,
    header: Option<&str>,
    text_content: &str,
    output_path: &Path,
) -> Result<PathBuf> {
    write_html_document_with_policy(
        title,
        header,
        text_content,
        output_path,
        OutputPolicy::default(),
    )
}

pub fn write_html_document_with_policy(
    title: &str,
    header: Option<&str>,
    text_content: &str,
    output_path: &Path,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    let paragraphs = text_content
        .split("\n\n")
        .map(|p| format!("<p>{}</p>", html_escape::encode_text(p)))
        .collect::<Vec<_>>()
        .join("\n");

    let header_html = if let Some(h) = header {
        format!(
            "<div class=\"header\">{}</div>",
            html_escape::encode_text(h)
        )
    } else {
        String::new()
    };

    let html = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>{}</title>\
        <style>body{{font-family:sans-serif;padding:3rem;line-height:1.6;background:#fdfdfd;color:#222;max-width:800px;margin:auto;}}\
        .header{{border-bottom:2px solid #ccc;padding-bottom:10px;margin-bottom:20px;font-weight:bold;}}\
        p{{margin-bottom:1em;}}</style>\
        </head><body>{}{}</body></html>",
        html_escape::encode_text(title),
        header_html,
        paragraphs
    );
    let pending = crate::converter::PendingOutput::new(output_path);
    fs::write(pending.path(), html)?;
    pending.commit_with_policy(policy)
}

const MAX_DOC_XML_BYTES: u64 = 50 * 1024 * 1024;

pub(super) fn read_limited_xml<R: Read>(
    mut reader: R,
    max_bytes: u64,
    path_hint: &Path,
) -> Result<String> {
    let mut raw = Vec::new();
    reader
        .by_ref()
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut raw)?;
    if raw.len() as u64 > max_bytes {
        bail!(
            "{}: {} (max: {} MB)",
            crate::i18n::t("err_doc_size_limit"),
            path_hint.display(),
            max_bytes / (1024 * 1024)
        );
    }
    String::from_utf8(raw).map_err(anyhow::Error::new)
}

pub fn convert_udf(
    input_path: &Path,
    target_format: &str,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    convert_udf_with_policy(
        input_path,
        target_format,
        custom_output_dir,
        OutputPolicy::default(),
    )
}

pub fn convert_udf_with_policy(
    input_path: &Path,
    target_format: &str,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    let output_path = crate::converter::claim_output_path_with_policy(
        crate::converter::determine_output_path_with_policy(
            input_path,
            target_format,
            custom_output_dir,
            policy,
        ),
        policy,
    )?;
    crate::converter::ensure_parent_dir(&output_path)?;

    let mut xml_content = String::new();
    let mut is_zip = false;

    let file = BufReader::new(File::open(input_path)?);
    if let Ok(mut archive) = zip::ZipArchive::new(file) {
        is_zip = true;
        if let Ok(zip_file) = archive.by_name("content.xml") {
            xml_content = read_limited_xml(zip_file, MAX_DOC_XML_BYTES, input_path)?;
        }
    }

    // Fallback for legacy uncompressed plain-XML UDF files (with 50 MB DoS guard),
    // but never treat ZIP archives (empty PK\x05\x06 or corrupt PK\x03\x04) as plain XML.
    if xml_content.is_empty() {
        if is_zip {
            bail!("{}", crate::i18n::t("err_udf_read_text"));
        }
        let mut magic = [0u8; 4];
        let mut f = BufReader::new(File::open(input_path)?);
        let n = f.read(&mut magic)?;
        if n >= 4 && matches!(&magic[..4], b"PK\x03\x04" | b"PK\x05\x06" | b"PK\x07\x08") {
            bail!("{}", crate::i18n::t("err_udf_read_text"));
        }
        let f_full = BufReader::new(File::open(input_path)?);
        xml_content = read_limited_xml(f_full, MAX_DOC_XML_BYTES, input_path)?;
    }

    let text_content = extract_text_from_xml(&xml_content);
    if text_content.is_empty() {
        bail!("{}", crate::i18n::t("err_udf_read_text"));
    }

    match target_format.to_lowercase().as_str() {
        "html" => write_html_document_with_policy(
            "UYAP UDF Belgesi",
            Some("T.C. ADALET BAKANLIĞI - UYAP DOKÜMANI"),
            &text_content,
            &output_path,
            policy,
        ),
        "txt" | "text" => {
            let pending = crate::converter::PendingOutput::new(&output_path);
            fs::write(pending.path(), text_content)?;
            pending.commit_with_policy(policy)
        }
        "pdf" => {
            let target_dir = crate::converter::get_output_dir(input_path, custom_output_dir);
            let count = TEMP_DOC_COUNTER.fetch_add(1, Ordering::Relaxed);
            let temp_html = std::env::temp_dir().join(format!(
                "udf_temp_{}_{}_{}.html",
                std::process::id(),
                chrono::Local::now().timestamp_nanos_opt().unwrap_or(0),
                count
            ));
            let _html_guard = TempFileGuard::new(temp_html.clone());

            write_html_document(
                "UYAP UDF Belgesi",
                Some("T.C. ADALET BAKANLIĞI - UYAP DOKÜMANI"),
                &text_content,
                &temp_html,
            )?;

            convert_to_pdf_via_soffice_with_policy(&temp_html, &output_path, &target_dir, policy)
                .with_context(|| {
                    "UDF -> PDF dönüşümü için sisteminizde LibreOffice (soffice) kurulu olmalıdır"
                })
        }
        _ => {
            bail!(
                "{}: UDF -> .{}",
                crate::i18n::t("err_unsupported_conversion"),
                target_format
            );
        }
    }
}

pub fn convert_docx(
    input_path: &Path,
    target_format: &str,
    custom_output_dir: Option<&Path>,
) -> Result<PathBuf> {
    convert_docx_with_policy(
        input_path,
        target_format,
        custom_output_dir,
        OutputPolicy::default(),
    )
}

pub fn convert_docx_with_policy(
    input_path: &Path,
    target_format: &str,
    custom_output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    let output_path = crate::converter::claim_output_path_with_policy(
        crate::converter::determine_output_path_with_policy(
            input_path,
            target_format,
            custom_output_dir,
            policy,
        ),
        policy,
    )?;
    crate::converter::ensure_parent_dir(&output_path)?;

    if target_format.eq_ignore_ascii_case("pdf") {
        let target_dir = crate::converter::get_output_dir(input_path, custom_output_dir);
        return convert_to_pdf_via_soffice_with_policy(
            input_path,
            &output_path,
            &target_dir,
            policy,
        );
    }

    let file = BufReader::new(File::open(input_path)?);
    let mut archive = zip::ZipArchive::new(file)?;

    let text_content = extract_docx_text_with_budget(&mut archive, input_path, MAX_DOC_XML_BYTES)?;

    match target_format.to_lowercase().as_str() {
        "html" => {
            write_html_document_with_policy("Doküman", None, &text_content, &output_path, policy)
        }
        "txt" | "text" => {
            let pending = crate::converter::PendingOutput::new(&output_path);
            fs::write(pending.path(), text_content)?;
            pending.commit_with_policy(policy)
        }
        _ => {
            bail!(
                "{}: DOCX -> .{}",
                crate::i18n::t("err_unsupported_conversion"),
                target_format
            );
        }
    }
}

pub(super) fn extract_docx_text_with_budget<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    input_path: &Path,
    total_budget: u64,
) -> Result<String> {
    // Belge bileşenlerini tara: üstbilgi, ana metin, dipnotlar, sonnotlar ve altbilgiler
    let mut header_names = Vec::new();
    let mut footer_names = Vec::new();
    let mut footnote_names = Vec::new();
    let mut endnote_names = Vec::new();
    let mut has_document_xml = false;

    for name in archive.file_names().flatten() {
        if name == "word/document.xml" {
            has_document_xml = true;
        } else if name.starts_with("word/header") && name.ends_with(".xml") {
            header_names.push(name.to_string());
        } else if name.starts_with("word/footer") && name.ends_with(".xml") {
            footer_names.push(name.to_string());
        } else if name.starts_with("word/footnotes") && name.ends_with(".xml") {
            footnote_names.push(name.to_string());
        } else if name.starts_with("word/endnotes") && name.ends_with(".xml") {
            endnote_names.push(name.to_string());
        }
    }
    header_names.sort();
    footer_names.sort();
    footnote_names.sort();
    endnote_names.sort();

    let mut full_text_sections = Vec::new();
    let mut remaining_budget = total_budget;

    // 1. Üstbilgiler (Headers)
    for h_name in &header_names {
        let h_xml = read_docx_part(archive, h_name, &mut remaining_budget, input_path)?;
        let h_text = extract_text_from_xml(&h_xml);
        if !h_text.is_empty() {
            full_text_sections.push(h_text);
        }
    }

    // 2. Ana Belge (word/document.xml)
    if has_document_xml {
        let main_xml = read_docx_part(
            archive,
            "word/document.xml",
            &mut remaining_budget,
            input_path,
        )?;
        let main_text = extract_text_from_xml(&main_xml);
        if !main_text.is_empty() {
            full_text_sections.push(main_text);
        }
    }

    // 3. Dipnotlar (Footnotes)
    for fn_name in &footnote_names {
        let fn_xml = read_docx_part(archive, fn_name, &mut remaining_budget, input_path)?;
        let fn_text = extract_text_from_xml(&fn_xml);
        if !fn_text.is_empty() {
            full_text_sections.push(format!("--- Dipnotlar ---\n{}", fn_text));
        }
    }

    // 4. Sonnotlar (Endnotes)
    for en_name in &endnote_names {
        let en_xml = read_docx_part(archive, en_name, &mut remaining_budget, input_path)?;
        let en_text = extract_text_from_xml(&en_xml);
        if !en_text.is_empty() {
            full_text_sections.push(format!("--- Sonnotlar ---\n{}", en_text));
        }
    }

    // 5. Altbilgiler (Footers)
    for f_name in &footer_names {
        let f_xml = read_docx_part(archive, f_name, &mut remaining_budget, input_path)?;
        let f_text = extract_text_from_xml(&f_xml);
        if !f_text.is_empty() {
            full_text_sections.push(f_text);
        }
    }

    if full_text_sections.is_empty() {
        bail!(
            "{}: {}",
            crate::i18n::t("err_docx_read_text"),
            input_path.display()
        );
    }

    Ok(full_text_sections.join("\n\n"))
}

fn read_docx_part<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    part_name: &str,
    remaining_budget: &mut u64,
    input_path: &Path,
) -> Result<String> {
    let entry = archive
        .by_name(part_name)
        .with_context(|| format!("DOCX bileşeni okunamadı: {}", part_name))?;
    let xml = read_limited_xml(entry, *remaining_budget, input_path)?;
    *remaining_budget = remaining_budget.saturating_sub(xml.len() as u64);
    Ok(xml)
}

fn decode_xml_entity(entity: &str) -> Option<char> {
    if entity.eq_ignore_ascii_case("amp") {
        return Some('&');
    }
    if entity.eq_ignore_ascii_case("lt") {
        return Some('<');
    }
    if entity.eq_ignore_ascii_case("gt") {
        return Some('>');
    }
    if entity.eq_ignore_ascii_case("quot") {
        return Some('"');
    }
    if entity.eq_ignore_ascii_case("apos") {
        return Some('\'');
    }
    if entity.eq_ignore_ascii_case("nbsp") {
        return Some(' ');
    }
    if let Some(hex) = entity
        .strip_prefix("#x")
        .or_else(|| entity.strip_prefix("#X"))
    {
        return u32::from_str_radix(hex, 16).ok().and_then(char::from_u32);
    }
    if let Some(dec) = entity.strip_prefix('#') {
        return dec.parse::<u32>().ok().and_then(char::from_u32);
    }
    None
}

pub(super) fn unescape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;

    while let Some(rel_amp) = input[cursor..].find('&') {
        let amp = cursor + rel_amp;
        out.push_str(&input[cursor..amp]);

        let rest = &input[amp + 1..];
        let mut semi_byte = None;
        for (idx, ch) in rest.char_indices() {
            if idx > 16 {
                break;
            }
            if ch == ';' {
                semi_byte = Some(idx);
                break;
            }
            if ch.is_whitespace() || ch == '<' || ch == '&' {
                break;
            }
        }

        if let Some(semi) = semi_byte
            && let Some(decoded) = decode_xml_entity(&rest[..semi])
        {
            out.push(decoded);
            cursor = amp + 1 + semi + 1;
            continue;
        }

        out.push('&');
        cursor = amp + 1;
    }
    out.push_str(&input[cursor..]);
    out
}

fn is_xml_skipped_tag(tag_token: &str) -> bool {
    if matches!(
        tag_token,
        "w:del"
            | "del"
            | "w:deltext"
            | "deltext"
            | "w:delinstrtext"
            | "delinstrtext"
            | "w:instrtext"
            | "instrtext"
            | "wp:posoffset"
            | "posoffset"
            | "style"
            | "script"
            | "head"
    ) {
        return true;
    }
    tag_token.ends_with("pr") && !matches!(tag_token, "w:tr" | "tr")
}

pub fn extract_text_from_xml(xml: &str) -> String {
    let mut result = String::with_capacity(xml.len() / 2);
    let mut raw_text = String::new();
    let mut chars = xml.chars().peekable();
    let mut skip_stack: Vec<String> = Vec::new();
    let mut table_cell_depth: usize = 0;
    let mut need_cell_space = false;

    let flush_raw = |raw: &mut String, out: &mut String, need_space: &mut bool| {
        if !raw.is_empty() {
            let decoded = unescape_xml(raw);
            if *need_space && !decoded.trim().is_empty() {
                if !out.is_empty() && !out.ends_with([' ', '\t', '\n']) {
                    out.push(' ');
                }
                *need_space = false;
            }
            out.push_str(&decoded);
            raw.clear();
        }
    };

    while let Some(ch) = chars.next() {
        if ch == '<' {
            let mut tag_peek = String::new();
            while let Some(&next_ch) = chars.peek() {
                if next_ch == '>' || tag_peek.len() >= 8 {
                    break;
                }
                tag_peek.push(next_ch);
                chars.next();
            }

            if tag_peek.starts_with("![CDATA[") {
                let mut cdata = String::new();
                let mut end_count = 0usize;
                for c in chars.by_ref() {
                    if c == ']' {
                        end_count += 1;
                    } else if c == '>' && end_count >= 2 {
                        while end_count > 2 {
                            cdata.push(']');
                            end_count -= 1;
                        }
                        break;
                    } else {
                        while end_count > 0 {
                            cdata.push(']');
                            end_count -= 1;
                        }
                        cdata.push(c);
                    }
                }
                if skip_stack.is_empty() && !cdata.is_empty() {
                    flush_raw(&mut raw_text, &mut result, &mut need_cell_space);
                    if need_cell_space && !cdata.trim().is_empty() {
                        if !result.is_empty() && !result.ends_with([' ', '\t', '\n']) {
                            result.push(' ');
                        }
                        need_cell_space = false;
                    }
                    result.push_str(&cdata);
                }
                continue;
            }

            if tag_peek.starts_with("!--") {
                let tail: String = tag_peek.chars().skip(3).collect();
                let mut dash_count = tail.chars().rev().take_while(|&c| c == '-').count();
                let already_closed = tail.ends_with("--") && chars.peek() == Some(&'>');
                if already_closed {
                    chars.next();
                    continue;
                }
                for c in chars.by_ref() {
                    if c == '-' {
                        dash_count += 1;
                    } else if c == '>' && dash_count >= 2 {
                        break;
                    } else {
                        dash_count = 0;
                    }
                }
                continue;
            }

            let mut tag_name = tag_peek;
            let mut quote: Option<char> = None;
            for c in tag_name.chars() {
                match (quote, c) {
                    (None, '"' | '\'') => quote = Some(c),
                    (Some(q), ch) if ch == q => quote = None,
                    _ => {}
                }
            }
            if chars.peek() == Some(&'>') && quote.is_none() {
                chars.next();
            } else {
                for c in chars.by_ref() {
                    match (quote, c) {
                        (None, '"' | '\'') => {
                            quote = Some(c);
                            tag_name.push(c);
                        }
                        (Some(q), ch) if ch == q => {
                            quote = None;
                            tag_name.push(c);
                        }
                        (None, '>') => break,
                        _ => tag_name.push(c),
                    }
                }
            }

            let tag_body = tag_name.trim();
            if tag_body.starts_with('?') || tag_body.starts_with('!') {
                continue;
            }

            let is_closing = tag_body.starts_with('/');
            let is_self_closing = !is_closing && tag_body.ends_with('/');
            let tag_token = tag_body
                .trim_start_matches('/')
                .trim_end_matches('/')
                .trim()
                .split(|c: char| c.is_whitespace())
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();

            if tag_token.is_empty() {
                continue;
            }

            if !skip_stack.is_empty() {
                if is_closing {
                    if let Some(pos) = skip_stack.iter().rposition(|t| t == &tag_token) {
                        skip_stack.truncate(pos);
                    }
                } else if !is_self_closing && is_xml_skipped_tag(&tag_token) {
                    skip_stack.push(tag_token);
                }
                continue;
            }

            flush_raw(&mut raw_text, &mut result, &mut need_cell_space);

            if is_xml_skipped_tag(&tag_token) {
                if !is_closing && !is_self_closing {
                    skip_stack.push(tag_token);
                }
                continue;
            }

            let is_cell = matches!(tag_token.as_str(), "w:tc" | "tc" | "td" | "th");
            let is_row = matches!(tag_token.as_str(), "w:tr" | "tr");
            let is_para = matches!(
                tag_token.as_str(),
                "w:p"
                    | "p"
                    | "div"
                    | "li"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
                    | "text:p"
                    | "text:h"
            );
            let is_break = matches!(tag_token.as_str(), "br" | "w:br" | "text:line-break");

            if is_cell {
                if is_closing {
                    table_cell_depth = table_cell_depth.saturating_sub(1);
                    need_cell_space = false;
                    if !result.ends_with('\t') && !result.ends_with('\n') {
                        result.push('\t');
                    }
                } else if is_self_closing {
                    if !result.ends_with('\t') && !result.ends_with('\n') {
                        result.push('\t');
                    }
                } else {
                    table_cell_depth += 1;
                    need_cell_space = false;
                }
            } else if is_row {
                if is_closing {
                    need_cell_space = false;
                    if !result.ends_with('\n') {
                        result.push('\n');
                    }
                }
            } else if is_para {
                if is_closing {
                    if table_cell_depth == 0 {
                        if !result.ends_with('\n') {
                            result.push('\n');
                        }
                    } else {
                        need_cell_space = true;
                    }
                } else if is_self_closing
                    && table_cell_depth == 0
                    && !result.is_empty()
                    && !result.ends_with('\n')
                {
                    result.push('\n');
                }
            } else if is_break && !is_closing {
                if table_cell_depth == 0 {
                    result.push('\n');
                } else {
                    need_cell_space = true;
                }
            } else if matches!(tag_token.as_str(), "w:tab" | "text:tab") && !is_closing {
                result.push('\t');
                need_cell_space = false;
            }
        } else if skip_stack.is_empty() {
            raw_text.push(ch);
        }
    }

    if skip_stack.is_empty() {
        flush_raw(&mut raw_text, &mut result, &mut need_cell_space);
    }

    result
        .lines()
        .map(|l| l.trim_end())
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

mod html_escape {
    pub fn encode_text(input: &str) -> String {
        input
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    }
}
