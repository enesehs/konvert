use super::*;
use crate::converter::ConvertOptions;
use std::path::Path;

#[test]
fn test_format_action_headline_variants() {
    let comp = format_action_headline("compress", "Compress");
    assert!(!comp.is_empty());

    let strip = format_action_headline("strip-metadata", "Strip Metadata");
    assert!(!strip.is_empty());
    assert_ne!(strip, comp);

    let webm = format_action_headline("webm", "WEBM");
    assert!(webm.ends_with(": WEBM"));

    let resize = format_action_headline("resize_1080p", "Resize (1080p)");
    assert!(resize.ends_with(": 1080p"));

    assert_eq!(
        format_action_headline("web_opt", "Web Optimize"),
        format_action_headline("web-opt", "Web Optimize")
    );
    assert_eq!(
        format_action_headline("strip_metadata", "Strip Metadata"),
        strip
    );
    assert_eq!(
        format_action_headline("split_pdf", "Split PDF"),
        "Splitting PDF"
    );
    assert_eq!(
        format_action_headline("split-pdf", "Split PDF"),
        "Splitting PDF"
    );
    assert_eq!(
        format_action_headline("rotate_90", "Rotate 90°"),
        "Rotating: Rotate 90°"
    );
    assert_eq!(
        format_action_headline("flip_h", "Flip (h)"),
        "Flipping: Flip (h)"
    );
    assert_eq!(
        format_action_headline("decode_qr", "Decode QR"),
        "Decoding QR Code"
    );
    assert_eq!(
        format_action_headline("decode-qr", "Decode QR"),
        "Decoding QR Code"
    );
    assert_eq!(
        format_action_headline("normalize_audio", "Normalize Audio"),
        "Normalizing Audio"
    );
    assert_eq!(
        format_action_headline("remove_audio", "Mute Video"),
        "Removing Audio"
    );
}

#[test]
fn test_run_merge_pdf_empty_dry_run_no_panic() {
    let notifier = Notifier::new(false);
    run_merge_pdf(
        &[],
        None,
        true,
        converter::OutputPolicy::default(),
        &notifier,
    )
    .unwrap();
}

#[test]
fn test_compute_converted_orig_bytes_excludes_failed_and_cancelled() {
    let mut sizes = std::collections::HashMap::new();
    let ok_file = PathBuf::from("ok.png");
    let fail_file = PathBuf::from("fail.mp4");
    let cancel_file = PathBuf::from("cancel.mp4");
    sizes.insert(ok_file.clone(), 1200);
    sizes.insert(fail_file, 100_000_000);
    sizes.insert(cancel_file, 50_000_000);

    let converted_orig = compute_converted_orig_bytes(&[ok_file], &sizes);
    assert_eq!(converted_orig, 1200);
}

#[test]
fn test_batch_notification_message_reports_skip_larger() {
    let skipped = vec![(
        PathBuf::from("/tmp/tiny.jpg"),
        converter::SkipReason::LargerThanInput {
            orig_bytes: 500,
            out_bytes: 900,
        },
    )];
    let (title_all, body_all) = build_batch_notification_message(0, &skipped, 0, "0 B -> 0 B");
    assert_eq!(title_all, "Skipped (Larger Output)");
    assert!(body_all.contains("tiny.jpg"));

    let (_title_mixed, body_mixed) =
        build_batch_notification_message(2, &skipped, 0, "1.0 KB -> 500 B (-50%)");
    assert!(body_mixed.contains("output would be larger"));
}

#[test]
fn test_mixed_targets_resolution_and_ignore_unsupported() {
    let mixed = MixedTargets {
        image: Some("webp".to_string()),
        video: Some("3gp".to_string()),
        audio: Some("mp3".to_string()),
        doc: Some("txt".to_string()),
        subtitle: Some("vtt".to_string()),
        ignore_unsupported: true,
    };
    assert_eq!(
        mixed.resolve_target_for_file(Path::new("a.PNG")).as_deref(),
        Some("webp")
    );
    assert_eq!(
        mixed.resolve_target_for_file(Path::new("b.3g2")).as_deref(),
        Some("3gp")
    );
    assert_eq!(
        mixed.resolve_target_for_file(Path::new("c.wav")).as_deref(),
        Some("mp3")
    );
    assert_eq!(
        mixed
            .resolve_target_for_file(Path::new("d.docx"))
            .as_deref(),
        Some("txt")
    );
    assert_eq!(
        mixed.resolve_target_for_file(Path::new("e.srt")).as_deref(),
        Some("vtt")
    );
    assert_eq!(mixed.resolve_target_for_file(Path::new("f.bin")), None);

    let dir = std::env::temp_dir().join(format!(
        "konvert_mixed_e2e_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let srt = dir.join("sub.srt");
    let unknown = dir.join("unknown.xyz");
    std::fs::write(&srt, "1\n00:00:00,000 --> 00:00:01,000\nHi\n").unwrap();
    std::fs::write(&unknown, b"unknown").unwrap();

    let opts = ConvertOptions {
        target: "mixed".to_string(),
        quality: None,
        image_lossless: false,
        video_lossless: false,
        jobs: 1,
        gif_duration: 15.0,
        gif_fps: 15,
        max_pages: 200,
        crf: None,
        preset: None,
        bitrate: None,
        dpi: None,
        custom_output_dir: Some(dir.clone()),
        hwaccel: None,
        force: false,
        backup: false,
        naming: converter::NamingMode::Replace,
        delete_original: false,
        skip_same_ext: false,
        skip_if_larger: false,
    };
    let notifier = Notifier::new(false);
    run_mixed_or_filtered_conversion(&[srt, unknown], &opts, &mixed, false, &notifier).unwrap();
    assert!(dir.join("sub.vtt").exists());

    let _ = std::fs::remove_dir_all(&dir);
}
