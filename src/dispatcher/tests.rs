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
    assert_eq!(title_all, crate::i18n::t("notify_skipped_larger"));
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
        discord_target_size: "10MB".to_string(),
        auto_strip_metadata: false,
        larger_convert_policy: "ask".to_string(),
        no_notify: true,
    };
    let notifier = Notifier::new(false);
    run_mixed_or_filtered_conversion(&[srt, unknown], &opts, &mixed, false, &notifier).unwrap();
    assert!(dir.join("sub.vtt").exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_tty_and_gui_larger_prompt_parsers_and_session_persistence() {
    use crate::gui::{GuiLargerAction, parse_larger_output_prompt_json};

    assert_eq!(parse_tty_larger_choice(""), Some(LargerPromptChoice::Keep));
    assert_eq!(parse_tty_larger_choice("k"), Some(LargerPromptChoice::Keep));
    assert_eq!(
        parse_tty_larger_choice("Keep"),
        Some(LargerPromptChoice::Keep)
    );
    assert_eq!(parse_tty_larger_choice("s"), Some(LargerPromptChoice::Skip));
    assert_eq!(
        parse_tty_larger_choice("SKIP"),
        Some(LargerPromptChoice::Skip)
    );
    assert_eq!(
        parse_tty_larger_choice("a"),
        Some(LargerPromptChoice::AlwaysKeep)
    );
    assert_eq!(
        parse_tty_larger_choice("always"),
        Some(LargerPromptChoice::AlwaysKeep)
    );
    assert_eq!(
        parse_tty_larger_choice("n"),
        Some(LargerPromptChoice::NeverKeep)
    );
    assert_eq!(
        parse_tty_larger_choice("never"),
        Some(LargerPromptChoice::NeverKeep)
    );
    assert_eq!(parse_tty_larger_choice("bogus"), None);

    let gui_keep =
        parse_larger_output_prompt_json(r#"{"action":"keep","remember":false}"#).unwrap();
    assert_eq!(gui_keep.action, GuiLargerAction::Keep);
    assert!(!gui_keep.remember);
    let gui_skip = parse_larger_output_prompt_json(r#"{"action":"skip","remember":true}"#).unwrap();
    assert_eq!(gui_skip.action, GuiLargerAction::Skip);
    assert!(gui_skip.remember);
    assert!(parse_larger_output_prompt_json("not-json").is_none());
    assert!(parse_larger_output_prompt_json(r#"{"action":"unknown"}"#).is_none());

    // Test batch resolution + NeverKeep persistence to isolated config.toml
    let dir = std::env::temp_dir().join(format!(
        "konvert_larger_prompt_res_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let cfg_path = dir.join("config.toml");

    let in1 = dir.join("one.png");
    let out1 = dir.join("one.bmp");
    let in2 = dir.join("two.png");
    let out2 = dir.join("two.bmp");
    for (i_p, o_p) in [(&in1, &out1), (&in2, &out2)] {
        std::fs::write(i_p, b"small").unwrap();
        std::fs::write(o_p, b"much-larger-output").unwrap();
    }

    let cands = vec![
        converter::LargerConvertCandidate {
            input_path: in1.clone(),
            output_path: out1.clone(),
            orig_bytes: 5,
            out_bytes: 18,
            is_restorable_in_place: false,
            custom_output_dir: None,
            naming: converter::NamingMode::Replace,
            delete_original: false,
            pre_existing_snapshot: None,
        },
        converter::LargerConvertCandidate {
            input_path: in2.clone(),
            output_path: out2.clone(),
            orig_bytes: 5,
            out_bytes: 18,
            is_restorable_in_place: false,
            custom_output_dir: None,
            naming: converter::NamingMode::Replace,
            delete_original: false,
            pre_existing_snapshot: None,
        },
    ];

    let mut prompt_calls = 0usize;
    let resolved = resolve_larger_candidates_with(
        cands,
        |_| {
            prompt_calls += 1;
            LargerPromptChoice::NeverKeep
        },
        Some(&cfg_path),
    );
    assert_eq!(
        prompt_calls, 1,
        "NeverKeep must apply to rest of batch without re-prompting"
    );
    assert!(resolved.kept.is_empty());
    assert_eq!(resolved.skipped.len(), 2);
    assert!(!out1.exists() && !out2.exists());
    assert!(in1.exists() && in2.exists());

    let persisted = crate::config::Config::load_readonly_from_path(&cfg_path);
    assert_eq!(persisted.general.larger_convert_policy, "skip");

    // AlwaysKeep persists "keep" and keeps remaining candidates
    std::fs::write(&out1, b"much-larger-output").unwrap();
    std::fs::write(&out2, b"much-larger-output").unwrap();
    let cands2 = vec![
        converter::LargerConvertCandidate {
            input_path: in1.clone(),
            output_path: out1.clone(),
            orig_bytes: 5,
            out_bytes: 18,
            is_restorable_in_place: false,
            custom_output_dir: None,
            naming: converter::NamingMode::Replace,
            delete_original: false,
            pre_existing_snapshot: None,
        },
        converter::LargerConvertCandidate {
            input_path: in2.clone(),
            output_path: out2.clone(),
            orig_bytes: 5,
            out_bytes: 18,
            is_restorable_in_place: false,
            custom_output_dir: None,
            naming: converter::NamingMode::Replace,
            delete_original: false,
            pre_existing_snapshot: None,
        },
    ];
    let mut prompt_calls2 = 0usize;
    let resolved2 = resolve_larger_candidates_with(
        cands2,
        |_| {
            prompt_calls2 += 1;
            LargerPromptChoice::AlwaysKeep
        },
        Some(&cfg_path),
    );
    assert_eq!(prompt_calls2, 1);
    assert_eq!(resolved2.kept.len(), 2);
    assert!(out1.exists() && out2.exists());
    let persisted2 = crate::config::Config::load_readonly_from_path(&cfg_path);
    assert_eq!(persisted2.general.larger_convert_policy, "keep");

    let _ = std::fs::remove_dir_all(&dir);
}
