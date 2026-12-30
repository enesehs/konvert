use super::*;
use std::path::Path;

#[test]
fn test_extract_text_from_xml() {
    let xml = "<w:p><w:pPr><w:pStyle w:val=\"Normal\"/></w:pPr><w:r><w:t>Hello</w:t></w:r><w:r><w:t> World</w:t></w:r></w:p><w:p><w:r><w:t>Second &amp; Line</w:t></w:r></w:p>";
    let text = extract_text_from_xml(xml);
    assert_eq!(text, "Hello World\n\nSecond & Line");
}

#[test]
fn test_extract_text_not_breaking_on_subtags() {
    let xml = "<w:p><w:r><w:t>Text with </w:t></w:r><w:pPr><w:pBdr/></w:pPr><w:r><w:t>continuation</w:t></w:r></w:p>";
    let text = extract_text_from_xml(xml);
    assert_eq!(text, "Text with continuation");
}

#[test]
fn test_unescape_xml_ampersand_edge_cases() {
    let raw = "a=1&b=2&amp;c=3&#x20;&#X41;";
    let unescaped = unescape_xml(raw);
    assert_eq!(unescaped, "a=1&b=2&c=3 A");
}

#[test]
fn test_extract_text_cdata() {
    let xml = "<content><![CDATA[Mahkeme & Karari]]></content>";
    let text = extract_text_from_xml(xml);
    assert_eq!(text, "Mahkeme & Karari");
}

#[test]
fn test_extract_text_table() {
    let xml = "<w:tbl>\
<w:tr>\
<w:tc><w:p><w:r><w:t>Header A</w:t></w:r></w:p></w:tc>\
<w:tc><w:p><w:r><w:t>Header B</w:t></w:r></w:p></w:tc>\
</w:tr>\
<w:tr>\
<w:tc><w:p><w:r><w:t>Data 1</w:t></w:r></w:p></w:tc>\
<w:tc><w:p><w:r><w:t>Data 2</w:t></w:r></w:p></w:tc>\
</w:tr>\
</w:tbl>";
    let text = extract_text_from_xml(xml);
    assert_eq!(text, "Header A\tHeader B\n\nData 1\tData 2");
}

#[test]
fn test_extract_text_skips_deleted_instr_properties_and_handles_cells() {
    let xml = "<w:document><w:body>\
<!-- ignored comment -->\
<w:p><w:pPr/><w:del><w:r><w:delText>Deleted</w:delText></w:r></w:del>\
<w:r><w:rPr><w:b/></w:rPr><w:instrText>HYPERLINK</w:instrText><w:t>Keep</w:t></w:r></w:p>\
<style>.a{color:red}</style><script>bad()</script>\
<w:tbl><w:tr>\
<w:tc><w:p><w:r><w:t>Line 1</w:t></w:r></w:p><w:p><w:r><w:t>Line 2</w:t></w:r></w:p></w:tc>\
<w:tc><w:p><w:r><w:t>Col 2</w:t></w:r></w:p></w:tc>\
</w:tr></w:tbl>\
<content><![CDATA[Literal &amp; CDATA]]></content>\
</w:body></w:document>";
    let text = extract_text_from_xml(xml);
    assert_eq!(text, "Keep\n\nLine 1 Line 2\tCol 2\n\nLiteral &amp; CDATA");
}

#[test]
fn test_read_limited_xml_exceeding_guard() {
    let data = "x".repeat(200);
    let reader = data.as_bytes();
    let res = read_limited_xml(reader, 100, Path::new("test.xml"));
    assert!(res.is_err());
    let err_str = res.unwrap_err().to_string();
    assert!(
        err_str.contains(crate::i18n::t("err_doc_size_limit"))
            || err_str.contains("security limit")
            || err_str.contains("limit")
    );
}

#[test]
fn test_compress_pdf_to_size_size_guards() {
    let temp_dir = std::env::temp_dir().join(format!(
        "konvert_pdf_size_test_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let test_file = temp_dir.join("small.pdf");
    std::fs::write(&test_file, b"fake pdf bytes").unwrap();

    // 8MB target size, file too small -> should return an error
    let res = compress_pdf_to_size(&test_file, 8 * 1024 * 1024, None);
    assert!(res.is_err());
    let err_msg = res.unwrap_err().to_string();
    assert!(
        err_msg.contains(crate::i18n::t("err_file_already_smaller"))
            || err_msg.contains("already smaller")
    );

    // 0 target size -> should return an error
    assert!(compress_pdf_to_size(&test_file, 0, None).is_err());

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_build_ghostscript_pdf_command_uses_safer_and_f_guard() {
    let cmd = build_ghostscript_pdf_command(
        Path::new("-evil.pdf"),
        Path::new("/tmp/safe.pdf"),
        "-dPDFSETTINGS=/ebook",
        None,
    );
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(args.contains(&"-dSAFER".to_string()));
    assert!(args.windows(2).any(|w| w == ["-f", "./-evil.pdf"]));
}

#[test]
fn test_docx_cumulative_budget_enforced_across_parts() {
    use std::io::Write;
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zw = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("word/header1.xml", opts).unwrap();
        zw.write_all(b"<w:t>Header content padding data here</w:t>")
            .unwrap();
        zw.start_file("word/document.xml", opts).unwrap();
        zw.write_all(b"<w:t>Main body content exceeding cumulative budget</w:t>")
            .unwrap();
        zw.finish().unwrap();
    }
    cursor.set_position(0);
    let mut archive = zip::ZipArchive::new(cursor).unwrap();
    let res = extract_docx_text_with_budget(&mut archive, Path::new("bomb.docx"), 70);
    assert!(res.is_err());
}

#[test]
fn test_xml_parser_malformed_and_edge_inputs_never_panic() {
    let cases = [
        "",
        "<<<>>>",
        "<w:t>unclosed",
        "<![CDATA[unterminated cdata",
        "<w:t>&; &amp &unknown; &#; &#x; &#xZZZZ; &#999999999999999; &#x110000;</w:t>",
        "<style>unclosed style",
        "<script>unclosed script",
        "<w:delInstrText>unclosed instr",
    ];
    for xml in cases {
        let _ = extract_text_from_xml(xml);
    }
    // Deeply nested tags must not stack overflow (iterative parser).
    let deep = format!("{}ok{}", "<p>".repeat(2000), "</p>".repeat(2000));
    assert_eq!(extract_text_from_xml(&deep).trim(), "ok");
}

#[test]
fn test_corrupt_docx_and_udf_archives_return_error() {
    let dir = std::env::temp_dir().join(format!(
        "konvert_doc_corrupt_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let bad_docx = dir.join("corrupt.docx");
    let bad_udf = dir.join("corrupt.udf");
    std::fs::write(&bad_docx, b"not a zip archive at all").unwrap();
    std::fs::write(&bad_udf, b"PK\x03\x04truncated").unwrap();

    assert!(convert_docx(&bad_docx, "txt", Some(&dir)).is_err());
    assert!(convert_udf(&bad_udf, "txt", Some(&dir)).is_err());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_validate_pdf_page_spec_security_and_syntax() {
    assert_eq!(validate_pdf_page_spec("1").unwrap(), "1");
    assert_eq!(validate_pdf_page_spec(" 1-3,5,r1 ").unwrap(), "1-3,5,r1");
    assert_eq!(validate_pdf_page_spec("2-z").unwrap(), "2-z");
    assert_eq!(validate_pdf_page_spec("r3-r1").unwrap(), "r3-r1");

    for bad in [
        "", "   ", "-e", "1,-2", "0", "1;ls", "1..3", "1--2", "rz", "1z", "1,",
    ] {
        assert!(
            validate_pdf_page_spec(bad).is_err(),
            "spec '{}' must be rejected",
            bad
        );
    }
}

#[test]
fn test_subtitle_srt_vtt_txt_conversions() {
    let dir = std::env::temp_dir().join(format!(
        "konvert_sub_test_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();

    let srt = dir.join("sample.srt");
    std::fs::write(
&srt,
"\u{FEFF}1\r\n00:00:01,000 --> 00:00:03,500\r\n<i>Hello</i> world\r\n\r\n2\r\n00:00:04,000 --> 00:00:05,250\r\n{\\an8}Second line\r\n",
)
.unwrap();

    let vtt = convert_subtitle(&srt, "vtt", Some(&dir)).unwrap();
    let vtt_body = std::fs::read_to_string(&vtt).unwrap();
    assert!(vtt_body.starts_with("WEBVTT\n\n"));
    assert!(vtt_body.contains("00:00:01.000 --> 00:00:03.500"));
    assert!(vtt_body.contains("00:00:04.000 --> 00:00:05.250"));

    let txt = convert_subtitle(&srt, "txt", Some(&dir)).unwrap();
    let txt_body = std::fs::read_to_string(&txt).unwrap();
    assert_eq!(txt_body, "Hello world\n\nSecond line\n");

    // VTT with NOTE block + short MM:SS.mmm timestamp -> SRT
    let vtt_in = dir.join("short.vtt");
    std::fs::write(
        &vtt_in,
        "WEBVTT\n\nNOTE ignore this comment\n\n01:02.345 --> 01:05.678 align:start\nShort cue\n",
    )
    .unwrap();
    let srt_out = convert_subtitle(&vtt_in, "srt", Some(&dir)).unwrap();
    let srt_body = std::fs::read_to_string(&srt_out).unwrap();
    assert!(srt_body.contains("1\n00:01:02,345 --> 00:01:05,678\nShort cue"));

    let _ = std::fs::remove_dir_all(&dir);
}

fn write_minimal_two_page_pdf(path: &Path) {
    // Valid minimal 2-page PDF constructed in pure Rust
    let objects = [
        "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n",
        "2 0 obj\n<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>\nendobj\n",
        "3 0 obj\n<< /Type /Page /Parent 2 0 R /Resources << >> /MediaBox [0 0 200 200] >>\nendobj\n",
        "4 0 obj\n<< /Type /Page /Parent 2 0 R /Resources << >> /MediaBox [0 0 300 300] >>\nendobj\n",
    ];
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for obj in &objects {
        offsets.push(pdf.len());
        pdf.push_str(obj);
    }
    let xref_offset = pdf.len();
    pdf.push_str(&format!(
        "xref\n0 {}\n0000000000 65535 f \n",
        objects.len() + 1
    ));
    for off in offsets {
        pdf.push_str(&format!("{:010} 00000 n \n", off));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        objects.len() + 1,
        xref_offset
    ));
    std::fs::write(path, pdf).unwrap();
}

#[test]
fn test_pdf_split_reorder_and_compress_skip_if_larger_e2e() {
    if !crate::deps::command_exists("qpdf") && !crate::deps::command_exists("gs") {
        return;
    }
    let dir = std::env::temp_dir().join(format!(
        "konvert_pdf_ops_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let src_pdf = dir.join("two_pages.pdf");
    write_minimal_two_page_pdf(&src_pdf);

    let split_dir = split_pdf_pages(&src_pdf, Some(&dir)).unwrap();
    assert!(split_dir.is_dir());
    let page_count = std::fs::read_dir(&split_dir)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("pdf"))
        .count();
    assert_eq!(page_count, 2);

    if crate::deps::command_exists("qpdf") {
        let reordered = reorder_pdf_pages(&src_pdf, "2,1", Some(&dir)).unwrap();
        assert_eq!(
            reordered.file_name().and_then(|n| n.to_str()),
            Some("two_pages_reordered.pdf")
        );
        assert!(reordered.exists() && std::fs::metadata(&reordered).unwrap().len() > 0);
    }

    if crate::deps::command_exists("gs") {
        // Minimal PDF (~360 bytes) grows when re-distilled by gs -> skip_if_larger must NOT create compressed file
        let compressed_out = dir.join("two_pages_compressed.pdf");
        let res = compress_pdf_with_options(&src_pdf, Some(&dir), true);
        assert!(res.is_err());
        assert!(
            res.unwrap_err()
                .downcast_ref::<LargerThanInputError>()
                .is_some()
        );
        assert!(
            !compressed_out.exists(),
            "must drop pending instead of copying original"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_soffice_file_uri_rfc3986_encoding_and_argv() {
    let profile = Path::new("/tmp/my profile/50% #1?test/çğı");
    let cmd = build_soffice_pdf_command(Path::new("-evil.docx"), profile, Path::new("-out_dir"));
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        args[0],
        "-env:UserInstallation=file:///tmp/my%20profile/50%25%20%231%3Ftest/%C3%A7%C4%9F%C4%B1"
    );
    assert_eq!(args[1], "--headless");
    assert_eq!(args[2], "--convert-to");
    assert_eq!(args[3], "pdf");
    assert_eq!(args[4], "--outdir");
    assert_eq!(args[5], "./-out_dir");
    assert_eq!(args[6], "./-evil.docx");

    #[cfg(unix)]
    {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let raw_profile = OsStr::from_bytes(b"/tmp/bad\xff\xfe dir/50%#?/prof");
        let uri = encode_file_uri(Path::new(raw_profile));
        assert_eq!(uri, "file:///tmp/bad%FF%FE%20dir/50%25%23%3F/prof");
    }
}

#[test]
fn test_pdftoppm_command_sanitizes_input_path() {
    let cmd = build_pdftoppm_command(
        Path::new("-evil.pdf"),
        Path::new("/tmp/stage/page"),
        "png",
        150,
        5,
    );
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(
        args.windows(2)
            .any(|w| w == ["./-evil.pdf", "/tmp/stage/page"])
    );
}

#[test]
fn test_compress_pdf_with_options_second_pass_cancel_and_failure_never_commit() {
    let dir = std::env::temp_dir().join(format!(
        "konvert_pdf_2nd_pass_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let src_pdf = dir.join("doc.pdf");
    std::fs::write(&src_pdf, vec![b'A'; 500]).unwrap();
    let expected_out = dir.join("doc_compressed.pdf");

    // Case 1: 1st pass grows (>= orig_bytes), 2nd pass is cancelled -> must return JobCancelledError & leave no output
    let res_cancel = compress_pdf_with_runner(
        &src_pdf,
        Some(&dir),
        false,
        crate::converter::OutputPolicy::default(),
        |_, out, setting| {
            if setting.contains("/ebook") {
                std::fs::write(out, vec![b'B'; 700])?;
                Ok(())
            } else {
                // Simulate gs truncating/writing partial bytes before SIGTERM cancellation
                std::fs::write(out, b"")?;
                Err(crate::process::cancelled_error())
            }
        },
    );
    assert!(res_cancel.is_err());
    assert!(crate::process::is_cancelled_error(&res_cancel.unwrap_err()));
    assert!(
        !expected_out.exists(),
        "cancelled 2nd pass must never commit output"
    );

    // Case 2: 1st pass grows, 2nd pass fails with error -> must return Err & never commit 0-byte/partial output
    let res_fail = compress_pdf_with_runner(
        &src_pdf,
        Some(&dir),
        false,
        crate::converter::OutputPolicy::default(),
        |_, out, setting| {
            if setting.contains("/ebook") {
                std::fs::write(out, vec![b'B'; 700])?;
                Ok(())
            } else {
                std::fs::write(out, b"partial")?;
                anyhow::bail!("gs failed");
            }
        },
    );
    assert!(res_fail.is_err());
    assert!(
        !expected_out.exists(),
        "failed 2nd pass must never commit partial output"
    );

    // Case 3: 1st pass grows, 2nd pass exits Ok but produces 0 bytes -> must return Err & never commit
    let res_zero = compress_pdf_with_runner(
        &src_pdf,
        Some(&dir),
        false,
        crate::converter::OutputPolicy::default(),
        |_, out, setting| {
            if setting.contains("/ebook") {
                std::fs::write(out, vec![b'B'; 700])?;
                Ok(())
            } else {
                std::fs::write(out, b"")?;
                Ok(())
            }
        },
    );
    assert!(res_zero.is_err());
    assert!(!expected_out.exists(), "0-byte 2nd pass must never commit");

    // Case 4: 1st pass grows, 2nd pass succeeds with smaller valid PDF -> commits 2nd pass output
    let res_ok = compress_pdf_with_runner(
        &src_pdf,
        Some(&dir),
        false,
        crate::converter::OutputPolicy::default(),
        |_, out, setting| {
            if setting.contains("/ebook") {
                std::fs::write(out, vec![b'B'; 700])?;
            } else {
                std::fs::write(out, vec![b'C'; 250])?;
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(std::fs::read(&res_ok).unwrap(), vec![b'C'; 250]);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_compress_pdf_to_size_ignores_zero_byte_output_and_propagates_cancel() {
    let dir = std::env::temp_dir().join(format!(
        "konvert_pdf_zero_guard_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let src_pdf = dir.join("big.pdf");
    std::fs::write(&src_pdf, vec![b'X'; 2000]).unwrap();
    let expected_out = dir.join("big_compressed.pdf");

    let res_zero = compress_pdf_to_size_with_runner(
        &src_pdf,
        1000,
        Some(&dir),
        crate::converter::OutputPolicy::default(),
        |_, out, _, _| {
            std::fs::write(out, b"")?;
            Ok(())
        },
    );
    assert!(res_zero.is_err());
    assert!(
        !expected_out.exists(),
        "0-byte output must never be committed"
    );

    let res_cancel = compress_pdf_to_size_with_runner(
        &src_pdf,
        1000,
        Some(&dir),
        crate::converter::OutputPolicy::default(),
        |_, _, _, _| Err(crate::process::cancelled_error()),
    );
    assert!(crate::process::is_cancelled_error(&res_cancel.unwrap_err()));
    assert!(!expected_out.exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_read_limited_xml_multibyte_utf8_at_boundary_returns_size_limit_error() {
    // 99 ASCII bytes + 3-byte '€' (total 102 bytes) with max_bytes = 100:
    // take(101) slices right through '€'; must still report size-limit error, not UTF-8 error.
    let mut data = "a".repeat(99);
    data.push('€');
    let res = read_limited_xml(data.as_bytes(), 100, Path::new("utf8_limit.xml"));
    assert!(res.is_err());
    let err_str = res.unwrap_err().to_string();
    assert!(
        err_str.contains(crate::i18n::t("err_doc_size_limit"))
            || err_str.contains("security limit")
            || err_str.contains("limit"),
        "unexpected error instead of size-limit error: {}",
        err_str
    );
}

#[test]
fn test_docx_delinstrtext_endnotes_header_only_and_empty_zip() {
    use std::io::Write;
    let dir = std::env::temp_dir().join(format!(
        "konvert_docx_parts_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();

    // 1. w:delInstrText skipped in XML extractor
    let xml =
        "<w:p><w:r><w:delInstrText>SKIP_FIELD</w:delInstrText><w:t>KeepText</w:t></w:r></w:p>";
    assert_eq!(extract_text_from_xml(xml), "KeepText");

    // 2. Header-only DOCX (empty body) + endnotes.xml
    let header_docx = dir.join("header_endnote.docx");
    {
        let f = std::fs::File::create(&header_docx).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("word/header1.xml", opts).unwrap();
        zw.write_all(b"<w:p><w:r><w:t>Header Only Title</w:t></w:r></w:p>")
            .unwrap();
        zw.start_file("word/document.xml", opts).unwrap();
        zw.write_all(b"<w:document><w:body><w:p/></w:body></w:document>")
            .unwrap();
        zw.start_file("word/endnotes.xml", opts).unwrap();
        zw.write_all(b"<w:endnotes><w:endnote><w:p><w:r><w:t>Endnote One</w:t></w:r></w:p></w:endnote></w:endnotes>")
.unwrap();
        zw.finish().unwrap();
    }
    let out_txt = convert_docx(&header_docx, "txt", Some(&dir)).unwrap();
    let body = std::fs::read_to_string(&out_txt).unwrap();
    assert!(body.contains("Header Only Title"));
    assert!(body.contains("Endnote One"));

    // 3. Footer-only DOCX without word/document.xml
    let footer_docx = dir.join("footer_only.docx");
    {
        let f = std::fs::File::create(&footer_docx).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("word/footer1.xml", opts).unwrap();
        zw.write_all(b"<w:p><w:r><w:t>Footer Only Line</w:t></w:r></w:p>")
            .unwrap();
        zw.finish().unwrap();
    }
    let out_footer = convert_docx(&footer_docx, "txt", Some(&dir)).unwrap();
    assert!(
        std::fs::read_to_string(&out_footer)
            .unwrap()
            .contains("Footer Only Line")
    );

    // 4. Empty ZIP (PK\x05\x06 End of Central Directory) rejected for both DOCX and UDF
    let empty_zip_bytes =
        b"PK\x05\x06\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00";
    let empty_docx = dir.join("empty.docx");
    let empty_udf = dir.join("empty.udf");
    std::fs::write(&empty_docx, empty_zip_bytes).unwrap();
    std::fs::write(&empty_udf, empty_zip_bytes).unwrap();
    assert!(convert_docx(&empty_docx, "txt", Some(&dir)).is_err());
    assert!(convert_udf(&empty_udf, "txt", Some(&dir)).is_err());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_subtitle_parser_edge_cases() {
    let dir = std::env::temp_dir().join(format!(
        "konvert_sub_edge_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();

    // Whitespace-only separator ("   "), NOTE_1 cue ID, 1-digit hour, 1-2 digit ms,
    // unclosed '<' / '{' ("x < 5", "<3", "{unclosed")
    let vtt_in = dir.join("edge.vtt");
    std::fs::write(
&vtt_in,
"WEBVTT\n\nNOTE skip this comment\n   \nNOTE_1\n1:02:03.5 --> 1:02:05.25\nx < 5 and <3\n\t \n2\n00:00:06,5 --> 00:00:08,75\n<i>I <3</i> {unclosed\n",
)
.unwrap();

    let txt_out = convert_subtitle(&vtt_in, "txt", Some(&dir)).unwrap();
    let txt_body = std::fs::read_to_string(&txt_out).unwrap();
    assert_eq!(txt_body, "x < 5 and <3\n\nI <3 {unclosed\n");

    let vtt_out = convert_subtitle(&vtt_in, "vtt", Some(&dir)).unwrap();
    let vtt_body = std::fs::read_to_string(&vtt_out).unwrap();
    assert!(!vtt_body.contains("skip this comment"));
    assert!(vtt_body.contains("01:02:03.500 --> 01:02:05.250"));
    assert!(vtt_body.contains("00:00:06.500 --> 00:00:08.750"));

    assert_eq!(strip_subtitle_markup("x < 5"), "x < 5");
    assert_eq!(strip_subtitle_markup("<3"), "<3");
    assert_eq!(strip_subtitle_markup("<i>I <3 you</i>"), "I <3 you");
    assert_eq!(strip_subtitle_markup("hello {world"), "hello {world");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_subtitle_issue11_literal_braces_preserved() {
    let dir = std::env::temp_dir().join(format!(
        "konvert_sub_issue11_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();

    // Direct strip_subtitle_markup edge-case matrix
    assert_eq!(
        strip_subtitle_markup("Use {value} here."),
        "Use {value} here."
    );
    assert_eq!(
        strip_subtitle_markup("{\\an8}<i>Second line</i>"),
        "Second line"
    );
    assert_eq!(strip_subtitle_markup("{\\pos(10,20)}{value}"), "{value}");
    assert_eq!(strip_subtitle_markup("{\\b1\\i1}bold{\\r}"), "bold");
    assert_eq!(strip_subtitle_markup("{}"), "{}");
    assert_eq!(strip_subtitle_markup("{\\}"), "{\\}");
    assert_eq!(strip_subtitle_markup("{i}"), "{i}");
    assert_eq!(strip_subtitle_markup("{foo\\bar}"), "{foo\\bar}");
    assert_eq!(strip_subtitle_markup("unclosed {\\"), "unclosed {\\");
    assert_eq!(strip_subtitle_markup("{outer {inner}}"), "{outer {inner}}");
    assert_eq!(
        strip_subtitle_markup("{outer {\\an8}inner}"),
        "{outer inner}"
    );
    assert_eq!(
        strip_subtitle_markup("<c.yellow>Use {value}</c>"),
        "Use {value}"
    );
    assert_eq!(strip_subtitle_markup("{a} {\\an8} {b}"), "{a}  {b}");

    let srt_in = dir.join("issue11.srt");
    std::fs::write(
        &srt_in,
        "1\n00:00:01,000 --> 00:00:02,000\nUse {value} here.\n\n2\n00:00:03,000 --> 00:00:04,000\n{\\an8}<i>Second line</i>\n",
    )
    .unwrap();
    let srt_txt = convert_subtitle(&srt_in, "txt", Some(&dir)).unwrap();
    assert_eq!(
        std::fs::read_to_string(&srt_txt).unwrap(),
        "Use {value} here.\n\nSecond line\n"
    );

    let vtt_in = dir.join("issue11.vtt");
    std::fs::write(
        &vtt_in,
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nUse {value} here.\n\n00:00:03.000 --> 00:00:04.000\n{\\an8}<i>Second line</i>\n\n00:00:05.000 --> 00:00:06.000\n<c.cyan>{foo\\bar}</c> and {i}\n",
    )
    .unwrap();
    let vtt_txt = convert_subtitle(&vtt_in, "txt", Some(&dir)).unwrap();
    assert_eq!(
        std::fs::read_to_string(&vtt_txt).unwrap(),
        "Use {value} here.\n\nSecond line\n\n{foo\\bar} and {i}\n"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_pdf_split_and_images_percent_dir_and_atomic_backup_swap() {
    let dir = std::env::temp_dir().join(format!(
        "konvert_pct_dir_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    let pct_dir = dir.join("50% off");
    std::fs::create_dir_all(&pct_dir).unwrap();
    let src_pdf = pct_dir.join("two_pages.pdf");
    write_minimal_two_page_pdf(&src_pdf);

    if crate::deps::command_exists("pdfseparate") {
        let split_dir = split_pdf_pages_with_tools(
            &src_pdf,
            Some(&pct_dir),
            false,
            true,
            false,
            crate::converter::OutputPolicy::default(),
        )
        .unwrap();
        assert!(split_dir.starts_with(&pct_dir));
        let count = std::fs::read_dir(&split_dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("pdf"))
            .count();
        assert_eq!(count, 2);
    }

    if crate::deps::command_exists("gs") {
        let bak_src_pdf = pct_dir.join("backup_pages.pdf");
        write_minimal_two_page_pdf(&bak_src_pdf);
        let policy = crate::converter::OutputPolicy {
            force: true,
            backup: true,
            naming: crate::converter::NamingMode::Replace,
        };
        // Sentinel inside existing pages dir to verify --backup preserves it
        let existing_pages = pct_dir.join("backup_pages_pages");
        std::fs::create_dir_all(&existing_pages).unwrap();
        std::fs::write(existing_pages.join("old_marker.txt"), b"old").unwrap();

        let split_dir =
            split_pdf_pages_with_tools(&bak_src_pdf, Some(&pct_dir), false, false, true, policy)
                .unwrap();
        assert_eq!(split_dir, existing_pages);
        let backup_dir = pct_dir.join("backup_pages_pages.bak");
        assert!(
            backup_dir.join("old_marker.txt").exists(),
            "existing pages dir must be backed up when --backup is enabled"
        );
    }

    if crate::deps::command_exists("pdftoppm") {
        let img_dir = convert_pdf_to_images(&src_pdf, "png", 72, 2, Some(&pct_dir)).unwrap();
        assert!(img_dir.is_dir());
        assert!(dir_has_files(&img_dir));
    }

    // Verify failed atomic swap preserves existing target directory untouched
    let target = dir.join("preserve_target");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("keep.txt"), b"important").unwrap();
    let missing_stage = dir.join("nonexistent_stage");
    std::fs::create_dir_all(&missing_stage).unwrap();
    let guard = TempDirGuard::new(missing_stage.clone());
    std::fs::remove_dir_all(&missing_stage).unwrap();
    let swap_res = commit_staged_dir(
        &missing_stage,
        guard,
        &target,
        crate::converter::OutputPolicy::default(),
    );
    assert!(swap_res.is_err());
    assert_eq!(
        std::fs::read(target.join("keep.txt")).unwrap(),
        b"important"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_reorder_pdf_pages_gs_fallback_propagates_cancellation() {
    let dir = std::env::temp_dir().join(format!(
        "konvert_reorder_cancel_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let src_pdf = dir.join("two_pages.pdf");
    write_minimal_two_page_pdf(&src_pdf);

    let res = reorder_pdf_pages_with_runner(
        &src_pdf,
        "1-2",
        Some(&dir),
        false,
        true,
        crate::converter::OutputPolicy::default(),
        |_| Err(crate::process::cancelled_error()),
    );
    assert!(res.is_err());
    assert!(
        crate::process::is_cancelled_error(&res.unwrap_err()),
        "gs fallback must propagate JobCancelledError instead of swallowing it"
    );
    assert!(!dir.join("two_pages_reordered.pdf").exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_soffice_mutex_recovers_from_poison() {
    let handle = std::thread::spawn(|| {
        let _guard = super::acquire_soffice_lock();
        panic!("simulated panic while holding SOFFICE_MUTEX");
    });
    assert!(handle.join().is_err());

    let recovered = super::acquire_soffice_lock();
    drop(recovered);
    super::reset_soffice_lock_poison();
}
