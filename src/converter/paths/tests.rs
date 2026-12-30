use super::*;

fn unique_paths_dir(tag: &str) -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CNT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "konvert_paths_test_{}_{}_{}",
        tag,
        std::process::id(),
        CNT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn test_get_output_dir_sanitizes_dash_and_colon() {
    assert_eq!(
        get_output_dir(Path::new("a.jpg"), Some(Path::new("-out"))),
        PathBuf::from("./-out")
    );
    assert_eq!(
        get_output_dir(Path::new("a.jpg"), Some(Path::new("out:2026"))),
        PathBuf::from("./out:2026")
    );
    assert_eq!(
        get_output_dir(Path::new("-dir/a.jpg"), None),
        PathBuf::from("./-dir")
    );
    assert_eq!(
        get_output_dir(Path::new("dir:1/a.jpg"), None),
        PathBuf::from("./dir:1")
    );
    assert_eq!(
        get_output_dir(Path::new("a.jpg"), Some(Path::new("-"))),
        PathBuf::from("./-")
    );
}

#[test]
fn test_im_input_arg_escapes_globs_dash_and_colon() {
    assert_eq!(
        im_input_arg(Path::new("photo [1].jpg")),
        OsString::from("./photo \\[1\\].jpg")
    );
    assert_eq!(
        im_input_arg(Path::new("scan?.png")),
        OsString::from("./scan\\?.png")
    );
    assert_eq!(
        im_input_arg(Path::new("star*.png")),
        OsString::from("./star\\*.png")
    );
    assert_eq!(im_input_arg(Path::new("-out")), OsString::from("./-out"));
    assert_eq!(
        im_input_arg(Path::new("out:2026")),
        OsString::from("./out:2026")
    );
    assert_eq!(im_input_arg(Path::new("-")), OsString::from("-"));
}

#[test]
fn test_paths_refer_to_same_target_with_parent_dir_and_symlinks() {
    assert!(paths_refer_to_same_target(
        Path::new("sub/../photo.jpg"),
        Path::new("photo.jpg")
    ));
    assert!(paths_refer_to_same_target(
        Path::new("/tmp/sub/../photo.jpg"),
        Path::new("/tmp/photo.jpg")
    ));
    assert!(!paths_refer_to_same_target(
        Path::new("sub/../a.jpg"),
        Path::new("b.jpg")
    ));

    #[cfg(unix)]
    {
        let dir = unique_paths_dir("same_target_symlink");
        let real = dir.join("real.jpg");
        let link = dir.join("link.jpg");
        let other = dir.join("other.jpg");
        fs::write(&real, b"real").unwrap();
        fs::write(&other, b"other").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        assert!(paths_refer_to_same_target(&link, &real));
        assert!(!paths_refer_to_same_target(&link, &other));
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn test_pending_output_and_safe_dir_in_percent_dir() {
    let dir = unique_paths_dir("50% off");
    let target = dir.join("50% off.webp");
    let pending = PendingOutput::new(&target);
    assert!(
        !pending.path().to_string_lossy().contains('%'),
        "staging temp path must not contain '%' for CLI pattern tools"
    );
    assert_eq!(
        pending.path().extension().and_then(|e| e.to_str()),
        Some("webp")
    );
    fs::write(pending.path(), b"webp-payload").unwrap();
    let committed = pending.commit().unwrap();
    assert_eq!(committed, target);
    assert_eq!(fs::read(&target).unwrap(), b"webp-payload");

    let safe_pattern = safe_dir_for_pattern(&dir);
    assert!(!safe_pattern.to_string_lossy().contains('%'));
    assert_eq!(
        safe_dir_for_pattern(Path::new("-out")),
        PathBuf::from("./-out")
    );

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn test_move_to_trash_in_dir_preserves_symlinks_and_trashinfo() {
    let dir = unique_paths_dir("trash_symlink");
    let trash_dir = dir.join("Trash");
    let real = dir.join("real.png");
    let link = dir.join("my link.png");
    let dangling = dir.join("dangling.png");
    fs::write(&real, b"real-data").unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    std::os::unix::fs::symlink(dir.join("missing.png"), &dangling).unwrap();

    let trashed_link = move_to_trash_in_dir(&link, &trash_dir).unwrap();
    assert!(real.exists(), "symlink target must remain intact");
    assert!(fs::symlink_metadata(&link).is_err());
    assert!(
        fs::symlink_metadata(&trashed_link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let info = fs::read_to_string(trash_dir.join("info/my link.png.trashinfo")).unwrap();
    assert!(info.contains("my%20link.png"));
    assert!(!info.contains("real.png"));

    let trashed_dangling = move_to_trash_in_dir(&dangling, &trash_dir).unwrap();
    assert!(
        fs::symlink_metadata(&trashed_dangling)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_restore_clean_name_respects_claimed_outputs_and_clear() {
    let dir = unique_paths_dir("restore_claimed");
    let input = dir.join("photo.png");
    let clean = dir.join("photo.webp");
    let output = dir.join("photo_2.webp");
    fs::write(&output, b"out").unwrap();

    // Pre-claim `clean` in claimed_outputs() -> restore must NOT rename `output` onto `clean`.
    let claimed_clean = claim_output_path_with_force(clean.clone(), false).unwrap();
    assert_eq!(claimed_clean, clean);
    let kept = restore_clean_name_after_trash(&input, &output, None, NamingMode::Replace);
    assert_eq!(kept, output);

    clear_claimed_outputs();
    let renamed = restore_clean_name_after_trash(&input, &output, None, NamingMode::Replace);
    assert_eq!(renamed, clean);
    assert!(clean.exists());

    clear_claimed_outputs();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_temp_file_guard_removes_on_drop_unless_disarmed() {
    let dir = unique_paths_dir("temp_file_guard");
    let doomed = dir.join("ephemeral.tmp");
    fs::write(&doomed, b"temp").unwrap();
    {
        let _guard = TempFileGuard::new(doomed.clone());
        assert!(doomed.exists());
    }
    assert!(!doomed.exists(), "TempFileGuard must delete file on drop");

    let kept = dir.join("disarmed.tmp");
    fs::write(&kept, b"keep").unwrap();
    {
        let guard = TempFileGuard::new(kept.clone());
        guard.disarm();
    }
    assert!(kept.exists(), "disarmed TempFileGuard must keep file");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_next_free_path_caps_at_9999_and_errors() {
    let candidate = Path::new("/tmp/photo.webp");
    let calls = std::cell::Cell::new(0u32);
    let err = next_free_path(candidate, |_| {
        calls.set(calls.get() + 1);
        true
    })
    .unwrap_err();
    assert_eq!(
        calls.get(),
        MAX_COLLISION_ATTEMPTS,
        "must check candidate + _2..=_9999 (9999 total checks)"
    );
    assert!(err.to_string().contains("9999"));

    let ok_9999 =
        next_free_path(candidate, |p| !p.to_string_lossy().ends_with("_9999.webp")).unwrap();
    assert_eq!(ok_9999, PathBuf::from("/tmp/photo_9999.webp"));
}

#[test]
fn test_centralized_command_builders_use_osstr_and_hardened_defaults() {
    let ff = ffmpeg_cmd(Path::new("-dash:colon.mp4"));
    let ff_args: Vec<String> = ff
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(ff.get_program().to_string_lossy(), "ffmpeg");
    assert!(ff_args.contains(&"-nostdin".to_string()));
    assert!(ff_args.windows(4).any(|w| w
        == [
            "-protocol_whitelist",
            "file,pipe",
            "-i",
            "./-dash:colon.mp4"
        ]));

    let fp = ffprobe_cmd(Path::new("file:evil.mkv"));
    let fp_args: Vec<String> = fp
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(fp.get_program().to_string_lossy(), "ffprobe");
    assert!(
        fp_args
            .windows(4)
            .any(|w| w == ["-protocol_whitelist", "file,pipe", "-i", "./file:evil.mkv"])
    );

    let gs = gs_cmd();
    let gs_args: Vec<String> = gs
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(gs.get_program().to_string_lossy(), "gs");
    assert!(gs_args.contains(&"-dSAFER".to_string()));
    assert!(gs_args.contains(&"-dBATCH".to_string()));
    assert!(gs_args.contains(&"-dNOPAUSE".to_string()));
    assert!(gs_args.contains(&"-sDEVICE=pdfwrite".to_string()));
}
