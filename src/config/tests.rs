use super::*;
use std::fs;
use std::path::PathBuf;

fn minimal_toml(extra_general: &str) -> String {
    format!(
        "[general]\nnotification_enabled = true\n{extra_general}\n\
         [context_menu]\nenabled_actions = []\n\
         [image]\nquality = 85\nlossless = false\n\
         [video]\ncrf = 23\npreset = \"medium\"\nlossless = false\n\
         [audio]\nbitrate = \"320k\"\n\
         [document]\npdf_dpi = 300\n"
    )
}

#[test]
fn test_config_parses_language_and_output_directory() {
    let raw = minimal_toml("language = \"de\"\noutput_directory = \"/tmp/out\"");
    let cfg: Config = toml::from_str(&raw).unwrap();
    assert_eq!(cfg.general.language.as_deref(), Some("de"));
    assert_eq!(cfg.general.output_directory.as_deref(), Some("/tmp/out"));
}

#[test]
fn test_default_actions_exist_in_registry() {
    let cfg = Config::default();
    let expected_len = crate::desktop::dolphin::ALL_ACTIONS
        .iter()
        .filter(|a| a.default_enabled)
        .count();
    assert_eq!(cfg.context_menu.enabled_actions.len(), expected_len);
    for id in &cfg.context_menu.enabled_actions {
        assert!(
            crate::desktop::dolphin::find_action(id).is_some(),
            "unregistered default action: {id}"
        );
    }
    assert!(
        cfg.context_menu
            .enabled_actions
            .contains(&"strip_metadata_video".to_string())
    );
    assert!(
        !cfg.context_menu
            .enabled_actions
            .contains(&"extract_frames".to_string())
    );
    assert!(
        !cfg.context_menu
            .enabled_actions
            .contains(&"to_bmp".to_string())
    );
}

#[test]
fn test_config_language_is_optional() {
    let cfg: Config = toml::from_str(&minimal_toml("")).unwrap();
    assert_eq!(cfg.general.language, None);
}

#[test]
fn test_config_video_hwaccel() {
    let def = Config::default();
    assert_eq!(def.video.hwaccel, "auto");

    let raw = minimal_toml("language = \"en\"");
    let cfg: Config = toml::from_str(&raw).unwrap();
    assert_eq!(cfg.video.hwaccel, "auto");

    let custom_toml = "[general]\nnotification_enabled = true\n\
         [context_menu]\nenabled_actions = []\n\
         [image]\nquality = 85\nlossless = false\n\
         [video]\ncrf = 23\npreset = \"medium\"\nlossless = false\nhwaccel = \"nvenc\"\n\
         [audio]\nbitrate = \"320k\"\n\
         [document]\npdf_dpi = 300\n";
    let cfg2: Config = toml::from_str(custom_toml).unwrap();
    assert_eq!(cfg2.video.hwaccel, "nvenc");
}

#[test]
fn test_config_profiles_builtins_and_custom() {
    let mut cfg = Config::default();
    let web_profile = cfg.get_profile("web").expect("web profile must exist");
    assert_eq!(web_profile.quality, Some(80));
    assert_eq!(web_profile.crf, Some(28));

    // Custom override or new profile
    cfg.profiles.insert(
        "custom_photo".into(),
        ProfileConfig {
            quality: Some(99),
            ..Default::default()
        },
    );
    let custom = cfg
        .get_profile("custom_photo")
        .expect("custom_photo must exist");
    assert_eq!(custom.quality, Some(99));
    assert!(cfg.get_profile("non_existent").is_none());
}

#[test]
fn test_config_roundtrip_preserves_profiles_and_extra_sections() {
    let raw = r#"
[general]
notification_enabled = true
language = "tr"

[context_menu]
enabled_actions = ["convert_webp", "convert_png"]

[image]
quality = 80
lossless = false

[video]
crf = 26
preset = "fast"
lossless = false
hwaccel = "vaapi"

[audio]
bitrate = "192k"

[document]
pdf_dpi = 150

[profiles.discord_preset]
quality = 70
bitrate = "96k"
lossless = false

[custom_external_section]
plugin_enabled = true
author = "custom"
"#;

    let mut cfg: Config = toml::from_str(raw).expect("TOML parse failed");
    // Verify loaded correctly
    assert_eq!(cfg.general.language.as_deref(), Some("tr"));
    assert!(cfg.profiles.contains_key("discord_preset"));
    assert_eq!(cfg.profiles["discord_preset"].quality, Some(70));
    assert!(cfg.extra.contains_key("custom_external_section"));

    // Mutate one standard field (e.g. user toggles notification in GUI)
    cfg.general.notification_enabled = false;
    cfg.image.quality = 92;

    // Serialize back
    let serialized = toml::to_string_pretty(&cfg).expect("Serialization failed");

    // Deserialize again
    let reloaded: Config = toml::from_str(&serialized).expect("Reload parse failed");
    assert!(!reloaded.general.notification_enabled);
    assert_eq!(reloaded.image.quality, 92);
    assert!(reloaded.profiles.contains_key("discord_preset"));
    assert_eq!(reloaded.profiles["discord_preset"].quality, Some(70));
    assert_eq!(
        reloaded.profiles["discord_preset"].bitrate.as_deref(),
        Some("96k")
    );
    assert!(reloaded.extra.contains_key("custom_external_section"));
}

#[test]
fn test_config_set_get_and_json_update() {
    let mut cfg = Config::default();

    // Test set_key_value and get_key_value
    cfg.set_key_value("image.quality", "95").unwrap();
    assert_eq!(cfg.get_key_value("image.quality"), Some("95".to_string()));
    assert_eq!(cfg.image.quality, 95);

    cfg.set_key_value("general.notification_enabled", "false")
        .unwrap();
    assert_eq!(
        cfg.get_key_value("general.notification_enabled"),
        Some("false".to_string())
    );
    assert!(!cfg.general.notification_enabled);

    cfg.set_key_value("video.hwaccel", "nvenc").unwrap();
    assert_eq!(
        cfg.get_key_value("video.hwaccel"),
        Some("nvenc".to_string())
    );
    assert_eq!(cfg.video.hwaccel, "nvenc");

    assert!(cfg.set_key_value("image.quality", "150").is_err());
    assert!(cfg.set_key_value("unknown.key", "val").is_err());

    // Test update_from_json
    let json_update = r#"{
        "image": { "quality": 88, "lossless": true },
        "video": { "crf": 18, "preset": "slow", "hwaccel": "vaapi" },
        "context_menu": { "enabled_actions": ["convert_webp", "convert_avif"] }
    }"#;

    cfg.update_from_json(json_update).unwrap();
    assert_eq!(cfg.image.quality, 88);
    assert!(cfg.image.lossless);
    assert_eq!(cfg.video.crf, 18);
    assert_eq!(cfg.video.preset, "slow");
    assert_eq!(cfg.video.hwaccel, "vaapi");
    assert_eq!(
        cfg.context_menu.enabled_actions,
        vec!["convert_webp", "convert_avif"]
    );
}

#[test]
fn test_config_json_null_clears_optional_fields_and_rejects_invalid_values() {
    let mut cfg = Config::default();
    cfg.general.output_directory = Some("/tmp/out".to_string());
    cfg.general.language = Some("tr".to_string());

    // Null resets both fields without wiping sibling keys
    cfg.update_from_json(r#"{"general": {"output_directory": null, "language": null}}"#)
        .unwrap();
    assert_eq!(cfg.general.output_directory, None);
    assert_eq!(cfg.general.language, None);

    // Omitting them does not alter newly set values
    cfg.general.output_directory = Some("/tmp/keep".to_string());
    cfg.update_from_json(r#"{"general": {"notification_enabled": false}}"#)
        .unwrap();
    assert_eq!(cfg.general.output_directory.as_deref(), Some("/tmp/keep"));

    // Invalid values fail atomically without partial mutation
    let prev_q = cfg.image.quality;
    assert!(
        cfg.update_from_json(r#"{"image": {"quality": 0}, "video": {"crf": 99}}"#)
            .is_err()
    );
    assert_eq!(cfg.image.quality, prev_q);
    assert!(cfg.set_key_value("video.preset", "invalid_preset").is_err());
    assert!(cfg.set_key_value("video.hwaccel", "vulkan").is_err());
    assert!(cfg.set_key_value("audio.bitrate", "0k").is_err());
}

#[test]
fn test_config_partial_toml_and_top_level_scalar_extra_roundtrip() {
    let partial = r#"
z_scalar = 42
alpha_flag = true

[image]
quality = 77
"#;
    let cfg: Config = toml::from_str(partial).expect("Partial TOML must parse");
    assert_eq!(cfg.image.quality, 77);
    assert_eq!(cfg.video.preset, "medium");
    assert_eq!(cfg.document.pdf_dpi, 300);
    assert_eq!(cfg.extra.get("z_scalar"), Some(&toml::Value::Integer(42)));

    let serialized = cfg
        .to_toml_string()
        .expect("Top-level scalar extra must serialize before tables");
    let reloaded: Config = toml::from_str(&serialized).expect("Roundtrip parse failed");
    assert_eq!(reloaded.image.quality, 77);
    assert_eq!(
        reloaded.extra.get("z_scalar"),
        Some(&toml::Value::Integer(42))
    );
    assert_eq!(
        reloaded.extra.get("alpha_flag"),
        Some(&toml::Value::Boolean(true))
    );
}

#[test]
fn test_validate_custom_profile_rejects_invalid_and_accepts_valid() {
    let valid_profile = ProfileConfig {
        quality: Some(88),
        crf: None,
        preset: None,
        bitrate: None,
        dpi: None,
        lossless: None,
    };
    assert!(validate_custom_profile("", &valid_profile).is_err());
    assert!(validate_custom_profile("   ", &valid_profile).is_err());
    assert!(validate_custom_profile("bad/name", &valid_profile).is_err());
    assert!(validate_custom_profile("has space", &valid_profile).is_err());
    assert!(validate_custom_profile(&"a".repeat(65), &valid_profile).is_err());

    for builtin in ["web", "balanced", "archive", "lossless", "WEB", "Balanced"] {
        assert!(validate_custom_profile(builtin, &valid_profile).is_err());
    }

    let empty_profile = ProfileConfig::default();
    assert!(validate_custom_profile("my_profile", &empty_profile).is_err());

    assert_eq!(
        validate_custom_profile("  social-hq_1  ", &valid_profile).unwrap(),
        "social-hq_1"
    );
}

#[test]
fn test_config_regression_profile_preservation_under_json_update() {
    let raw_initial_toml = r#"
[general]
notification_enabled = true
language = "tr"

[context_menu]
enabled_actions = ["convert_webp", "convert_png"]

[image]
quality = 85
lossless = false

[video]
crf = 23
preset = "medium"
lossless = false
hwaccel = "auto"

[audio]
bitrate = "320k"

[document]
pdf_dpi = 300

[profiles.discord_preset]
quality = 70
bitrate = "96k"
lossless = false

[profiles.web_opt_extreme]
quality = 65
crf = 30
preset = "veryfast"
lossless = false

[custom_thirdparty_section]
feature_flag = true
version = 2
"#;

    let mut config: Config =
        toml::from_str(raw_initial_toml).expect("Failed to deserialize initial configuration");

    assert!(config.profiles.contains_key("discord_preset"));
    assert!(config.profiles.contains_key("web_opt_extreme"));
    assert!(config.extra.contains_key("custom_thirdparty_section"));

    let gui_save_payload = r#"{
        "general": {
            "notification_enabled": false,
            "language": "en"
        },
        "image": {
            "quality": 95,
            "lossless": true
        },
        "video": {
            "crf": 18,
            "preset": "slow",
            "lossless": false,
            "hwaccel": "nvenc"
        },
        "context_menu": {
            "enabled_actions": ["convert_avif", "convert_jxl"]
        }
    }"#;

    config
        .update_from_json(gui_save_payload)
        .expect("Failed to apply GUI update payload");

    let serialized_toml =
        toml::to_string_pretty(&config).expect("Failed to serialize updated configuration");

    let reloaded: Config =
        toml::from_str(&serialized_toml).expect("Failed to parse serialized TOML");

    assert!(!reloaded.general.notification_enabled);
    assert_eq!(reloaded.general.language.as_deref(), Some("en"));
    assert_eq!(reloaded.image.quality, 95);
    assert!(reloaded.image.lossless);
    assert_eq!(reloaded.video.crf, 18);
    assert_eq!(reloaded.video.preset, "slow");
    assert_eq!(reloaded.video.hwaccel, "nvenc");
    assert_eq!(
        reloaded.context_menu.enabled_actions,
        vec!["convert_avif", "convert_jxl"]
    );

    assert!(
        reloaded.profiles.contains_key("discord_preset"),
        "REGRESSION: discord_preset was deleted!"
    );
    assert_eq!(reloaded.profiles["discord_preset"].quality, Some(70));
    assert_eq!(
        reloaded.profiles["discord_preset"].bitrate.as_deref(),
        Some("96k")
    );

    assert!(
        reloaded.profiles.contains_key("web_opt_extreme"),
        "REGRESSION: web_opt_extreme was deleted!"
    );
    assert_eq!(reloaded.profiles["web_opt_extreme"].quality, Some(65));
    assert_eq!(reloaded.profiles["web_opt_extreme"].crf, Some(30));

    assert!(
        reloaded.extra.contains_key("custom_thirdparty_section"),
        "REGRESSION: custom_thirdparty_section was deleted!"
    );
}

#[test]
fn test_config_regression_cli_set_preserves_profiles() {
    let raw_initial_toml = r#"
[general]
notification_enabled = true

[context_menu]
enabled_actions = []

[image]
quality = 85
lossless = false

[video]
crf = 23
preset = "medium"
lossless = false

[audio]
bitrate = "320k"

[document]
pdf_dpi = 300

[profiles.my_saved_preset]
quality = 45
lossless = true
"#;

    let mut config: Config = toml::from_str(raw_initial_toml).unwrap();
    assert!(config.profiles.contains_key("my_saved_preset"));

    config.set_key_value("image.quality", "50").unwrap();
    config.set_key_value("video.hwaccel", "vaapi").unwrap();

    let serialized = toml::to_string_pretty(&config).unwrap();
    let reloaded: Config = toml::from_str(&serialized).unwrap();

    assert_eq!(reloaded.image.quality, 50);
    assert_eq!(reloaded.video.hwaccel, "vaapi");
    assert!(
        reloaded.profiles.contains_key("my_saved_preset"),
        "REGRESSION: CLI set deleted my_saved_preset!"
    );
    assert_eq!(reloaded.profiles["my_saved_preset"].quality, Some(45));
}

#[test]
fn test_config_v060_fields_defaults_set_get_and_json_update() {
    let cfg = Config::default();
    assert!(cfg.general.skip_if_larger);
    assert!(cfg.context_menu.dolphin_top_level);
    assert!(!cfg.context_menu.dolphin_flat_menu);
    assert!(cfg.context_menu.pinned_actions.is_empty());

    // Legacy TOML omitting new fields must retain defaults (including dolphin_top_level = true)
    let parsed: Config = toml::from_str(&minimal_toml("")).unwrap();
    assert!(parsed.general.skip_if_larger);
    assert!(parsed.context_menu.dolphin_top_level);
    assert!(!parsed.context_menu.dolphin_flat_menu);
    assert!(parsed.context_menu.pinned_actions.is_empty());

    let mut mut_cfg = Config::default();
    mut_cfg
        .set_key_value("general.skip_if_larger", "true")
        .unwrap();
    mut_cfg
        .set_key_value("context_menu.dolphin_top_level", "false")
        .unwrap();
    mut_cfg
        .set_key_value("context_menu.dolphin_flat_menu", "true")
        .unwrap();
    mut_cfg
        .set_key_value("context_menu.pinned_actions", "compress_photo, to_webp")
        .unwrap();

    assert_eq!(
        mut_cfg.get_key_value("general.skip_if_larger").as_deref(),
        Some("true")
    );
    assert_eq!(
        mut_cfg
            .get_key_value("context_menu.dolphin_top_level")
            .as_deref(),
        Some("false")
    );
    assert_eq!(
        mut_cfg
            .get_key_value("context_menu.dolphin_flat_menu")
            .as_deref(),
        Some("true")
    );
    assert_eq!(
        mut_cfg
            .get_key_value("context_menu.pinned_actions")
            .as_deref(),
        Some("compress_photo,to_webp")
    );

    let payload = r#"{
        "general": { "skip_if_larger": false },
        "context_menu": {
            "dolphin_top_level": true,
            "dolphin_flat_menu": false,
            "pinned_actions": ["to_avif"]
        }
    }"#;
    mut_cfg.update_from_json(payload).unwrap();
    assert!(!mut_cfg.general.skip_if_larger);
    assert!(mut_cfg.context_menu.dolphin_top_level);
    assert!(!mut_cfg.context_menu.dolphin_flat_menu);
    assert_eq!(mut_cfg.context_menu.pinned_actions, vec!["to_avif"]);
}

fn unique_config_test_dir(tag: &str) -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CNT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "konvert_cfg_test_{}_{}_{}",
        tag,
        std::process::id(),
        CNT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn test_pinned_and_enabled_actions_migration_and_dedup_preserves_order() {
    let dir = unique_config_test_dir("migrate_dedup");
    let cfg_path = dir.join("config.toml");
    let raw = r#"
[context_menu]
enabled_actions = [
"to_webp",
"discord_8mb_video",
"to_mp4",
"discord_20mb_video",
"discord_8mb_photo",
"to_webp",
"discord_20mb_photo"
]
pinned_actions = [
"discord_8mb_photo",
"to_avif",
"discord_8mb_video",
"discord_20mb_photo",
"to_avif",
"discord_20mb_video"
]
"#;
    fs::write(&cfg_path, raw).unwrap();

    let loaded = Config::load_from_path(&cfg_path);
    assert_eq!(
        loaded.context_menu.enabled_actions,
        vec!["to_webp", "discord_video", "to_mp4", "discord_photo"]
    );
    assert_eq!(
        loaded.context_menu.pinned_actions,
        vec!["discord_photo", "to_avif", "discord_video"]
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_corrupt_config_backup_and_recovery_uses_lock() {
    let dir = unique_config_test_dir("corrupt_lock");
    let cfg_path = dir.join("config.toml");
    let bak_path = dir.join("config.toml.bak");
    let lock_path = dir.join("config.toml.lock");
    let corrupt_payload = "[[[ broken toml ===";
    fs::write(&cfg_path, corrupt_payload).unwrap();

    // Read-only load leaves corrupt file untouched and does not create backup.
    let ro = Config::load_readonly_from_path(&cfg_path);
    assert_eq!(ro.general.naming_mode, "replace");
    assert!(!bak_path.exists());
    assert_eq!(fs::read_to_string(&cfg_path).unwrap(), corrupt_payload);

    // Writable load backs up corrupt file under config.toml.lock and writes clean defaults.
    let recovered = Config::load_from_path(&cfg_path);
    assert_eq!(recovered.general.naming_mode, "replace");
    assert!(bak_path.exists());
    assert_eq!(fs::read_to_string(&bak_path).unwrap(), corrupt_payload);
    assert!(lock_path.exists());
    let valid_again: Config = toml::from_str(&fs::read_to_string(&cfg_path).unwrap()).unwrap();
    assert_eq!(valid_again.image.quality, 85);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_bitrate_and_pdf_dpi_validation_parity() {
    for valid_b in ["128k", "320K", "1.5m", "10m", "1024k"] {
        assert!(
            validate_bitrate(valid_b).is_ok(),
            "expected valid bitrate {valid_b}"
        );
        let mut cfg = Config::default();
        assert!(cfg.set_key_value("audio.bitrate", valid_b).is_ok());
    }
    for invalid_b in ["", "192", "0k", "-5k", "20m", "1025k", "nan"] {
        assert!(
            validate_bitrate(invalid_b).is_err(),
            "expected invalid bitrate {invalid_b}"
        );
        let mut cfg = Config::default();
        assert!(cfg.set_key_value("audio.bitrate", invalid_b).is_err());
    }

    for valid_dpi in [36, 150, 300, 600, 1200] {
        assert_eq!(validate_pdf_dpi(valid_dpi).unwrap(), valid_dpi);
        let mut cfg = Config::default();
        assert!(
            cfg.set_key_value("document.pdf_dpi", &valid_dpi.to_string())
                .is_ok()
        );
    }
    for invalid_dpi in [0, 1, 35, 1201, 2400] {
        assert!(
            validate_pdf_dpi(invalid_dpi).is_err(),
            "expected invalid dpi {invalid_dpi}"
        );
        let mut cfg = Config::default();
        assert!(
            cfg.set_key_value("document.pdf_dpi", &invalid_dpi.to_string())
                .is_err()
        );
    }
}

#[test]
fn test_config_v070_fields_defaults_validation_and_roundtrip() {
    let def = Config::default();
    assert_eq!(def.general.discord_target_size, "10MB");
    assert!(!def.general.auto_strip_metadata);
    assert_eq!(def.general.larger_convert_policy, "ask");

    // Partial TOML omitting v0.7.0 fields retains defaults
    let parsed: Config = toml::from_str(&minimal_toml("")).unwrap();
    assert_eq!(parsed.general.discord_target_size, "10MB");
    assert!(!parsed.general.auto_strip_metadata);
    assert_eq!(parsed.general.larger_convert_policy, "ask");

    let mut cfg = Config::default();
    cfg.set_key_value("general.discord_target_size", "25MB")
        .unwrap();
    cfg.set_key_value("general.auto_strip_metadata", "true")
        .unwrap();
    cfg.set_key_value("general.larger_convert_policy", "SKIP")
        .unwrap();

    assert_eq!(
        cfg.get_key_value("general.discord_target_size").as_deref(),
        Some("25MB")
    );
    assert_eq!(
        cfg.get_key_value("general.auto_strip_metadata").as_deref(),
        Some("true")
    );
    assert_eq!(
        cfg.get_key_value("general.larger_convert_policy")
            .as_deref(),
        Some("skip")
    );

    // Invalid values rejected cleanly
    assert!(
        cfg.set_key_value("general.discord_target_size", "0mb")
            .is_err()
    );
    assert!(
        cfg.set_key_value("general.discord_target_size", "invalid")
            .is_err()
    );
    assert!(
        cfg.set_key_value("general.auto_strip_metadata", "maybe")
            .is_err()
    );
    assert!(
        cfg.set_key_value("general.larger_convert_policy", "delete")
            .is_err()
    );

    // JSON update support
    let payload = r#"{
        "general": {
            "discord_target_size": "50MB",
            "auto_strip_metadata": false,
            "larger_convert_policy": "keep"
        }
    }"#;
    cfg.update_from_json(payload).unwrap();
    assert_eq!(cfg.general.discord_target_size, "50MB");
    assert!(!cfg.general.auto_strip_metadata);
    assert_eq!(cfg.general.larger_convert_policy, "keep");

    // TOML roundtrip preserves v0.7.0 fields
    cfg.general.auto_strip_metadata = true;
    let toml_str = toml::to_string_pretty(&cfg).unwrap();
    let reloaded: Config = toml::from_str(&toml_str).unwrap();
    assert_eq!(reloaded.general.discord_target_size, "50MB");
    assert!(reloaded.general.auto_strip_metadata);
    assert_eq!(reloaded.general.larger_convert_policy, "keep");
}

#[test]
fn test_save_to_path_preserves_comments_ordering_and_clears_removed_options() {
    let dir = std::env::temp_dir().join(format!("konvert_cfg_comments_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let cfg_path = dir.join("config.toml");

    let initial = r#"# User top-level comment
[custom_user_section]
note = "keep me untouched"

# General settings header comment
[general]
notification_enabled = true # inline user note
language = "tr"
output_directory = "/tmp/old-out"

[image]
# Preferred quality for photos
quality = 85
lossless = false

[profiles.cinema]
# Cinema preset comment
crf = 16
preset = "slow"
"#;
    fs::write(&cfg_path, initial).unwrap();

    let mut cfg = Config::load_from_path(&cfg_path);
    cfg.image.quality = 92;
    cfg.general.language = None;
    cfg.general.output_directory = None;
    cfg.profiles.insert(
        "fastweb".to_string(),
        ProfileConfig {
            quality: Some(78),
            ..Default::default()
        },
    );
    cfg.save_to_path(&cfg_path).unwrap();

    let saved = fs::read_to_string(&cfg_path).unwrap();
    assert!(saved.contains("# User top-level comment"));
    assert!(saved.contains("# General settings header comment"));
    assert!(saved.contains("# inline user note"));
    assert!(saved.contains("# Preferred quality for photos"));
    assert!(saved.contains("# Cinema preset comment"));
    assert!(saved.contains("[custom_user_section]"));
    assert!(saved.contains("note = \"keep me untouched\""));
    assert!(!saved.contains("output_directory"));
    assert!(!saved.contains("language = \"tr\""));
    assert!(
        saved.find("[custom_user_section]").unwrap() < saved.find("[general]").unwrap(),
        "custom section order must be preserved"
    );

    let reloaded = Config::load_readonly_from_path(&cfg_path);
    assert_eq!(reloaded.image.quality, 92);
    assert_eq!(reloaded.general.language, None);
    assert_eq!(reloaded.general.output_directory, None);
    assert_eq!(reloaded.profiles["cinema"].crf, Some(16));
    assert_eq!(reloaded.profiles["fastweb"].quality, Some(78));

    let _ = fs::remove_dir_all(&dir);
}
