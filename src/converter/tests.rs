use super::*;
use std::path::{Path, PathBuf};
use std::process::Command;

use std::fs;

#[test]
fn test_is_image_ext() {
    assert!(is_image_ext("png"));
    assert!(is_image_ext("PNG"));
    assert!(is_image_ext("jpg"));
    assert!(is_image_ext("JPG"));
    assert!(is_image_ext("webp"));
    assert!(is_image_ext("avif"));
    assert!(is_image_ext("jxl"));
    assert!(is_image_ext("heic"));
    assert!(is_image_ext("heif"));
    assert!(is_image_ext("bmp"));
    assert!(is_image_ext("ico"));
    assert!(is_image_ext("svg"));
    assert!(is_image_ext("gif"));
    assert!(is_image_ext("GIF"));
    assert!(!is_image_ext("mp4"));
    assert!(!is_image_ext("pdf"));
}

#[test]
fn test_is_video_ext() {
    assert!(is_video_ext("mp4"));
    assert!(is_video_ext("MP4"));
    assert!(is_video_ext("mkv"));
    assert!(is_video_ext("webm"));
    assert!(is_video_ext("ts"));
    assert!(!is_video_ext("png"));
    assert!(!is_video_ext("mp3"));
}

#[test]
fn test_is_audio_ext() {
    assert!(is_audio_ext("mp3"));
    assert!(is_audio_ext("MP3"));
    assert!(is_audio_ext("flac"));
    assert!(is_audio_ext("wav"));
    assert!(!is_audio_ext("mp4"));
    assert!(!is_audio_ext("png"));
}

#[test]
fn test_get_output_dir_empty_parent() {
    let path = Path::new("test.docx");
    let dir = get_output_dir(path, None);
    assert_eq!(dir, PathBuf::from("."));
    assert!(!dir.as_os_str().is_empty());
}

#[test]
fn test_determine_suffixed_output_path() {
    let path = Path::new("my_photo.jpg");
    let out = determine_suffixed_output_path(path, "clean", "jpg", None);
    assert_eq!(out, PathBuf::from("./my_photo_clean.jpg"));

    let already_clean = Path::new("my_photo_clean.jpg");
    let out2 = determine_suffixed_output_path(already_clean, "clean", "jpg", None);
    assert_eq!(out2, PathBuf::from("./my_photo_clean_new.jpg"));
}

#[test]
fn test_sanitize_cli_path() {
    let normal = Path::new("file.jpg");
    assert_eq!(sanitize_cli_path(normal), PathBuf::from("./file.jpg"));

    let dash = Path::new("-dash_file.mp4");
    assert_eq!(sanitize_cli_path(dash), PathBuf::from("./-dash_file.mp4"));

    let colon = Path::new("12:30.mp4");
    assert_eq!(sanitize_cli_path(colon), PathBuf::from("./12:30.mp4"));

    let protocol = Path::new("ephemeral:x");
    assert_eq!(sanitize_cli_path(protocol), PathBuf::from("./ephemeral:x"));

    let at_list = Path::new("@list.txt");
    assert_eq!(sanitize_cli_path(at_list), PathBuf::from("./@list.txt"));

    let abs = Path::new("/tmp/video.mp4");
    assert_eq!(sanitize_cli_path(abs), PathBuf::from("/tmp/video.mp4"));

    let stdin_dash = Path::new("-");
    assert_eq!(sanitize_cli_path(stdin_dash), PathBuf::from("-"));
}

#[test]
fn test_detect_extension_from_bytes() {
    assert_eq!(detect_extension_from_bytes(b"%PDF-1.7\n..."), "pdf");
    assert_eq!(
        detect_extension_from_bytes(b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"),
        "svg"
    );
    assert_eq!(
        detect_extension_from_bytes(b"<?xml version=\"1.0\"?><svg></svg>"),
        "svg"
    );
    assert_eq!(detect_extension_from_bytes(b"ID3\x04\x00\x00..."), "mp3");
    assert_eq!(
        detect_extension_from_bytes(b"RIFF\x24\x00\x00\x00WAVEfmt "),
        "wav"
    );
    assert_eq!(
        detect_extension_from_bytes(b"\x00\x00\x00\x18ftypmp42..."),
        "mp4"
    );
    assert_eq!(detect_extension_from_bytes(b"unknown data stream"), "tmp");
}

#[test]
fn test_target_action_parse() {
    assert_eq!(
        TargetAction::parse("compress").unwrap(),
        TargetAction::Compress
    );
    assert_eq!(
        TargetAction::parse("web_opt").unwrap(),
        TargetAction::WebOpt
    );
    assert_eq!(
        TargetAction::parse("web-opt").unwrap(),
        TargetAction::WebOpt
    );
    assert_eq!(
        TargetAction::parse("discord").unwrap(),
        TargetAction::Discord
    );
    assert_eq!(
        TargetAction::parse("discord_20mb").unwrap(),
        TargetAction::Discord
    );
    assert_eq!(
        TargetAction::parse("discord_8mb").unwrap(),
        TargetAction::Discord
    );
    assert_eq!(
        TargetAction::parse("email_25mb").unwrap(),
        TargetAction::TargetSize(25 * 1024 * 1024)
    );
    assert_eq!(
        TargetAction::parse("50mb").unwrap(),
        TargetAction::TargetSize(50 * 1024 * 1024)
    );
    assert_eq!(
        TargetAction::parse("target_100mb").unwrap(),
        TargetAction::TargetSize(100 * 1024 * 1024)
    );
    assert_eq!(
        TargetAction::parse("strip-metadata").unwrap(),
        TargetAction::StripMetadata
    );
    assert_eq!(
        TargetAction::parse("resize_50%").unwrap(),
        TargetAction::Resize(ResizeSpec::Percent(50))
    );
    assert_eq!(
        TargetAction::parse("resize_30%").unwrap(),
        TargetAction::Resize(ResizeSpec::Percent(30))
    );
    assert_eq!(
        TargetAction::parse("resize_150").unwrap(),
        TargetAction::Resize(ResizeSpec::Percent(150))
    );
    assert!(TargetAction::parse("resize_0").is_err());
    assert!(TargetAction::parse("resize_401").is_err());
    assert_eq!(
        TargetAction::parse("resize_1080p").unwrap(),
        TargetAction::Resize(ResizeSpec::Fit1080p)
    );
    assert!(TargetAction::parse("resize_invalid").is_err());
    assert_eq!(
        TargetAction::parse("webp").unwrap(),
        TargetAction::Convert("webp".to_string())
    );
}

#[test]
fn test_target_size_is_not_substring_matched() {
    // Regression: "18mb" previously matched "8" as a substring and resolved to 8 MB.
    assert_eq!(
        TargetAction::parse("target_18mb").unwrap(),
        TargetAction::TargetSize(18 * 1024 * 1024)
    );
    assert_eq!(
        TargetAction::parse("128mb").unwrap(),
        TargetAction::TargetSize(128 * 1024 * 1024)
    );
    assert_eq!(
        TargetAction::parse("target_8mb").unwrap(),
        TargetAction::TargetSize(8 * 1024 * 1024)
    );
}

#[test]
fn test_ffmpeg_thread_budget() {
    assert_eq!(ffmpeg_threads_for(16, 1), 16);
    assert_eq!(ffmpeg_threads_for(16, 4), 4);
    assert_eq!(ffmpeg_threads_for(4, 8), 1);
    assert_eq!(ffmpeg_threads_for(0, 2), 1);
    assert_eq!(ffmpeg_threads_for(8, 0), 8);
}

#[test]
fn test_parse_size_bytes() {
    assert_eq!(parse_size_bytes("8mb"), Some(8 * 1024 * 1024));
    assert_eq!(parse_size_bytes("18 MB"), Some(18 * 1024 * 1024));
    assert_eq!(parse_size_bytes("1.5gb"), Some(1_610_612_736));
    assert_eq!(parse_size_bytes("800kb"), Some(800 * 1024));
    assert_eq!(parse_size_bytes("500"), Some(500 * 1024 * 1024));
    assert_eq!(parse_size_bytes("1024b"), Some(1024));
    assert_eq!(parse_size_bytes(""), None);
    assert_eq!(parse_size_bytes("0mb"), None);
    assert_eq!(parse_size_bytes("abc"), None);
    assert_eq!(parse_size_bytes("-5mb"), None);
}

#[test]
fn test_next_free_path() {
    use std::collections::HashSet;

    let mut taken: HashSet<PathBuf> = HashSet::new();
    let candidate = Path::new("/tmp/photo.webp");

    assert_eq!(
        next_free_path(candidate, |p| taken.contains(p)).unwrap(),
        candidate
    );
    taken.insert(candidate.to_path_buf());
    assert_eq!(
        next_free_path(candidate, |p| taken.contains(p)).unwrap(),
        PathBuf::from("/tmp/photo_2.webp")
    );
    taken.insert(PathBuf::from("/tmp/photo_2.webp"));
    assert_eq!(
        next_free_path(candidate, |p| taken.contains(p)).unwrap(),
        PathBuf::from("/tmp/photo_3.webp")
    );

    // Extensionless (directory) outputs
    let dir = Path::new("/tmp/photo_frames");
    taken.clear();
    taken.insert(dir.to_path_buf());
    assert_eq!(
        next_free_path(dir, |p| taken.contains(p)).unwrap(),
        PathBuf::from("/tmp/photo_frames_2")
    );
}

fn unique_test_dir(tag: &str) -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "konvert_mod_test_{}_{}_{}",
        tag,
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn test_claim_output_path_avoids_existing_files_unless_forced() {
    let dir = unique_test_dir("overwrite");
    let candidate = dir.join("existing.webp");
    std::fs::write(&candidate, b"old").unwrap();

    {
        let policy = OutputPolicy {
            force: false,
            ..Default::default()
        };
        let claimed = claim_output_path_with_policy(candidate.clone(), policy).unwrap();
        assert_ne!(claimed, candidate, "existing file must not be overwritten");
        assert!(claimed.to_string_lossy().contains("_2"));
    }

    {
        let policy = OutputPolicy {
            force: true,
            ..Default::default()
        };
        let forced = claim_output_path_with_policy(candidate.clone(), policy).unwrap();
        assert_eq!(forced, candidate, "--force should overwrite existing file");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_pending_output_creates_backup_when_enabled() {
    let dir = unique_test_dir("backup");
    let target = dir.join("file.txt");
    std::fs::write(&target, b"original content").unwrap();

    {
        let policy = OutputPolicy {
            backup: true,
            ..Default::default()
        };
        let pending = PendingOutput::new(&target);
        std::fs::write(pending.path(), b"new content").unwrap();
        let committed = pending.commit_with_policy(policy).unwrap();
        assert_eq!(committed, target);
    }

    let backup = dir.join("file.txt.bak");
    assert!(backup.exists(), "backup file must be created");
    assert_eq!(
        std::fs::read_to_string(&backup).unwrap(),
        "original content"
    );
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "new content");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_claim_output_path_is_unique_within_process() {
    let dir = unique_test_dir("claim");
    let base = dir.join("sample.webp");
    let first = claim_output_path(base.clone()).unwrap();
    let second = claim_output_path(base.clone()).unwrap();
    assert_ne!(first, second);
    assert!(second.to_string_lossy().contains("_2"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_batch_empty() {
    let opts = ConvertOptions {
        target: "webp".to_string(),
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
        custom_output_dir: None,
        hwaccel: None,
        force: false,
        backup: false,
        naming: NamingMode::Replace,
        delete_original: false,
        skip_same_ext: false,
        skip_if_larger: false,
        discord_target_size: "10MB".to_string(),
        auto_strip_metadata: false,
        larger_convert_policy: "ask".to_string(),
        no_notify: true,
    };
    let result = convert_batch_with_progress(&[], &opts, |_, _, _, _| {});
    assert!(result.succeeded.is_empty());
    assert!(result.failed.is_empty());
}

#[test]
fn test_convert_single_image_to_pdf() {
    let temp_dir = unique_test_dir("single_to_pdf");
    let test_img = temp_dir.join("single_to_pdf.png");
    let img = ::image::DynamicImage::new_rgb8(10, 10);
    img.save(&test_img).unwrap();

    if crate::deps::imagemagick_available() {
        let opts = ConvertOptions {
            target: "pdf".to_string(),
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
            custom_output_dir: None,
            hwaccel: None,
            force: false,
            backup: false,
            naming: NamingMode::Replace,
            delete_original: false,
            skip_same_ext: false,
            skip_if_larger: false,
            discord_target_size: "10MB".to_string(),
            auto_strip_metadata: false,
            larger_convert_policy: "ask".to_string(),
            no_notify: true,
        };
        let res = convert_single(&test_img, &opts);
        if let Ok(pdf_path) = res {
            assert!(pdf_path.exists());
            assert_eq!(pdf_path.extension().and_then(|e| e.to_str()), Some("pdf"));
        }
    }
    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_plan_output_path_detects_collision() {
    let temp_dir = unique_test_dir("dry_collision");
    let in_file = temp_dir.join("konvert_dry_input.png");
    let existing_out = temp_dir.join("konvert_dry_input.webp");
    fs::write(&in_file, b"test").unwrap();
    fs::write(&existing_out, b"exists").unwrap();

    let opts = ConvertOptions {
        target: "webp".to_string(),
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
        custom_output_dir: None,
        hwaccel: None,
        force: false,
        backup: false,
        naming: NamingMode::Replace,
        delete_original: false,
        skip_same_ext: false,
        skip_if_larger: false,
        discord_target_size: "10MB".to_string(),
        auto_strip_metadata: false,
        larger_convert_policy: "ask".to_string(),
        no_notify: true,
    };

    // force = false -> collision detected, new name predicted
    let (pred, exists) = plan_output_path(&in_file, &opts, false).unwrap();
    assert!(exists);
    assert_eq!(pred, temp_dir.join("konvert_dry_input_2.webp"));

    // force = true -> collision detected, but keeps original name for overwrite
    let (pred_force, exists_force) = plan_output_path(&in_file, &opts, true).unwrap();
    assert!(exists_force);
    assert_eq!(pred_force, existing_out);

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_determine_output_path_relative_same_file_guard() {
    let out = determine_output_path(Path::new("photo.jpg"), "jpg", None);
    assert_eq!(out, PathBuf::from("./photo_konvert.jpg"));
}

#[test]
fn test_determine_output_path_append_naming_mode() {
    let out = determine_output_path_with_naming(
        Path::new("/tmp/bouquet.png"),
        "jxl",
        None,
        NamingMode::Append,
    );
    assert_eq!(out, PathBuf::from("/tmp/bouquet.png.jxl"));

    // Same extension falls back to _konvert guard rather than .jxl.jxl
    let same = determine_output_path_with_naming(
        Path::new("/tmp/bouquet.jxl"),
        "jxl",
        None,
        NamingMode::Append,
    );
    assert_eq!(same, PathBuf::from("/tmp/bouquet_konvert.jxl"));
}

#[test]
fn test_plan_output_path_matches_all_five_actions() {
    let base_opts = ConvertOptions {
        target: "compress".to_string(),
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
        custom_output_dir: Some(PathBuf::from("/tmp")),
        hwaccel: None,
        force: false,
        backup: false,
        naming: NamingMode::Replace,
        delete_original: false,
        skip_same_ext: false,
        skip_if_larger: false,
        discord_target_size: "10MB".to_string(),
        auto_strip_metadata: false,
        larger_convert_policy: "ask".to_string(),
        no_notify: true,
    };

    let (p_vid_comp, _) = plan_output_path(Path::new("clip.mkv"), &base_opts, true).unwrap();
    assert_eq!(p_vid_comp, PathBuf::from("/tmp/clip_compressed.mp4"));

    let mut web_opts = base_opts.clone();
    web_opts.target = "web_opt".to_string();
    let (p_vid_web, _) = plan_output_path(Path::new("clip.webm"), &web_opts, true).unwrap();
    assert_eq!(p_vid_web, PathBuf::from("/tmp/clip_web.mp4"));

    let mut disc_opts = base_opts.clone();
    disc_opts.target = "discord".to_string();
    let (p_vid_disc, _) = plan_output_path(Path::new("clip.mov"), &disc_opts, true).unwrap();
    assert_eq!(p_vid_disc, PathBuf::from("/tmp/clip_discord.mp4"));

    let (p_pdf_disc, _) = plan_output_path(Path::new("doc.pdf"), &disc_opts, true).unwrap();
    assert_eq!(p_pdf_disc, PathBuf::from("/tmp/doc_compressed.pdf"));

    let (p_png_disc, _) = plan_output_path(Path::new("img.png"), &disc_opts, true).unwrap();
    assert_eq!(p_png_disc, PathBuf::from("/tmp/img_discord.webp"));

    // Legacy discord_20mb alias plans the same discord output
    disc_opts.target = "discord_20mb".to_string();
    let (p_vid_20, _) = plan_output_path(Path::new("clip.mov"), &disc_opts, true).unwrap();
    assert_eq!(p_vid_20, PathBuf::from("/tmp/clip_discord.mp4"));

    let mut resize_opts = base_opts.clone();
    resize_opts.target = "resize_1080p".to_string();
    let (p_svg_res, _) = plan_output_path(Path::new("icon.svg"), &resize_opts, true).unwrap();
    assert_eq!(p_svg_res, PathBuf::from("/tmp/icon_resized.png"));

    let mut jxl_opts = base_opts.clone();
    jxl_opts.target = "jxl".to_string();
    jxl_opts.image_lossless = true;
    let (p_jxl_l, _) = plan_output_path(Path::new("pic.png"), &jxl_opts, true).unwrap();
    assert_eq!(p_jxl_l, PathBuf::from("/tmp/pic.jxl"));

    jxl_opts.naming = NamingMode::Append;
    let (p_jxl_append, _) = plan_output_path(Path::new("pic.png"), &jxl_opts, true).unwrap();
    assert_eq!(p_jxl_append, PathBuf::from("/tmp/pic.png.jxl"));
}

#[test]
fn test_expand_files_recursive_finds_nested_files() {
    let temp_dir = unique_test_dir("rec_expand");
    let sub_dir = temp_dir.join("sub");
    let hidden_dir = temp_dir.join(".hidden");
    fs::create_dir_all(&sub_dir).unwrap();
    fs::create_dir_all(&hidden_dir).unwrap();

    let img1 = temp_dir.join("pic1.png");
    let img2 = sub_dir.join("pic2.jpg");
    let doc = sub_dir.join("doc.docx");
    let hidden_img = hidden_dir.join("secret.png");
    let txt = temp_dir.join("note.txt");

    fs::write(&img1, b"1").unwrap();
    fs::write(&img2, b"2").unwrap();
    fs::write(&doc, b"3").unwrap();
    fs::write(&hidden_img, b"hidden").unwrap();
    fs::write(&txt, b"txt").unwrap();

    let action = TargetAction::Convert("webp".to_string());
    let expanded = expand_files_recursive(std::slice::from_ref(&temp_dir), Some(&action));

    assert!(expanded.contains(&img1));
    assert!(expanded.contains(&img2));
    assert!(!expanded.contains(&hidden_img));
    assert!(!expanded.contains(&txt));

    let _ = fs::remove_dir_all(temp_dir);
}

#[cfg(unix)]
#[test]
fn test_expand_files_recursive_skips_symlink_loops() {
    let temp_dir =
        std::env::temp_dir().join(format!("konvert_test_symlink_loop_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).unwrap();
    let img = temp_dir.join("ok.png");
    fs::write(&img, b"png").unwrap();
    std::os::unix::fs::symlink(&temp_dir, temp_dir.join("loop")).unwrap();

    let expanded = expand_files_recursive(std::slice::from_ref(&temp_dir), None);
    assert_eq!(expanded, vec![img]);

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_target_action_parse_size_units() {
    assert!(matches!(
        TargetAction::parse("500kb"),
        Ok(TargetAction::TargetSize(512_000))
    ));
    assert!(matches!(
        TargetAction::parse("2m"),
        Ok(TargetAction::TargetSize(2_097_152))
    ));
    assert!(matches!(
        TargetAction::parse("1gb"),
        Ok(TargetAction::TargetSize(1_073_741_824))
    ));
}

#[test]
fn test_detect_extension_from_bytes_ftyp_ebml_jxl() {
    assert_eq!(
        detect_extension_from_bytes(b"\x00\x00\x00\x1cftypavif\x00\x00"),
        "avif"
    );
    assert_eq!(
        detect_extension_from_bytes(b"\x00\x00\x00\x1cftypheic\x00\x00"),
        "heic"
    );
    assert_eq!(
        detect_extension_from_bytes(b"\x00\x00\x00\x20ftypM4A \x00\x00"),
        "m4a"
    );
    assert_eq!(
        detect_extension_from_bytes(b"\x00\x00\x00\x14ftypqt  \x00\x00"),
        "mov"
    );
    assert_eq!(
        detect_extension_from_bytes(b"\x1A\x45\xDF\xA3\x9FwebmB\x82"),
        "webm"
    );
    assert_eq!(
        detect_extension_from_bytes(b"\x1A\x45\xDF\xA3matroska"),
        "mkv"
    );
    assert_eq!(detect_extension_from_bytes(b"\xFF\x0A\x00\x00"), "jxl");
    assert_eq!(
        detect_extension_from_bytes(b"\x00\x00\x00\x0CJXL \r\n\x87\n\x00\x00"),
        "jxl"
    );
}

#[test]
fn test_expand_files_recursive_matches_docs_and_gif_av1() {
    let temp_dir =
        std::env::temp_dir().join(format!("konvert_test_rec_docs_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).unwrap();

    let docx = temp_dir.join("note.docx");
    let udf = temp_dir.join("filing.udf");
    let gif = temp_dir.join("anim.gif");
    let png = temp_dir.join("pic.png");
    fs::write(&docx, b"d").unwrap();
    fs::write(&udf, b"u").unwrap();
    fs::write(&gif, b"g").unwrap();
    fs::write(&png, b"p").unwrap();

    let txt_action = TargetAction::Convert("txt".to_string());
    let txt_files = expand_files_recursive(std::slice::from_ref(&temp_dir), Some(&txt_action));
    assert!(txt_files.contains(&docx));
    assert!(txt_files.contains(&udf));
    assert!(!txt_files.contains(&gif));
    assert!(!txt_files.contains(&png));

    let av1_action = TargetAction::Convert("av1".to_string());
    let av1_files = expand_files_recursive(std::slice::from_ref(&temp_dir), Some(&av1_action));
    assert!(av1_files.contains(&gif));
    assert!(!av1_files.contains(&png));

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_reset_claimed_outputs_clears_state() {
    let dir = unique_test_dir("reset_claim");
    let path = dir.join("unique_test.webp");
    assert_eq!(claim_output_path(path.clone()).unwrap(), path);
    assert_ne!(claim_output_path(path.clone()).unwrap(), path);
    reset_claimed_outputs();
    assert_eq!(claim_output_path(path.clone()).unwrap(), path);
    reset_claimed_outputs();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_move_to_trash_in_dir_preserves_file_and_writes_trashinfo() {
    let dir = unique_test_dir("trash_spec");
    let trash_dir = dir.join("Trash");
    let orig = dir.join("my photo.png");
    fs::write(&orig, b"png-bytes").unwrap();

    let trashed = move_to_trash_in_dir(&orig, &trash_dir).unwrap();
    assert!(!orig.exists(), "original should have moved to Trash");
    assert!(
        trashed.exists(),
        "trashed file must exist inside Trash/files"
    );
    assert_eq!(fs::read(&trashed).unwrap(), b"png-bytes");

    let info_file = trash_dir.join("info").join("my photo.png.trashinfo");
    assert!(info_file.exists(), "trashinfo metadata must be written");
    let info_content = fs::read_to_string(&info_file).unwrap();
    assert!(info_content.contains("[Trash Info]"));
    assert!(info_content.contains("my%20photo.png"));
    assert!(info_content.contains("DeletionDate="));

    // Second file with same name gets unique _2 suffix inside Trash
    fs::write(&orig, b"png-bytes-2").unwrap();
    let trashed_2 = move_to_trash_in_dir(&orig, &trash_dir).unwrap();
    assert_ne!(trashed_2, trashed);
    assert!(trashed_2.exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_batch_skip_same_ext_skips_matching_files() {
    let dir = unique_test_dir("batch_skip");
    let already = dir.join("a.webp");
    fs::write(&already, b"dummy").unwrap();

    let opts = ConvertOptions {
        target: "webp".to_string(),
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
        naming: NamingMode::Replace,
        delete_original: false,
        skip_same_ext: true,
        skip_if_larger: false,
        discord_target_size: "10MB".to_string(),
        auto_strip_metadata: false,
        larger_convert_policy: "ask".to_string(),
        no_notify: true,
    };
    let res = convert_batch_with_progress(std::slice::from_ref(&already), &opts, |_, _, _, _| {});
    assert_eq!(res.skipped.len(), 1);
    assert!(res.succeeded.is_empty());
    assert!(res.failed.is_empty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_skip_if_larger_discards_bloated_output_and_keeps_existing_target() {
    if !crate::deps::imagemagick_available() && !crate::deps::command_exists("cwebp") {
        return;
    }
    let dir = unique_test_dir("skip_if_larger");
    let input = dir.join("tiny.jpg");

    // Create a small noisy JPEG at very low quality so lossless/q=100 WebP compression is larger.
    let mut img = ::image::RgbImage::new(32, 32);
    for (x, y, px) in img.enumerate_pixels_mut() {
        *px = ::image::Rgb([
            ((x * 37 + y * 13) % 256) as u8,
            ((x * 19 + y * 53) % 256) as u8,
            ((x * 71 + y * 29) % 256) as u8,
        ]);
    }
    {
        let mut file = fs::File::create(&input).unwrap();
        let mut enc = ::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 5);
        enc.encode_image(&img).unwrap();
    }

    // Pre-existing compressed WebP target with --force + --skip-if-larger must NOT be overwritten
    let existing_webp = dir.join("tiny_compressed.webp");
    fs::write(&existing_webp, b"preserve-me").unwrap();

    let opts = ConvertOptions {
        target: "compress".to_string(),
        quality: Some(100),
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
        custom_output_dir: None,
        hwaccel: None,
        force: true,
        backup: false,
        naming: NamingMode::Replace,
        delete_original: true,
        skip_same_ext: false,
        skip_if_larger: true,
        discord_target_size: "10MB".to_string(),
        auto_strip_metadata: false,
        larger_convert_policy: "ask".to_string(),
        no_notify: true,
    };

    let outcome = convert_single_outcome_with_progress(&input, &opts, |_, _| {}).unwrap();
    match outcome {
        ConvertOutcome::Skipped(
            p,
            SkipReason::LargerThanInput {
                orig_bytes,
                out_bytes,
            },
        ) => {
            assert_eq!(p, input);
            assert!(out_bytes >= orig_bytes);
        }
        other => panic!("Expected Skipped(LargerThanInput), got {:?}", other),
    }
    assert!(
        input.exists(),
        "original input must not be trashed when skipped"
    );
    assert_eq!(
        fs::read(&existing_webp).unwrap(),
        b"preserve-me",
        "existing target must never be overwritten"
    );

    // Without --force and without pre-existing target, bloated output is deleted cleanly
    let _ = fs::remove_file(&existing_webp);
    let mut no_force_opts = opts.clone();
    no_force_opts.force = false;
    let outcome2 = convert_single_outcome_with_progress(&input, &no_force_opts, |_, _| {}).unwrap();
    assert!(matches!(
        outcome2,
        ConvertOutcome::Skipped(_, SkipReason::LargerThanInput { .. })
    ));
    assert!(!existing_webp.exists(), "bloated output must be deleted");
    assert!(input.exists(), "original input must remain intact");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_skip_if_larger_preserves_format_conversions() {
    let dir = unique_test_dir("skip_if_larger_format_convert");
    let input_png = dir.join("sample.png");
    let img = ::image::DynamicImage::new_rgb8(64, 64);
    img.save(&input_png).unwrap();
    let png_bytes = fs::metadata(&input_png).unwrap().len();

    let opts = ConvertOptions {
        target: "bmp".to_string(),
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
        custom_output_dir: None,
        hwaccel: None,
        force: false,
        backup: false,
        naming: NamingMode::Replace,
        delete_original: false,
        skip_same_ext: false,
        skip_if_larger: true,
        discord_target_size: "10MB".to_string(),
        auto_strip_metadata: false,
        larger_convert_policy: "ask".to_string(),
        no_notify: true,
    };

    let outcome = convert_single_outcome_with_progress(&input_png, &opts, |_, _| {}).unwrap();
    let bmp_path = match outcome {
        ConvertOutcome::Converted(p) => p,
        other => panic!(
            "Expected format conversion png -> bmp to succeed, got {:?}",
            other
        ),
    };
    assert!(bmp_path.exists());
    assert!(input_png.exists());
    let bmp_bytes = fs::metadata(&bmp_path).unwrap().len();
    assert!(
        bmp_bytes > png_bytes,
        "BMP should be larger than PNG ({} vs {}), yet not skipped",
        bmp_bytes,
        png_bytes
    );

    if crate::deps::command_exists("ffmpeg") {
        let input_mp3 = dir.join("tone.mp3");
        let status = Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=44100:cl=mono",
                "-t",
                "0.2",
                "-b:a",
                "32k",
            ])
            .arg(&input_mp3)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        if status.success() && input_mp3.exists() {
            let mp3_bytes = fs::metadata(&input_mp3).unwrap().len();
            let mut wav_opts = opts.clone();
            wav_opts.target = "wav".to_string();
            let wav_outcome =
                convert_single_outcome_with_progress(&input_mp3, &wav_opts, |_, _| {}).unwrap();
            let wav_path = match wav_outcome {
                ConvertOutcome::Converted(p) => p,
                other => panic!(
                    "Expected format conversion mp3 -> wav to succeed, got {:?}",
                    other
                ),
            };
            assert!(wav_path.exists());
            assert!(input_mp3.exists());
            assert!(fs::metadata(&wav_path).unwrap().len() > mp3_bytes);
        }
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_pre_existing_snapshot_no_leak_and_no_sibling_clobber() {
    let dir = unique_test_dir("preskip_guard");
    let existing = dir.join("corrupt_compressed.webp");
    fs::write(&existing, b"sibling-output").unwrap();

    // Direct RAII guard drop removes temp snapshot without touching target
    let guard = PreExistingSnapshotGuard::capture(existing.clone()).unwrap();
    let snap_path = guard.snap.clone();
    assert!(snap_path.exists());
    drop(guard);
    assert!(
        !snap_path.exists(),
        "snapshot temp file must be cleaned up on drop"
    );
    assert_eq!(fs::read(&existing).unwrap(), b"sibling-output");

    // Error during conversion must not clobber existing sibling output
    let bad_jpg = dir.join("corrupt.jpg");
    fs::write(&bad_jpg, b"not-a-valid-jpeg").unwrap();
    let opts = ConvertOptions {
        target: "compress".to_string(),
        quality: Some(80),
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
        custom_output_dir: None,
        hwaccel: None,
        force: true,
        backup: false,
        naming: NamingMode::Replace,
        delete_original: false,
        skip_same_ext: false,
        skip_if_larger: true,
        discord_target_size: "10MB".to_string(),
        auto_strip_metadata: false,
        larger_convert_policy: "ask".to_string(),
        no_notify: true,
    };
    assert!(convert_single_outcome_with_progress(&bad_jpg, &opts, |_, _| {}).is_err());
    assert_eq!(fs::read(&existing).unwrap(), b"sibling-output");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_jxl_lossless_direct_convert_options() {
    let dir = unique_test_dir("jxl_lossless_direct");
    let png = dir.join("pic.png");
    let mp4 = dir.join("clip.mp4");
    ::image::DynamicImage::new_rgb8(8, 8).save(&png).unwrap();
    fs::write(&mp4, b"mp4").unwrap();

    let opts = ConvertOptions {
        target: "jxl_lossless".to_string(),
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
        custom_output_dir: None,
        hwaccel: None,
        force: false,
        backup: false,
        naming: NamingMode::Replace,
        delete_original: false,
        skip_same_ext: false,
        skip_if_larger: true,
        discord_target_size: "10MB".to_string(),
        auto_strip_metadata: false,
        larger_convert_policy: "ask".to_string(),
        no_notify: true,
    };

    let (planned, _) = plan_output_path(&png, &opts, false).unwrap();
    assert_eq!(planned, dir.join("pic.jxl"));

    let action = TargetAction::parse(&opts.target).unwrap();
    assert!(is_input_supported_for_action(&png, &action));
    assert!(!is_input_supported_for_action(&mp4, &action));

    let expanded = expand_files_recursive(std::slice::from_ref(&dir), Some(&action));
    assert_eq!(expanded, vec![png.clone()]);

    if crate::deps::command_exists("cjxl") {
        let outcome = convert_single_outcome_with_progress(&png, &opts, |_, _| {}).unwrap();
        match outcome {
            ConvertOutcome::Converted(out) => {
                assert_eq!(out, dir.join("pic.jxl"));
                assert!(out.exists());
            }
            other => panic!("Expected Converted for jxl_lossless, got {:?}", other),
        }
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_gif_rotate_flip_dispatch() {
    let dir = unique_test_dir("gif_rotate_flip");
    let gif = dir.join("anim.gif");
    fs::write(&gif, b"GIF89a").unwrap();

    let rot_action = TargetAction::parse("rotate-90").unwrap();
    let flip_action = TargetAction::parse("flip-h").unwrap();
    assert!(is_input_supported_for_action(&gif, &rot_action));
    assert!(is_input_supported_for_action(&gif, &flip_action));

    let expanded_rot = expand_files_recursive(std::slice::from_ref(&dir), Some(&rot_action));
    assert_eq!(expanded_rot, vec![gif.clone()]);

    let opts = ConvertOptions {
        target: "rotate-90".to_string(),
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
        custom_output_dir: None,
        hwaccel: None,
        force: false,
        backup: false,
        naming: NamingMode::Replace,
        delete_original: false,
        skip_same_ext: false,
        skip_if_larger: false,
        discord_target_size: "10MB".to_string(),
        auto_strip_metadata: false,
        larger_convert_policy: "ask".to_string(),
        no_notify: true,
    };
    let (planned_rot, _) = plan_output_path(&gif, &opts, false).unwrap();
    assert_eq!(planned_rot, dir.join("anim_rotated_90.gif"));

    let mut flip_opts = opts;
    flip_opts.target = "flip-h".to_string();
    let (planned_flip, _) = plan_output_path(&gif, &flip_opts, false).unwrap();
    assert_eq!(planned_flip, dir.join("anim_flipped_h.gif"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_same_target_trash_guard_with_parent_dir_and_symlink() {
    let dir = unique_test_dir("same_target_trash_guard");
    let sub = dir.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let real = dir.join("photo.png");
    fs::write(&real, b"png-bytes").unwrap();

    let dotdot = sub.join("..").join("photo.png");
    trash_original_after_success(&dotdot, &real).unwrap();
    assert!(real.exists(), "same target via .. must never be trashed");

    #[cfg(unix)]
    {
        let link = dir.join("alias.png");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        trash_original_after_success(&link, &real).unwrap();
        assert!(real.exists(), "symlink target must remain intact");
        assert!(
            fs::symlink_metadata(&link).is_ok(),
            "same-target symlink must not be trashed"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_expand_files_recursive_txt_includes_subtitles_and_excludes_pdf() {
    let dir = unique_test_dir("rec_txt_subs");
    let srt = dir.join("movie.srt");
    let vtt = dir.join("clip.vtt");
    let docx = dir.join("report.docx");
    let udf = dir.join("doc.udf");
    let pdf = dir.join("manual.pdf");
    let png = dir.join("img.png");

    for f in [&srt, &vtt, &docx, &udf, &pdf, &png] {
        fs::write(f, b"x").unwrap();
    }

    let txt_action = TargetAction::Convert("txt".to_string());
    let collected = expand_files_recursive(std::slice::from_ref(&dir), Some(&txt_action));
    assert!(collected.contains(&srt));
    assert!(collected.contains(&vtt));
    assert!(collected.contains(&docx));
    assert!(collected.contains(&udf));
    assert!(
        !collected.contains(&pdf),
        "pdf -> txt is unsupported and must not be collected"
    );
    assert!(!collected.contains(&png));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_restore_clean_name_after_trash_handles_modes_and_guards() {
    let dir = unique_test_dir("restore_name");

    // 1. Replace mode: original trashed -> photo_clean.jpg becomes photo.jpg
    let in1 = dir.join("photo.jpg");
    let out1 = dir.join("photo_clean.jpg");
    fs::write(&out1, b"cleaned").unwrap();
    let restored1 = restore_clean_name_after_trash(&in1, &out1, None, NamingMode::Replace);
    assert_eq!(restored1, dir.join("photo.jpg"));
    assert!(restored1.exists());
    assert!(!out1.exists());

    // 2. Append mode with changed extension: pic.png -> pic_compressed.webp -> pic.png.webp
    let in2 = dir.join("pic.png");
    let out2 = dir.join("pic_compressed.webp");
    fs::write(&out2, b"webp").unwrap();
    let restored2 = restore_clean_name_after_trash(&in2, &out2, None, NamingMode::Append);
    assert_eq!(restored2, dir.join("pic.png.webp"));
    assert!(restored2.exists());

    // 3. Collision guard: if clean target already exists, keep suffixed output
    let in4 = dir.join("pic2.png");
    let clean4 = dir.join("pic2.webp");
    let out4 = dir.join("pic2_compressed.webp");
    fs::write(&clean4, b"existing-target").unwrap();
    fs::write(&out4, b"new-compressed").unwrap();
    let restored4 = restore_clean_name_after_trash(&in4, &out4, None, NamingMode::Replace);
    assert_eq!(restored4, out4);
    assert_eq!(fs::read(&clean4).unwrap(), b"existing-target");

    // 4. custom_output_dir guard: never renames when custom_output_dir is Some
    let custom_dir = dir.join("out");
    fs::create_dir_all(&custom_dir).unwrap();
    let in5 = dir.join("clip.mp4");
    let out5 = custom_dir.join("clip_muted.mp4");
    fs::write(&out5, b"muted").unwrap();
    let restored5 =
        restore_clean_name_after_trash(&in5, &out5, Some(&custom_dir), NamingMode::Replace);
    assert_eq!(restored5, out5);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_target_action_parse_v060_variants() {
    assert_eq!(
        TargetAction::parse("rotate-90").unwrap(),
        TargetAction::Rotate(RotateAngle::Deg90)
    );
    assert_eq!(
        TargetAction::parse("rotate_180").unwrap(),
        TargetAction::Rotate(RotateAngle::Deg180)
    );
    assert_eq!(
        TargetAction::parse("rotate-270").unwrap(),
        TargetAction::Rotate(RotateAngle::Deg270)
    );
    assert_eq!(
        TargetAction::parse("flip-h").unwrap(),
        TargetAction::Flip(FlipAxis::Horizontal)
    );
    assert_eq!(
        TargetAction::parse("flip-vertical").unwrap(),
        TargetAction::Flip(FlipAxis::Vertical)
    );
    assert_eq!(
        TargetAction::parse("split-pdf").unwrap(),
        TargetAction::SplitPdf
    );
    assert_eq!(
        TargetAction::parse("pdf-pages:1-3,5,r1").unwrap(),
        TargetAction::PdfPages("1-3,5,r1".to_string())
    );
    assert_eq!(
        TargetAction::parse("decode-qr").unwrap(),
        TargetAction::DecodeQr
    );
    assert_eq!(
        TargetAction::parse("normalize").unwrap(),
        TargetAction::NormalizeAudio
    );
    assert_eq!(
        TargetAction::parse("remove-audio").unwrap(),
        TargetAction::RemoveAudio
    );
    assert_eq!(
        TargetAction::parse("mute").unwrap(),
        TargetAction::RemoveAudio
    );
}

#[test]
fn test_auto_strip_metadata_removes_real_image_and_audio_metadata() {
    let dir = unique_test_dir("auto_strip_meta");

    // 1. Real JPEG with injected EXIF APP1 payload -> convert to webp/jpg/png with auto_strip_metadata=true
    let base_jpg = dir.join("base.jpg");
    let img = ::image::DynamicImage::new_rgb8(32, 32);
    img.save_with_format(&base_jpg, ::image::ImageFormat::Jpeg)
        .unwrap();
    let raw_jpg = fs::read(&base_jpg).unwrap();
    assert!(raw_jpg.starts_with(b"\xFF\xD8"));

    // Inject fake EXIF APP1 marker immediately after SOI
    let exif_payload = b"Exif\x00\x00II*\x00\x08\x00\x00\x00\x00\x00\x00\x00\x00\x00GPS_SECRET";
    let seg_len = (exif_payload.len() + 2) as u16;
    let mut tagged_jpg = Vec::with_capacity(raw_jpg.len() + exif_payload.len() + 4);
    tagged_jpg.extend_from_slice(&raw_jpg[..2]);
    tagged_jpg.extend_from_slice(&[0xFF, 0xE1]);
    tagged_jpg.extend_from_slice(&seg_len.to_be_bytes());
    tagged_jpg.extend_from_slice(exif_payload);
    tagged_jpg.extend_from_slice(&raw_jpg[2..]);
    let exif_jpg = dir.join("tagged.jpg");
    fs::write(&exif_jpg, &tagged_jpg).unwrap();
    assert!(
        fs::read(&exif_jpg)
            .unwrap()
            .windows(10)
            .any(|w| w == b"GPS_SECRET")
    );

    let mut opts = ConvertOptions {
        target: "webp".to_string(),
        quality: Some(80),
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
        force: true,
        backup: false,
        naming: NamingMode::Replace,
        delete_original: false,
        skip_same_ext: false,
        skip_if_larger: false,
        discord_target_size: "10MB".to_string(),
        auto_strip_metadata: true,
        larger_convert_policy: "ask".to_string(),
        no_notify: true,
    };

    for fmt in ["webp", "png", "jpg"] {
        opts.target = fmt.to_string();
        let out = convert_single(&exif_jpg, &opts).unwrap();
        let out_bytes = fs::read(&out).unwrap();
        assert!(
            !out_bytes.windows(10).any(|w| w == b"GPS_SECRET"),
            "EXIF payload leaked into {} output",
            fmt
        );
        assert!(
            !out_bytes.windows(6).any(|w| w == b"Exif\x00\x00"),
            "Exif header leaked into {} output",
            fmt
        );
    }

    // 2. Real audio metadata removal via convert_audio_with_policy_and_strip
    if crate::deps::command_exists("ffmpeg") && crate::deps::command_exists("ffprobe") {
        let tagged_mp3 = dir.join("tagged.mp3");
        let synth = Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.3",
                "-metadata",
                "title=SecretAudioTitle",
                "-metadata",
                "comment=SecretComment",
            ])
            .arg(&tagged_mp3)
            .output()
            .unwrap();
        if synth.status.success() {
            opts.target = "flac".to_string();
            let out_flac = convert_single(&tagged_mp3, &opts).unwrap();
            let probe = crate::converter::ffprobe_cmd(&out_flac)
                .args(["-show_entries", "format_tags", "-of", "json"])
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&probe.stdout);
            assert!(!stdout.contains("SecretAudioTitle"));
            assert!(!stdout.contains("SecretComment"));
        }
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_larger_convert_policy_keep_skip_and_defer_ask() {
    let dir = unique_test_dir("larger_convert_policy");
    let png = dir.join("tiny.png");
    ::image::DynamicImage::new_rgb8(32, 32)
        .save_with_format(&png, ::image::ImageFormat::Png)
        .unwrap();

    let mut opts = ConvertOptions {
        target: "bmp".to_string(),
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
        custom_output_dir: None,
        hwaccel: None,
        force: true,
        backup: false,
        naming: NamingMode::Replace,
        delete_original: true,
        skip_same_ext: false,
        skip_if_larger: true,
        discord_target_size: "10MB".to_string(),
        auto_strip_metadata: false,
        larger_convert_policy: "skip".to_string(),
        no_notify: true,
    };

    // 1. "skip" removes bloated BMP and preserves original PNG + pre-existing target
    let existing_bmp = dir.join("tiny.bmp");
    fs::write(&existing_bmp, b"preserve-bmp").unwrap();
    match convert_single_for_dispatch(&png, &opts, true, |_, _| {}).unwrap() {
        DispatchConvertOutcome::Skipped(p, SkipReason::LargerThanInput { .. }) => {
            assert_eq!(p, png);
        }
        other => panic!("expected Skipped(LargerThanInput), got {:?}", other),
    }
    assert!(png.exists(), "original must not be trashed on skip");
    assert_eq!(fs::read(&existing_bmp).unwrap(), b"preserve-bmp");

    // 2. "ask" with defer_ask=true returns NeedsLargerDecision without trashing original
    opts.larger_convert_policy = "ask".to_string();
    let cand = match convert_single_for_dispatch(&png, &opts, true, |_, _| {}).unwrap() {
        DispatchConvertOutcome::NeedsLargerDecision(c) => c,
        other => panic!("expected NeedsLargerDecision, got {:?}", other),
    };
    assert!(
        png.exists(),
        "original must remain untouched until user chooses"
    );
    assert!(cand.out_bytes > cand.orig_bytes);
    let (_inp, reason) = finalize_larger_convert_skip(cand);
    assert!(matches!(reason, SkipReason::LargerThanInput { .. }));
    assert_eq!(fs::read(&existing_bmp).unwrap(), b"preserve-bmp");

    // 3. "keep" keeps output
    reset_claimed_outputs();
    opts.larger_convert_policy = "keep".to_string();
    opts.delete_original = false;
    match convert_single_for_dispatch(&png, &opts, true, |_, _| {}).unwrap() {
        DispatchConvertOutcome::Converted(out) => {
            assert_eq!(out, existing_bmp);
            assert!(fs::metadata(&out).unwrap().len() > fs::metadata(&png).unwrap().len());
        }
        other => panic!("expected Converted, got {:?}", other),
    }

    let _ = fs::remove_dir_all(&dir);
}
