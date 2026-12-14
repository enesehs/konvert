use super::*;
use std::fs;
use std::path::Path;

#[test]
fn test_has_konvert_desktop_files_in_dir_detects_any_konvert_menu() {
    let dir = std::env::temp_dir().join(format!(
        "konvert_test_dolphin_detect_dir_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    assert!(!has_konvert_desktop_files_in_dir(&dir));

    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("ark_extract.desktop"), b"other").unwrap();
    assert!(!has_konvert_desktop_files_in_dir(&dir));

    // Any konvert_*.desktop (even without konvert_photos.desktop) must be detected.
    fs::write(dir.join("konvert_videos.desktop"), b"videos").unwrap();
    assert!(has_konvert_desktop_files_in_dir(&dir));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_all_action_ids_are_unique() {
    let mut ids: Vec<&str> = ALL_ACTIONS.iter().map(|action| action.id).collect();
    let total = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), total, "duplicate action id");
}

#[test]
fn test_all_actions_have_9_language_labels() {
    for act in ALL_ACTIONS {
        for (lang, val) in [
            ("en", act.name_en),
            ("tr", act.name_tr),
            ("de", act.name_de),
            ("fr", act.name_fr),
            ("es", act.name_es),
            ("it", act.name_it),
            ("ru", act.name_ru),
            ("zh", act.name_zh),
            ("ja", act.name_ja),
        ] {
            assert!(
                !val.trim().is_empty(),
                "action {} missing name_{}",
                act.id,
                lang
            );
        }
    }
}

#[test]
fn test_dolphin_first_action_uses_konvert_symbolic_and_numeric_order() {
    let temp_dir =
        std::env::temp_dir().join(format!("konvert_test_dolphin_menu_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    let default_ids: Vec<String> = ALL_ACTIONS
        .iter()
        .filter(|a| a.default_enabled)
        .map(|a| a.id.to_string())
        .collect();
    install_dolphin_service_with_options(
        &default_ids,
        Some("/usr/bin/konvert"),
        Some(temp_dir.clone()),
    )
    .expect("dolphin service install");

    for fname in [
        "konvert_photos.desktop",
        "konvert_videos.desktop",
        "konvert_pdf.desktop",
        "konvert_subtitles.desktop",
    ] {
        let content = fs::read_to_string(temp_dir.join(fname)).unwrap();
        let header_block = content.split("[Desktop Action ").next().unwrap();
        assert!(
            header_block.contains("Icon=konvert-symbolic"),
            "{fname} submenu entry must use konvert-symbolic"
        );
        assert!(header_block.contains("X-KDE-Priority=TopLevel"));
        assert!(header_block.contains("X-KDE-Submenu=Konvert"));
        assert!(content.contains("X-KDE-ServiceTypes=KonqPopupMenu/Plugin"));
        assert!(content.contains("Name[it]="));
        assert!(content.contains("Name[ru]="));
        assert!(content.contains("Name[zh]="));
        assert!(content.contains("Name[ja]="));
        let first_action_block = content.split("[Desktop Action ").nth(1).unwrap();
        assert!(
            first_action_block.starts_with("00_quickConvert]")
                && first_action_block.contains("Icon=konvert-symbolic"),
            "{fname} first action must be 00_quickConvert with konvert-symbolic"
        );
        let second_action_block = content.split("[Desktop Action ").nth(2).unwrap();
        assert!(
            second_action_block.starts_with("01_batchAdd]"),
            "{fname} second action must be 01_batchAdd"
        );
        assert!(content.contains("[Desktop Action 99_openSettings]"));
    }

    let photos_content = fs::read_to_string(temp_dir.join("konvert_photos.desktop")).unwrap();
    assert!(photos_content.contains("01_compressPhoto"));
    assert!(photos_content.contains("19_rotate90"));
    assert!(photos_content.contains("_SEPARATOR_"));
    assert!(!photos_content.contains("toSVG"));

    let videos_content = fs::read_to_string(temp_dir.join("konvert_videos.desktop")).unwrap();
    assert!(videos_content.contains("04_stripMetadataVideo"));
    assert!(videos_content.contains("video/x-m4v;"));
    assert!(videos_content.contains("video/3gpp;video/3gpp2;"));

    let music_content = fs::read_to_string(temp_dir.join("konvert_music.desktop")).unwrap();
    assert!(music_content.contains("audio/wav;"));
    assert!(music_content.contains("audio/x-opus+ogg;"));

    let pdf_multi = fs::read_to_string(temp_dir.join("konvert_pdf_multi.desktop")).unwrap();
    assert!(pdf_multi.contains("X-KDE-MinNumberOfUrls=2"));
    assert!(pdf_multi.contains("04_mergePDFs"));

    let mixed = fs::read_to_string(temp_dir.join("konvert_mixed.desktop")).unwrap();
    assert!(mixed.contains("X-KDE-MinNumberOfUrls=2"));
    assert!(mixed.contains("X-KDE-Submenu=Konvert (Batch)"));
    assert!(mixed.contains("Actions=00_quickConvert;01_batchAdd;"));

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_dolphin_flat_menu_pinned_actions_and_stale_cleanup() {
    let temp_dir =
        std::env::temp_dir().join(format!("konvert_test_dolphin_opts_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).unwrap();
    fs::write(temp_dir.join("konvert_stale_old.desktop"), b"old").unwrap();
    fs::write(temp_dir.join("konvert_pinned_videos.desktop"), b"old").unwrap();

    let enabled = vec![
        "to_webp".to_string(),
        "compress_photo".to_string(),
        "rotate_90".to_string(),
    ];
    let opts = DolphinMenuOptions {
        top_level: false,
        flat_menu: true,
        pinned_actions: vec!["to_webp".to_string()],
    };

    install_dolphin_service_with_menu_options(
        &enabled,
        &opts,
        Some("/usr/bin/konvert"),
        Some(temp_dir.clone()),
    )
    .unwrap();

    assert!(!temp_dir.join("konvert_stale_old.desktop").exists());
    assert!(!temp_dir.join("konvert_pinned_videos.desktop").exists());

    let photos = fs::read_to_string(temp_dir.join("konvert_photos.desktop")).unwrap();
    assert!(!photos.contains("X-KDE-Submenu="));
    assert!(!photos.contains("X-KDE-Priority=TopLevel"));
    assert!(photos.contains("_SEPARATOR_"));

    let pinned_photos = fs::read_to_string(temp_dir.join("konvert_pinned_photos.desktop")).unwrap();
    assert!(pinned_photos.contains("X-KDE-Priority=TopLevel"));
    assert!(!pinned_photos.contains("X-KDE-Submenu="));
    assert!(pinned_photos.contains("06_toWebP"));

    let mixed = fs::read_to_string(temp_dir.join("konvert_mixed.desktop")).unwrap();
    assert!(
        !mixed.contains("X-KDE-Submenu="),
        "konvert_mixed.desktop must honor flat_menu=true"
    );
    assert!(!mixed.contains("X-KDE-Priority=TopLevel"));

    // Re-run with empty pinned_actions to verify stale pinned file is removed
    let opts_empty = DolphinMenuOptions {
        top_level: true,
        flat_menu: false,
        pinned_actions: vec![],
    };
    install_dolphin_service_with_menu_options(
        &enabled,
        &opts_empty,
        Some("/usr/bin/konvert"),
        Some(temp_dir.clone()),
    )
    .unwrap();
    assert!(!temp_dir.join("konvert_pinned_photos.desktop").exists());

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_quote_desktop_exec_handles_spaces_and_special_chars() {
    use super::super::quote_desktop_exec;
    assert_eq!(quote_desktop_exec("/usr/bin/konvert"), "/usr/bin/konvert");
    assert_eq!(
        quote_desktop_exec("/opt/My Apps/konvert$1"),
        "\"/opt/My Apps/konvert\\\\$1\""
    );
    assert_eq!(
        quote_desktop_exec("/opt/100%/konvert"),
        "/opt/100%%/konvert"
    );
}

#[test]
fn test_dolphin_pinned_min_urls_does_not_hide_single_file_actions() {
    let temp_dir = std::env::temp_dir().join(format!(
        "konvert_test_dolphin_pinned_split_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&temp_dir);

    let enabled = vec!["compress_doc".to_string(), "merge_pdfs".to_string()];
    let opts = DolphinMenuOptions {
        top_level: true,
        flat_menu: false,
        pinned_actions: vec!["compress_doc".to_string(), "merge_pdfs".to_string()],
    };
    install_dolphin_service_with_menu_options(
        &enabled,
        &opts,
        Some("/usr/bin/konvert"),
        Some(temp_dir.clone()),
    )
    .unwrap();

    let pinned_single = fs::read_to_string(temp_dir.join("konvert_pinned_pdf.desktop")).unwrap();
    assert!(pinned_single.contains("01_compressDoc"));
    assert!(!pinned_single.contains("04_mergePDFs"));
    assert!(!pinned_single.contains("X-KDE-MinNumberOfUrls="));

    let pinned_multi =
        fs::read_to_string(temp_dir.join("konvert_pinned_pdf_multi.desktop")).unwrap();
    assert!(pinned_multi.contains("04_mergePDFs"));
    assert!(pinned_multi.contains("X-KDE-MinNumberOfUrls=2"));

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_dolphin_subtitles_and_usr_local_plugin_paths() {
    let subs = CATEGORIES.iter().find(|c| c.key == "subtitles").unwrap();
    assert!(!subs.mime_types.contains("text/x-ssa"));
    assert!(subs.mime_types.contains("application/x-subrip;"));
    assert!(subs.mime_types.contains("text/vtt;"));

    assert!(
        SYSTEM_DOLPHIN_PLUGIN_PATHS
            .iter()
            .any(|p| p.starts_with("/usr/local/lib/"))
    );
    assert!(
        SYSTEM_DOLPHIN_PLUGIN_PATHS
            .iter()
            .any(|p| p.starts_with("/usr/local/lib64/"))
    );
}

#[test]
fn test_rotate_flip_menu_group_and_default_actions() {
    assert_eq!(MenuGroup::RotateFlip.label(), "Rotate & Flip");
    assert_eq!(MenuGroup::RotateFlip.slug(), "rotate-flip");
    assert!(MenuGroup::ALL.contains(&MenuGroup::RotateFlip));

    let expected = ["rotate_90", "rotate_270", "rotate_180", "flip_h", "flip_v"];
    for id in expected {
        let act = find_action(id).unwrap_or_else(|| panic!("missing action {id}"));
        assert_eq!(
            act.group,
            MenuGroup::RotateFlip,
            "action {id} must belong to MenuGroup::RotateFlip"
        );
        assert!(
            act.default_enabled,
            "action {id} must be enabled by default"
        );
    }

    let actual: Vec<&str> = ALL_ACTIONS
        .iter()
        .filter(|a| a.group == MenuGroup::RotateFlip)
        .map(|a| a.id)
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn test_is_plugin_dir_in_qt_plugin_path_variants() {
    let target = Path::new("/home/alice/.local/lib/qt6/plugins");

    assert!(!is_plugin_dir_in_qt_plugin_path(target, ""));
    assert!(!is_plugin_dir_in_qt_plugin_path(target, ":::"));
    assert!(!is_plugin_dir_in_qt_plugin_path(
        target,
        "/usr/lib/qt6/plugins:/opt/qt6/plugins"
    ));
    assert!(!is_plugin_dir_in_qt_plugin_path(
        target,
        "/home/alice/.local/lib/qt6/plugins2"
    ));
    assert!(!is_plugin_dir_in_qt_plugin_path(
        target,
        "/home/alice/.local/lib/qt6/plugins/kf6"
    ));

    assert!(is_plugin_dir_in_qt_plugin_path(
        target,
        "/home/alice/.local/lib/qt6/plugins"
    ));
    assert!(is_plugin_dir_in_qt_plugin_path(
        target,
        "/home/alice/.local/lib/qt6/plugins/"
    ));
    assert!(is_plugin_dir_in_qt_plugin_path(
        target,
        "/home/alice/.local/lib/qt6/plugins///"
    ));
    assert!(is_plugin_dir_in_qt_plugin_path(
        target,
        "/usr/lib/qt6/plugins:/home/alice/.local/lib/qt6/plugins:/opt/qt6/plugins"
    ));
    assert!(is_plugin_dir_in_qt_plugin_path(
        target,
        ":/usr/lib/qt6/plugins::/home/alice/.local/lib/qt6/plugins/:"
    ));
}

#[test]
fn test_resolve_dolphin_native_plugin_path_priority_and_env_gate() {
    let base = std::env::temp_dir().join(format!(
        "konvert_test_dolphin_native_plugin_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&base);

    let sys_so = base.join("sys/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so");
    let user_root = base.join("user/.local/lib/qt6/plugins");
    let user_so = user_root.join("kf6/kfileitemaction/konvertfileitemaction.so");

    let sys_paths = [sys_so.as_path()];
    let user_candidates = vec![(user_root.clone(), user_so.clone())];

    // Neither plugin exists
    assert_eq!(
        resolve_dolphin_native_plugin_path(
            &sys_paths,
            &user_candidates,
            Some(&user_root.to_string_lossy()),
        ),
        None
    );

    // User plugin exists, but QT_PLUGIN_PATH is absent or does not include user_root
    fs::create_dir_all(user_so.parent().unwrap()).unwrap();
    fs::write(&user_so, b"fake-so").unwrap();
    assert_eq!(
        resolve_dolphin_native_plugin_path(&sys_paths, &user_candidates, None),
        None
    );
    assert_eq!(
        resolve_dolphin_native_plugin_path(
            &sys_paths,
            &user_candidates,
            Some("/usr/lib/qt6/plugins"),
        ),
        None
    );

    // User plugin active when QT_PLUGIN_PATH includes user_root (even with trailing slash)
    let qt_env = format!("/usr/lib/qt6/plugins:{}/", user_root.display());
    assert_eq!(
        resolve_dolphin_native_plugin_path(&sys_paths, &user_candidates, Some(&qt_env)),
        Some(user_so.clone())
    );

    // System plugin takes priority regardless of QT_PLUGIN_PATH
    fs::create_dir_all(sys_so.parent().unwrap()).unwrap();
    fs::write(&sys_so, b"fake-sys-so").unwrap();
    assert_eq!(
        resolve_dolphin_native_plugin_path(&sys_paths, &user_candidates, None),
        Some(sys_so.clone())
    );
    assert_eq!(
        resolve_dolphin_native_plugin_path(&sys_paths, &user_candidates, Some(&qt_env)),
        Some(sys_so)
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn test_remove_konvert_desktop_files_in_dir_preserves_other_menus() {
    let dir = std::env::temp_dir().join(format!(
        "konvert_test_dolphin_cleanup_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    fs::write(dir.join("konvert.desktop"), b"legacy").unwrap();
    fs::write(dir.join("konvert_photos.desktop"), b"photos").unwrap();
    fs::write(dir.join("konvert_mixed.desktop"), b"mixed").unwrap();
    fs::write(dir.join("ark_extract.desktop"), b"keep").unwrap();

    assert!(remove_konvert_desktop_files_in_dir(&dir));
    assert!(!dir.join("konvert.desktop").exists());
    assert!(!dir.join("konvert_photos.desktop").exists());
    assert!(!dir.join("konvert_mixed.desktop").exists());
    assert!(dir.join("ark_extract.desktop").exists());
    assert!(!remove_konvert_desktop_files_in_dir(&dir));

    let _ = fs::remove_dir_all(&dir);
}
