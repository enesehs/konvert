use std::fs::{self, File};
use std::io::Write;
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use image::{DynamicImage, GenericImageView, ImageFormat};

use crate::config::Config;
use crate::converter::{
    self, ConvertOptions, ConvertOutcome, NamingMode, SkipReason, convert_batch_with_progress,
    convert_single_outcome_with_progress,
};
use crate::desktop::nautilus;
use crate::notification::Notifier;
use crate::watch;

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(tag: &str) -> Self {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = chrono::Local::now().timestamp_nanos_opt().unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "konvert_v061_qa_{}_{}_{}_{}",
            tag,
            std::process::id(),
            nanos,
            id
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create isolated test temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct IsolatedXdg {
    home: PathBuf,
    config: PathBuf,
    data: PathBuf,
    cache: PathBuf,
    runtime: PathBuf,
    work: PathBuf,
}

impl IsolatedXdg {
    fn create(root: &Path) -> Self {
        let home = root.join("home");
        let config = root.join("config");
        let data = root.join("data");
        let cache = root.join("cache");
        let runtime = root.join("runtime");
        let work = root.join("work");
        for d in [&home, &config, &data, &cache, &runtime, &work] {
            fs::create_dir_all(d).expect("create isolated XDG dir");
        }
        let mut perms = fs::metadata(&runtime).unwrap().permissions();
        perms.set_mode(0o700);
        let _ = fs::set_permissions(&runtime, perms);
        Self {
            home,
            config,
            data,
            cache,
            runtime,
            work,
        }
    }

    fn apply(&self, cmd: &mut Command) {
        cmd.env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", &self.config)
            .env("XDG_DATA_HOME", &self.data)
            .env("XDG_CACHE_HOME", &self.cache)
            .env("XDG_RUNTIME_DIR", &self.runtime)
            .env_remove("DBUS_SESSION_BUS_ADDRESS");
    }
}

fn find_konvert_binary() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let target_dir = exe.parent()?.parent()?;
    [
        target_dir.join("konvert"),
        target_dir
            .parent()
            .map(|p| p.join("release").join("konvert"))
            .unwrap_or_default(),
        target_dir
            .parent()
            .map(|p| p.join("debug").join("konvert"))
            .unwrap_or_default(),
    ]
    .into_iter()
    .find(|cand| cand.is_file())
}

fn run_isolated_child_test(test_suffix: &str, root: &Path, xdg: &IsolatedXdg) {
    let exe = std::env::current_exe().expect("resolve current_exe");
    let full_name = format!("v061_regressions::{}", test_suffix);
    let mut cmd = Command::new(exe);
    cmd.env("KONVERT_V061_CHILD", "1")
        .env("KONVERT_V061_ROOT", root)
        .args(["--exact", &full_name, "--nocapture"]);
    xdg.apply(&mut cmd);
    let out = cmd.output().expect("spawn isolated child test");
    assert!(
        out.status.success(),
        "isolated child test '{}' failed (status={:?})\nstdout:\n{}\nstderr:\n{}",
        full_name,
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn base_options(target: &str) -> ConvertOptions {
    ConvertOptions {
        target: target.to_string(),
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
    }
}

fn write_solid_image(path: &Path, w: u32, h: u32, fmt: ImageFormat) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut img = image::RgbImage::new(w, h);
    for (x, y, px) in img.enumerate_pixels_mut() {
        *px = image::Rgb([
            ((x * 13 + y * 5) % 256) as u8,
            ((x * 7 + y * 19) % 256) as u8,
            ((x * 23 + y * 11) % 256) as u8,
        ]);
    }
    DynamicImage::ImageRgb8(img)
        .save_with_format(path, fmt)
        .expect("write test image");
}

fn write_noisy_low_q_jpg(path: &Path, w: u32, h: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut img = image::RgbImage::new(w, h);
    let mut state: u32 = 0x9E37_79B9;
    for (_, _, px) in img.enumerate_pixels_mut() {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        let r = (state >> 24) as u8;
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        let g = (state >> 24) as u8;
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        let b = (state >> 24) as u8;
        *px = image::Rgb([r, g, b]);
    }
    let mut file = File::create(path).expect("create noisy jpg");
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 1);
    enc.encode_image(&img).expect("encode noisy jpg");
}

fn write_compressible_png(path: &Path, w: u32, h: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut img = image::RgbImage::new(w, h);
    let mut state: u32 = 0x1234_5678;
    for (x, y, px) in img.enumerate_pixels_mut() {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        let j = ((state >> 24) as i16 % 48) - 24;
        let r = (((x * 255) / w.max(1)) as i16 + j).clamp(0, 255) as u8;
        let g = (((y * 255) / h.max(1)) as i16 + j).clamp(0, 255) as u8;
        let b = ((((x + y) * 128) / (w + h).max(1)) as i16 + 64 + j).clamp(0, 255) as u8;
        *px = image::Rgb([r, g, b]);
    }
    DynamicImage::ImageRgb8(img)
        .save_with_format(path, ImageFormat::Png)
        .expect("save compressible png");
}

fn write_animated_gif(path: &Path, w: u32, h: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let file = File::create(path).expect("create gif");
    let mut enc = image::codecs::gif::GifEncoder::new(file);
    for color in [[220u8, 40, 40, 255], [40, 80, 220, 255]] {
        let mut rgba = image::RgbaImage::from_pixel(w, h, image::Rgba(color));
        rgba.put_pixel(0, 0, image::Rgba([0, 255, 0, 255]));
        enc.encode_frame(image::Frame::new(rgba))
            .expect("encode gif frame");
    }
}

fn count_trash_files(xdg: &IsolatedXdg) -> Vec<PathBuf> {
    let files_dir = xdg.data.join("Trash").join("files");
    if !files_dir.is_dir() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(files_dir) {
        for e in entries.flatten() {
            out.push(e.path());
        }
    }
    out.sort();
    out
}

#[test]
fn v061_sec_fake_extm3u_ssrf_and_local_file_blocked() {
    if !crate::deps::command_exists("ffmpeg") || !crate::deps::command_exists("ffprobe") {
        return;
    }
    let guard = TempDirGuard::new("ssrf");
    let xdg = IsolatedXdg::create(guard.path());

    // Bind a real local TCP listener to prove FFmpeg/ffprobe never touches http://127.0.0.1:<port>.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind local tcp listener");
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();

    let hit = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    let hit_bg = Arc::clone(&hit);
    let stop_bg = Arc::clone(&stop);
    let handle = std::thread::spawn(move || {
        while !stop_bg.load(Ordering::Acquire) {
            if let Ok((mut stream, _)) = listener.accept() {
                hit_bg.store(true, Ordering::Release);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    });

    let ssrf_http = xdg.work.join("ssrf_http.mp4");
    fs::write(
        &ssrf_http,
        format!(
            "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\nhttp://127.0.0.1:{}/ssrf.ts\n#EXT-X-ENDLIST\n",
            port
        ),
    )
    .unwrap();

    let ssrf_file = xdg.work.join("ssrf_file.mp4");
    fs::write(
        &ssrf_file,
        "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\nfile:///etc/passwd\n#EXT-X-ENDLIST\n",
    )
    .unwrap();

    for bad in [&ssrf_http, &ssrf_file] {
        assert!(
            converter::video::get_video_duration(bad).is_err(),
            "ffprobe duration must fail safely for {}",
            bad.display()
        );
        for target in ["mkv", "mp3", "frames", "strip-metadata"] {
            let mut opts = base_options(target);
            opts.custom_output_dir = Some(xdg.work.clone());
            let res = convert_single_outcome_with_progress(bad, &opts, |_, _| {});
            assert!(
                res.is_err(),
                "target '{}' must reject fake EXTM3U {}",
                target,
                bad.display()
            );
        }
    }

    if let Some(bin) = find_konvert_binary() {
        for bad in [&ssrf_http, &ssrf_file] {
            let mut cmd = Command::new(&bin);
            xdg.apply(&mut cmd);
            cmd.args(["-t", "mkv", "--no-notify", "--"]).arg(bad);
            let out = cmd.output().expect("run konvert on fake mp4");
            assert!(
                !out.status.success(),
                "konvert CLI must fail on fake EXTM3U {}",
                bad.display()
            );
        }
    }

    assert!(!xdg.work.join("ssrf_http.mkv").exists());
    assert!(!xdg.work.join("ssrf_file.mkv").exists());
    assert!(!xdg.work.join("ssrf_http.mp3").exists());
    assert!(!xdg.work.join("ssrf_file.mp3").exists());
    assert!(!xdg.work.join("ssrf_http_clean.mp4").exists());
    assert!(!xdg.work.join("ssrf_file_clean.mp4").exists());

    stop.store(true, Ordering::Release);
    let _ = handle.join();
    assert!(
        !hit.load(Ordering::Acquire),
        "FFmpeg/ffprobe must NEVER connect to http://127.0.0.1 from a fake .mp4 EXTM3U playlist"
    );
}

#[test]
fn v061_sec_special_filenames_and_percent_dir_cli_safety() {
    if std::env::var_os("KONVERT_V061_CHILD").is_none() {
        let guard = TempDirGuard::new("special_paths");
        let xdg = IsolatedXdg::create(guard.path());
        run_isolated_child_test(
            "v061_sec_special_filenames_and_percent_dir_cli_safety",
            guard.path(),
            &xdg,
        );
        return;
    }

    let root = PathBuf::from(std::env::var_os("KONVERT_V061_ROOT").expect("root env"));
    let work = root.join("work");
    let pct_dir = work.join("50% off");
    fs::create_dir_all(&pct_dir).unwrap();

    let special_images = ["-out.png", "out:2026.png", "photo [1].jpg", "scan?.png"];
    for name in special_images {
        let fmt = if name.ends_with(".jpg") {
            ImageFormat::Jpeg
        } else {
            ImageFormat::Png
        };
        write_solid_image(&pct_dir.join(name), 24, 16, fmt);
    }
    // Decoy file to catch unescaped '?' globbing on `scan?.png` in ImageMagick.
    write_solid_image(&pct_dir.join("scan1.png"), 40, 40, ImageFormat::Png);

    // Test relative paths from inside `50% off/` (hardest CLI injection/globbing/protocol case).
    std::env::set_current_dir(&pct_dir).unwrap();

    for name in special_images {
        let rel = Path::new(name);
        let rot = convert_single_outcome_with_progress(rel, &base_options("rotate-90"), |_, _| {})
            .expect("rotate-90 on special filename");
        let rot_path = match rot {
            ConvertOutcome::Converted(p) => p,
            other => panic!("expected Converted for rotate-90 {name}, got {other:?}"),
        };
        assert!(rot_path.is_file(), "missing rotated output for {name}");
        assert_eq!(
            image::open(&rot_path).unwrap().dimensions(),
            (16, 24),
            "rotated dims mismatch for {name} (decoy scan1.png must not glob-match)"
        );

        let webp = convert_single_outcome_with_progress(rel, &base_options("webp"), |_, _| {})
            .expect("webp on special filename");
        let webp_path = match webp {
            ConvertOutcome::Converted(p) => p,
            other => panic!("expected Converted for webp {name}, got {other:?}"),
        };
        assert!(webp_path.is_file());
        assert_eq!(image::open(&webp_path).unwrap().dimensions(), (24, 16));

        let svg = convert_single_outcome_with_progress(rel, &base_options("svg"), |_, _| {})
            .expect("svg via ImageMagick/embed on special filename");
        let svg_path = match svg {
            ConvertOutcome::Converted(p) => p,
            other => panic!("expected Converted for svg {name}, got {other:?}"),
        };
        assert!(svg_path.is_file() && fs::metadata(&svg_path).unwrap().len() > 0);
    }

    // Ghostscript: image->pdf, merge_images_to_pdf, and compress_pdf_with_options inside `50% off/`
    if crate::deps::command_exists("gs") {
        let mut pdfs = Vec::new();
        for name in special_images {
            let pdf_out = convert_single_outcome_with_progress(
                Path::new(name),
                &base_options("pdf"),
                |_, _| {},
            )
            .expect("image to pdf in 50% off");
            let p = match pdf_out {
                ConvertOutcome::Converted(p) => p,
                other => panic!("expected pdf Converted for {name}, got {other:?}"),
            };
            assert!(fs::read(&p).unwrap().starts_with(b"%PDF-"));
            pdfs.push(p);
        }
        let merged = converter::merge_images_to_pdf(&pdfs, None)
            .expect("merge_images_to_pdf inside 50% off with special names");
        assert!(merged.is_file());
        assert!(fs::read(&merged).unwrap().starts_with(b"%PDF-"));

        // Ghostscript compress on `-out.pdf` and `out:2026.pdf` inside `50% off/`
        for pdf in &pdfs[..2] {
            let res = converter::document::compress_pdf_with_options(pdf, None, false)
                .expect("compress pdf with special filename inside 50% off");
            assert!(res.is_file() && fs::read(&res).unwrap().starts_with(b"%PDF-"));
        }
    }

    // FFmpeg: video and audio inside `50% off/` with `-out.*`, `out:2026.*`, `photo [1].*`
    if crate::deps::command_exists("ffmpeg") && crate::deps::command_exists("ffprobe") {
        let base_mp4 = pct_dir.join("seed_clip.mp4");
        let synth_vid = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=duration=1.2:size=64x64:rate=10",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&base_mp4)
            .output()
            .unwrap();
        assert!(synth_vid.status.success(), "synthesize seed mp4");

        for name in ["-out.mp4", "out:2026.mp4", "photo [1].mp4"] {
            fs::copy(&base_mp4, pct_dir.join(name)).unwrap();
            let mkv = convert_single_outcome_with_progress(
                Path::new(name),
                &base_options("mkv"),
                |_, _| {},
            )
            .expect("ffmpeg convert special mp4 -> mkv");
            let mkv_path = match mkv {
                ConvertOutcome::Converted(p) => p,
                other => panic!("expected mkv Converted for {name}, got {other:?}"),
            };
            assert!(mkv_path.is_file() && fs::metadata(&mkv_path).unwrap().len() > 0);
        }

        let frames = convert_single_outcome_with_progress(
            Path::new("-out.mp4"),
            &base_options("frames"),
            |_, _| {},
        )
        .expect("extract frames inside 50% off dir");
        let frames_dir = match frames {
            ConvertOutcome::Converted(p) => p,
            other => panic!("expected frames dir, got {other:?}"),
        };
        assert!(frames_dir.is_dir());
        assert!(
            fs::read_dir(&frames_dir).unwrap().flatten().any(|e| e
                .path()
                .extension()
                .and_then(|s| s.to_str())
                == Some("png")),
            "expected extracted PNG frames inside 50% off"
        );

        let base_mp3 = pct_dir.join("seed_audio.mp3");
        let synth_aud = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.4",
                "-c:a",
                "libmp3lame",
                "-b:a",
                "128k",
            ])
            .arg(&base_mp3)
            .output()
            .unwrap();
        if synth_aud.status.success() {
            for name in ["-out.mp3", "out:2026.mp3"] {
                fs::copy(&base_mp3, pct_dir.join(name)).unwrap();
                let wav = convert_single_outcome_with_progress(
                    Path::new(name),
                    &base_options("wav"),
                    |_, _| {},
                )
                .expect("ffmpeg convert special mp3 -> wav");
                let wav_path = match wav {
                    ConvertOutcome::Converted(p) => p,
                    other => panic!("expected wav Converted for {name}, got {other:?}"),
                };
                assert!(fs::read(&wav_path).unwrap().starts_with(b"RIFF"));
            }
        }
    }
}

#[test]
fn v061_sec_nautilus_fallback_scripts_separator_and_execution() {
    let guard = TempDirGuard::new("nautilus_fallback");
    let xdg = IsolatedXdg::create(guard.path());
    let scripts_dir = guard.path().join("nautilus_scripts");

    let real_bin = find_konvert_binary();
    let exec_cmd = if let Some(ref bin) = real_bin {
        bin.to_string_lossy().into_owned()
    } else {
        // Fallback shim script in isolated temp dir if binary wasn't pre-built during bare `cargo test`
        let shim = guard.path().join("konvert_shim.sh");
        let log = guard.path().join("shim_args.txt");
        fs::write(
            &shim,
            format!(
                "#!/usr/bin/env bash\nprintf '%s\\n' \"$@\" > \"{}\"\nfor a in \"$@\"; do\n  if [[ \"$a\" == *.png ]]; then\n    printf 'RIFF....WEBP' > \"${{a%.png}}.webp\"\n  fi\ndone\n",
                log.display()
            ),
        )
        .unwrap();
        let mut perms = fs::metadata(&shim).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&shim, perms).unwrap();
        shim.to_string_lossy().into_owned()
    };

    let actions = vec![
        "to_webp".to_string(),
        "to_png".to_string(),
        "compress_photo".to_string(),
    ];
    nautilus::install_nautilus_scripts_to_dir(&scripts_dir, &actions, Some(&exec_cmd)).unwrap();

    let webp_script_path = scripts_dir.join("Convert").join("Convert to WebP");
    let compress_script_path = scripts_dir.join("Compress").join("Compress Image");
    for sp in [&webp_script_path, &compress_script_path] {
        let body = fs::read_to_string(sp).unwrap();
        assert!(
            body.contains(" -- \"$@\""),
            "script {} must place `--` before \"$@\":\n{}",
            sp.display(),
            body
        );
        assert!(
            body.contains(" -- \"${files[@]}\""),
            "script {} must place `--` before \"${{files[@]}}\":\n{}",
            sp.display(),
            body
        );
    }

    // 1. Execute generated Nautilus script with positional `-photo.png`
    let src_dash = xdg.work.join("-photo.png");
    write_solid_image(&src_dash, 32, 24, ImageFormat::Png);
    let mut cmd1 = Command::new("bash");
    xdg.apply(&mut cmd1);
    cmd1.current_dir(&xdg.work)
        .arg(&webp_script_path)
        .arg("-photo.png");
    let out1 = cmd1
        .output()
        .expect("execute nautilus fallback script ($@)");
    assert!(
        out1.status.success(),
        "nautilus script failed on -photo.png via $@: {}",
        String::from_utf8_lossy(&out1.stderr)
    );
    let out_webp = xdg.work.join("-photo.webp");
    assert!(
        out_webp.is_file() && fs::metadata(&out_webp).unwrap().len() > 0,
        "output -photo.webp must be created via $@ invocation"
    );

    // 2. Execute generated Nautilus script with NAUTILUS_SCRIPT_SELECTED_FILE_PATHS="-photo.png"
    fs::remove_file(&out_webp).unwrap();
    let mut cmd2 = Command::new("bash");
    xdg.apply(&mut cmd2);
    cmd2.current_dir(&xdg.work)
        .env("NAUTILUS_SCRIPT_SELECTED_FILE_PATHS", "-photo.png\n")
        .arg(&webp_script_path);
    let out2 = cmd2
        .output()
        .expect("execute nautilus fallback script (NAUTILUS_SCRIPT_SELECTED_FILE_PATHS)");
    assert!(
        out2.status.success(),
        "nautilus script failed on NAUTILUS_SCRIPT_SELECTED_FILE_PATHS=-photo.png: {}",
        String::from_utf8_lossy(&out2.stderr)
    );
    assert!(
        out_webp.is_file() && fs::metadata(&out_webp).unwrap().len() > 0,
        "output -photo.webp must be created via NAUTILUS_SCRIPT_SELECTED_FILE_PATHS"
    );

    // 3. Also verify `--delete-original` + `-photo.png` with `--` against real konvert CLI if present
    if let Some(ref bin) = real_bin {
        fs::remove_file(&out_webp).unwrap();
        let mut cmd3 = Command::new(bin);
        xdg.apply(&mut cmd3);
        cmd3.current_dir(&xdg.work).args([
            "-t",
            "webp",
            "--delete-original",
            "--no-notify",
            "--",
            "-photo.png",
        ]);
        let out3 = cmd3
            .output()
            .expect("run konvert --delete-original -- -photo.png");
        assert!(
            out3.status.success(),
            "konvert --delete-original -- -photo.png failed: {}",
            String::from_utf8_lossy(&out3.stderr)
        );
        assert!(out_webp.is_file());
        assert!(!src_dash.exists(), "-photo.png must be trashed");
        assert!(
            !count_trash_files(&xdg).is_empty(),
            "isolated Trash must contain -photo.png"
        );
    }
}

#[test]
fn v061_integrity_default_config_skip_if_larger_preserves_format_converts() {
    if std::env::var_os("KONVERT_V061_CHILD").is_none() {
        let guard = TempDirGuard::new("default_skip_if_larger");
        let xdg = IsolatedXdg::create(guard.path());
        run_isolated_child_test(
            "v061_integrity_default_config_skip_if_larger_preserves_format_converts",
            guard.path(),
            &xdg,
        );
        return;
    }

    let root = PathBuf::from(std::env::var_os("KONVERT_V061_ROOT").expect("root env"));
    let work = root.join("work");

    // Fresh isolated XDG_CONFIG_HOME has default skip_if_larger = true
    let cfg = Config::load();
    assert!(
        cfg.general.skip_if_larger,
        "default Config must have skip_if_larger = true"
    );
    assert!(!cfg.general.delete_original);

    // 1. jpg -> png (uncompressed/lossless PNG is larger than low-q JPG)
    let jpg = work.join("photo.jpg");
    write_noisy_low_q_jpg(&jpg, 64, 64);
    let jpg_bytes = fs::metadata(&jpg).unwrap().len();

    let mut opts_png = base_options("png");
    opts_png.skip_if_larger = cfg.general.skip_if_larger;
    opts_png.delete_original = cfg.general.delete_original;
    let res_png = convert_single_outcome_with_progress(&jpg, &opts_png, |_, _| {}).unwrap();
    let png_path = match res_png {
        ConvertOutcome::Converted(p) => p,
        other => panic!("jpg -> png must NOT be skipped by skip_if_larger, got {other:?}"),
    };
    let png_bytes = fs::metadata(&png_path).unwrap().len();
    assert!(
        png_bytes > jpg_bytes,
        "expected png ({png_bytes}B) > jpg ({jpg_bytes}B) to exercise skip_if_larger guard"
    );
    assert!(
        fs::read(&png_path)
            .unwrap()
            .starts_with(b"\x89PNG\r\n\x1a\n")
    );
    assert!(jpg.is_file(), "original jpg must remain intact");

    // 2. mp3 -> wav (uncompressed PCM WAV is much larger than MP3)
    if crate::deps::command_exists("ffmpeg") {
        let mp3 = work.join("tone.mp3");
        let synth = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.5",
                "-c:a",
                "libmp3lame",
                "-b:a",
                "64k",
            ])
            .arg(&mp3)
            .output()
            .unwrap();
        if synth.status.success() {
            let mp3_bytes = fs::metadata(&mp3).unwrap().len();
            let mut opts_wav = base_options("wav");
            opts_wav.skip_if_larger = cfg.general.skip_if_larger;
            opts_wav.delete_original = cfg.general.delete_original;
            let res_wav = convert_single_outcome_with_progress(&mp3, &opts_wav, |_, _| {}).unwrap();
            let wav_path = match res_wav {
                ConvertOutcome::Converted(p) => p,
                other => panic!("mp3 -> wav must NOT be skipped by skip_if_larger, got {other:?}"),
            };
            let wav_bytes = fs::metadata(&wav_path).unwrap().len();
            assert!(
                wav_bytes > mp3_bytes,
                "expected wav ({wav_bytes}B) > mp3 ({mp3_bytes}B)"
            );
            let hdr = fs::read(&wav_path).unwrap();
            assert!(hdr.starts_with(b"RIFF") && &hdr[8..12] == b"WAVE");
            assert!(mp3.is_file(), "original mp3 must remain intact");
        }
    }

    // 3. Also test via real konvert CLI binary with fresh empty XDG_CONFIG_HOME
    if let Some(bin) = find_konvert_binary() {
        let xdg = IsolatedXdg::create(&root.join("cli_sub"));
        let cli_jpg = xdg.work.join("cli.jpg");
        write_noisy_low_q_jpg(&cli_jpg, 64, 64);
        let mut cmd = Command::new(&bin);
        xdg.apply(&mut cmd);
        cmd.args(["-t", "png", "--no-notify"]).arg(&cli_jpg);
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "konvert -t png failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(xdg.work.join("cli.png").is_file());
        assert!(cli_jpg.is_file());
    }
}

#[test]
fn v061_integrity_dotdot_and_symlink_force_delete_original() {
    if std::env::var_os("KONVERT_V061_CHILD").is_none() {
        let guard = TempDirGuard::new("dotdot_symlink_trash");
        let xdg = IsolatedXdg::create(guard.path());
        run_isolated_child_test(
            "v061_integrity_dotdot_and_symlink_force_delete_original",
            guard.path(),
            &xdg,
        );
        return;
    }

    let root = PathBuf::from(std::env::var_os("KONVERT_V061_ROOT").expect("root env"));
    let work = root.join("work");

    // Case A: `sub/../photo.jpg` with `--force --delete-original` on `-t jpg` and `-t strip-metadata`
    let case_a = work.join("case_a");
    let sub_a = case_a.join("sub");
    fs::create_dir_all(&sub_a).unwrap();
    let real_a = case_a.join("photo.jpg");
    write_solid_image(&real_a, 32, 24, ImageFormat::Jpeg);
    let dotdot_a = sub_a.join("..").join("photo.jpg");

    let mut opts_same = base_options("jpg");
    opts_same.force = true;
    opts_same.delete_original = true;
    let res_a = convert_single_outcome_with_progress(&dotdot_a, &opts_same, |_, _| {}).unwrap();
    let out_a = match res_a {
        ConvertOutcome::Converted(p) => p,
        other => panic!("expected Converted for dotdot -t jpg, got {other:?}"),
    };
    assert!(
        out_a.is_file() && fs::metadata(&out_a).unwrap().len() > 0,
        "converted output via sub/../photo.jpg must never be trashed: {}",
        out_a.display()
    );
    assert!(
        real_a.is_file(),
        "restored clean photo.jpg must exist and be readable"
    );
    assert_eq!(image::open(&real_a).unwrap().dimensions(), (32, 24));

    // Also test `-t strip-metadata` via `sub/../photo.jpg` with `--force --delete-original`
    converter::reset_claimed_outputs();
    let mut opts_strip = base_options("strip-metadata");
    opts_strip.force = true;
    opts_strip.delete_original = true;
    let res_strip =
        convert_single_outcome_with_progress(&dotdot_a, &opts_strip, |_, _| {}).unwrap();
    let out_strip = match res_strip {
        ConvertOutcome::Converted(p) => p,
        other => panic!("expected Converted for dotdot strip-metadata, got {other:?}"),
    };
    assert!(out_strip.is_file() && real_a.is_file());
    assert_eq!(image::open(&real_a).unwrap().dimensions(), (32, 24));

    // Case B: Symlink input `photo.jpg -> real/photo.jpg` with `-o real`, `-t jpg`, `--force --delete-original`
    let case_b = work.join("case_b");
    let real_dir = case_b.join("real");
    fs::create_dir_all(&real_dir).unwrap();
    let target_b = real_dir.join("photo.jpg");
    write_solid_image(&target_b, 40, 20, ImageFormat::Jpeg);
    let symlink_b = case_b.join("photo.jpg");
    std::os::unix::fs::symlink(&target_b, &symlink_b).unwrap();

    let mut opts_sym = base_options("jpg");
    opts_sym.force = true;
    opts_sym.delete_original = true;
    opts_sym.custom_output_dir = Some(real_dir.clone());
    let res_sym = convert_single_outcome_with_progress(&symlink_b, &opts_sym, |_, _| {}).unwrap();
    let out_sym = match res_sym {
        ConvertOutcome::Converted(p) => p,
        other => panic!("expected Converted for symlink -t jpg, got {other:?}"),
    };
    assert!(
        out_sym.is_file() && fs::metadata(&out_sym).unwrap().len() > 0,
        "symlink output {} must never be trashed",
        out_sym.display()
    );
    assert_eq!(image::open(&out_sym).unwrap().dimensions(), (40, 20));
    assert!(
        target_b.is_file(),
        "real/photo.jpg symlink target must remain intact"
    );
    assert!(
        fs::symlink_metadata(&symlink_b).is_err(),
        "symlink input should have been trashed safely"
    );

    // Case C: Symlink `alias.jpg -> photo.jpg` in same dir with `-t compress --force --delete-original`
    if crate::deps::imagemagick_available() || crate::deps::command_exists("cwebp") {
        let case_c = work.join("case_c");
        fs::create_dir_all(&case_c).unwrap();
        let orig_c = case_c.join("photo.png");
        write_compressible_png(&orig_c, 256, 192);
        let link_c = case_c.join("alias.png");
        std::os::unix::fs::symlink(&orig_c, &link_c).unwrap();

        let mut opts_comp = base_options("compress");
        opts_comp.force = true;
        opts_comp.delete_original = true;
        let res_c = convert_single_outcome_with_progress(&link_c, &opts_comp, |_, _| {}).unwrap();
        let out_c = match res_c {
            ConvertOutcome::Converted(p) => p,
            other => panic!("expected Converted for symlink compress, got {other:?}"),
        };
        assert!(out_c.is_file() && fs::metadata(&out_c).unwrap().len() > 0);
        assert_eq!(image::open(&out_c).unwrap().dimensions(), (256, 192));
        assert!(
            orig_c.is_file(),
            "symlink target photo.png must remain intact"
        );
    }
}

#[test]
fn v061_integrity_gif_rotate_and_flip() {
    let guard = TempDirGuard::new("gif_rotate_flip");
    let xdg = IsolatedXdg::create(guard.path());
    let gif_path = xdg.work.join("anim.gif");
    write_animated_gif(&gif_path, 20, 10);

    let rot_res =
        convert_single_outcome_with_progress(&gif_path, &base_options("rotate-90"), |_, _| {})
            .expect("rotate-90 on GIF");
    let rot_out = match rot_res {
        ConvertOutcome::Converted(p) => p,
        other => panic!("expected Converted for GIF rotate-90, got {other:?}"),
    };
    assert!(rot_out.is_file());
    assert!(fs::read(&rot_out).unwrap().starts_with(b"GIF8"));
    assert_eq!(image::open(&rot_out).unwrap().dimensions(), (10, 20));

    let flip_res =
        convert_single_outcome_with_progress(&gif_path, &base_options("flip-h"), |_, _| {})
            .expect("flip-h on GIF");
    let flip_out = match flip_res {
        ConvertOutcome::Converted(p) => p,
        other => panic!("expected Converted for GIF flip-h, got {other:?}"),
    };
    assert!(flip_out.is_file());
    assert!(fs::read(&flip_out).unwrap().starts_with(b"GIF8"));
    assert_eq!(image::open(&flip_out).unwrap().dimensions(), (20, 10));

    if let Some(bin) = find_konvert_binary() {
        let cli_dir = xdg.work.join("cli_gif");
        fs::create_dir_all(&cli_dir).unwrap();
        let cli_gif = cli_dir.join("clip.gif");
        write_animated_gif(&cli_gif, 24, 12);

        let mut cmd_rot = Command::new(&bin);
        xdg.apply(&mut cmd_rot);
        cmd_rot
            .args(["--rotate", "90", "--no-notify"])
            .arg(&cli_gif);
        assert!(cmd_rot.output().unwrap().status.success());
        let cli_rot_out = cli_dir.join("clip_rotated_90.gif");
        assert!(cli_rot_out.is_file());
        assert_eq!(image::open(&cli_rot_out).unwrap().dimensions(), (12, 24));

        let mut cmd_flip = Command::new(&bin);
        xdg.apply(&mut cmd_flip);
        cmd_flip.args(["--flip", "h", "--no-notify"]).arg(&cli_gif);
        assert!(cmd_flip.output().unwrap().status.success());
        let cli_flip_out = cli_dir.join("clip_flipped_h.gif");
        assert!(cli_flip_out.is_file());
        assert_eq!(image::open(&cli_flip_out).unwrap().dimensions(), (24, 12));
    }
}

#[test]
fn v061_concurrency_parallel_batch_delete_original_and_skip_if_larger() {
    if std::env::var_os("KONVERT_V061_CHILD").is_none() {
        let guard = TempDirGuard::new("batch_race");
        let xdg = IsolatedXdg::create(guard.path());
        run_isolated_child_test(
            "v061_concurrency_parallel_batch_delete_original_and_skip_if_larger",
            guard.path(),
            &xdg,
        );
        return;
    }

    let root = PathBuf::from(std::env::var_os("KONVERT_V061_ROOT").expect("root env"));
    let xdg = IsolatedXdg {
        home: root.join("home"),
        config: root.join("config"),
        data: root.join("data"),
        cache: root.join("cache"),
        runtime: root.join("runtime"),
        work: root.join("work"),
    };

    // 1. Parallel compress batch with colliding stems across 4 subdirs:
    //    4 compressible PNGs -> must succeed, output 4 unique files, trash 4 PNGs
    //    4 incompressible tiny low-q JPEGs -> must skip (LargerThanInput), keep 4 JPEGs intact
    if !crate::deps::imagemagick_available() && !crate::deps::command_exists("cwebp") {
        return;
    }
    let out_comp = xdg.work.join("out_compress");
    fs::create_dir_all(&out_comp).unwrap();

    let mut comp_inputs = Vec::new();
    let mut png_inputs = Vec::new();
    let mut jpg_inputs = Vec::new();
    for i in 0..4 {
        let sub = xdg.work.join("batch1").join(format!("d{}", i));
        let png = sub.join("shot.png");
        let jpg = sub.join("tiny.jpg");
        write_compressible_png(&png, 256, 192);
        write_noisy_low_q_jpg(&jpg, 256, 256);
        png_inputs.push(png.clone());
        jpg_inputs.push(jpg.clone());
        comp_inputs.push(png);
        comp_inputs.push(jpg);
    }

    let mut opts1 = base_options("compress");
    opts1.quality = Some(95);
    opts1.jobs = 4;
    opts1.delete_original = true;
    opts1.skip_if_larger = true;
    opts1.custom_output_dir = Some(out_comp.clone());

    let res1 = convert_batch_with_progress(&comp_inputs, &opts1, |_, _, _, _| {});
    assert!(!res1.cancelled);
    assert!(
        res1.failed.is_empty(),
        "unexpected batch failures: {:?}",
        res1.failed
    );
    assert_eq!(
        res1.succeeded.len(),
        4,
        "all 4 compressible PNGs must succeed"
    );
    assert_eq!(
        res1.skipped_details.len(),
        4,
        "all 4 tiny noisy JPEGs must be skipped as LargerThanInput"
    );
    for (_, reason) in &res1.skipped_details {
        assert!(matches!(reason, SkipReason::LargerThanInput { .. }));
    }

    let unique_outs: std::collections::HashSet<&PathBuf> = res1.succeeded.iter().collect();
    assert_eq!(
        unique_outs.len(),
        4,
        "colliding stems must produce 4 unique outputs"
    );
    for p in &res1.succeeded {
        assert!(p.is_file() && fs::metadata(p).unwrap().len() > 0);
    }
    for png in &png_inputs {
        assert!(
            !png.exists(),
            "converted PNG {} must be moved to Trash",
            png.display()
        );
    }
    for jpg in &jpg_inputs {
        assert!(
            jpg.is_file(),
            "skipped JPG {} must remain intact",
            jpg.display()
        );
    }
    assert!(
        !out_comp.join("tiny_compressed.webp").exists(),
        "bloated output must not remain in output dir"
    );
    assert_eq!(count_trash_files(&xdg).len(), 4);

    // 2. Parallel format conversion batch with colliding stems (`pic.png` / `pic.jpg` -> `webp`)
    //    using `--delete-original` and `--skip-if-larger`
    let out_fmt = xdg.work.join("out_format");
    fs::create_dir_all(&out_fmt).unwrap();
    let mut fmt_inputs = Vec::new();
    for i in 0..4 {
        let sub = xdg.work.join("batch2").join(format!("dir{}", i));
        let p = if i % 2 == 0 {
            let f = sub.join("pic.png");
            write_solid_image(&f, 40, 30, ImageFormat::Png);
            f
        } else {
            let f = sub.join("pic.jpg");
            write_solid_image(&f, 40, 30, ImageFormat::Jpeg);
            f
        };
        fmt_inputs.push(p);
    }

    let mut opts2 = base_options("webp");
    opts2.jobs = 4;
    opts2.delete_original = true;
    opts2.skip_if_larger = true;
    opts2.custom_output_dir = Some(out_fmt.clone());

    let res2 = convert_batch_with_progress(&fmt_inputs, &opts2, |_, _, _, _| {});
    assert!(!res2.cancelled);
    assert!(
        res2.failed.is_empty(),
        "unexpected failures: {:?}",
        res2.failed
    );
    assert!(
        res2.skipped.is_empty(),
        "format converts must not be skipped"
    );
    assert_eq!(res2.succeeded.len(), 4);

    let unique_fmt_outs: std::collections::HashSet<&PathBuf> = res2.succeeded.iter().collect();
    assert_eq!(unique_fmt_outs.len(), 4);
    for p in &res2.succeeded {
        assert!(p.is_file());
        assert_eq!(image::open(p).unwrap().dimensions(), (40, 30));
    }
    for inp in &fmt_inputs {
        assert!(
            !inp.exists(),
            "converted input {} must be trashed",
            inp.display()
        );
    }
    assert_eq!(count_trash_files(&xdg).len(), 8);
}

fn which_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(name))
        .find(|cand| cand.is_file())
}

#[test]
fn v061_watch_sigint_during_active_conversion_cancels_child_and_exits() {
    if std::env::var_os("KONVERT_V061_WATCH_CHILD").is_some() {
        let watch_dir = PathBuf::from(std::env::var_os("KONVERT_V061_WATCH_DIR").unwrap());
        let mut opts = base_options("mkv");
        opts.hwaccel = Some("cpu".to_string());
        let notifier = Notifier::new(false);
        watch::run_watch_loop(&watch_dir, 100, &opts, &notifier).expect("watch loop exits cleanly");
        return;
    }

    let guard = TempDirGuard::new("watch_sigint_active");
    let xdg = IsolatedXdg::create(guard.path());
    let watch_dir = xdg.work.join("watched");
    let shim_bin = guard.path().join("shim_bin");
    fs::create_dir_all(&watch_dir).unwrap();
    fs::create_dir_all(&shim_bin).unwrap();

    let pid_file = guard.path().join("ffmpeg_child.pid");
    let real_ffmpeg = which_in_path("ffmpeg").unwrap_or_else(|| PathBuf::from("/usr/bin/ffmpeg"));
    let ffmpeg_shim = shim_bin.join("ffmpeg");
    fs::write(
        &ffmpeg_shim,
        format!(
            "#!/usr/bin/env bash\nif [[ \"$*\" == *\"active.mp4\"* ]]; then\n  echo $$ > \"{}\"\n  exec sleep 30\nfi\nexec \"{}\" \"$@\"\n",
            pid_file.display(),
            real_ffmpeg.display()
        ),
    )
    .unwrap();
    let mut perms = fs::metadata(&ffmpeg_shim).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&ffmpeg_shim, perms).unwrap();

    // Seed input file in watch directory.
    let clip = watch_dir.join("active.mp4");
    fs::write(&clip, b"synthetic-mp4-trigger").unwrap();

    let orig_path = std::env::var_os("PATH").unwrap_or_default();
    let mut path_parts = vec![shim_bin.clone()];
    path_parts.extend(std::env::split_paths(&orig_path));
    let new_path = std::env::join_paths(path_parts).unwrap();

    let mut child: Child = if let Some(bin) = find_konvert_binary() {
        let mut cmd = Command::new(bin);
        xdg.apply(&mut cmd);
        cmd.env("PATH", &new_path)
            .args([
                "--watch",
                watch_dir.to_str().unwrap(),
                "--watch-interval",
                "100",
                "-t",
                "mkv",
                "--hwaccel",
                "cpu",
                "--no-notify",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd.spawn().expect("spawn konvert --watch")
    } else {
        let exe = std::env::current_exe().expect("resolve current_exe");
        let mut cmd = Command::new(exe);
        xdg.apply(&mut cmd);
        cmd.env("PATH", &new_path)
            .env("KONVERT_V061_WATCH_CHILD", "1")
            .env("KONVERT_V061_WATCH_DIR", &watch_dir)
            .args([
                "--exact",
                "v061_regressions::v061_watch_sigint_during_active_conversion_cancels_child_and_exits",
                "--nocapture",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd.spawn().expect("spawn watch child harness")
    };

    // Wait for active ffmpeg child to spawn (watch tracker requires 2 stable polls ~100-250ms).
    let spawn_deadline = Instant::now() + Duration::from_secs(6);
    let mut ffmpeg_pid: Option<i32> = None;
    while Instant::now() < spawn_deadline {
        if let Ok(raw) = fs::read_to_string(&pid_file)
            && let Ok(pid) = raw.trim().parse::<i32>()
            && pid > 0
        {
            ffmpeg_pid = Some(pid);
            break;
        }
        assert!(
            child.try_wait().unwrap().is_none(),
            "watch process exited before starting conversion"
        );
        std::thread::sleep(Duration::from_millis(25));
    }

    let child_pid = ffmpeg_pid.expect("ffmpeg child should have started in --watch mode");

    // Send SIGINT while ffmpeg conversion is actively running.
    // SAFETY: `child.id()` is a live OS process spawned above.
    unsafe {
        libc::kill(child.id() as libc::pid_t, libc::SIGINT);
    }

    let exit_deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        if let Some(st) = child.try_wait().unwrap() {
            break st;
        }
        if Instant::now() >= exit_deadline {
            let _ = child.kill();
            let _ = child.wait();
            // SAFETY: best-effort cleanup of leaked child on failure
            unsafe {
                libc::kill(child_pid, libc::SIGKILL);
            }
            panic!("--watch hung after SIGINT during active conversion");
        }
        std::thread::sleep(Duration::from_millis(25));
    };

    assert!(
        status.success(),
        "--watch must exit cleanly (rc=0) on SIGINT, got {:?}",
        status.code()
    );

    // Ensure the active ffmpeg child process was also terminated (wait briefly for reap).
    let reap_deadline = Instant::now() + Duration::from_secs(2);
    let mut child_alive = true;
    while Instant::now() < reap_deadline {
        let proc_dir = PathBuf::from(format!("/proc/{}", child_pid));
        if !proc_dir.exists() {
            child_alive = false;
            break;
        }
        // Treat zombie ('Z') as terminated.
        if let Ok(stat) = fs::read_to_string(proc_dir.join("stat"))
            && stat.contains(") Z ")
        {
            child_alive = false;
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    if child_alive {
        // SAFETY: cleanup if test fails
        unsafe {
            libc::kill(child_pid, libc::SIGKILL);
        }
        panic!(
            "active ffmpeg child pid {} survived watch SIGINT",
            child_pid
        );
    }

    assert!(
        !watch_dir.join("active.mkv").exists(),
        "cancelled active conversion must not commit partial output"
    );
}

/// In the isolated child: converts broken inputs and checks the `error` of the history entry.
fn assert_history_error_names(names: &[&str]) {
    let root = PathBuf::from(std::env::var_os("KONVERT_V061_ROOT").expect("root env"));
    let files: Vec<PathBuf> = names
        .iter()
        .map(|name| root.join("work").join(name))
        .collect();
    for file in &files {
        fs::write(file, b"not an image").unwrap();
    }

    let opts = base_options("png");
    let notifier = Notifier::new(false);
    // Both fail by design; only what they record is under test.
    let _ = match files.as_slice() {
        [file] => crate::dispatcher::run_single_conversion(file, &opts, 12, "PNG", &notifier),
        _ => crate::dispatcher::run_batch_conversion(&files, &opts, 24, "PNG", &notifier),
    };

    let history = crate::history::load_history();
    let error = history[0].error.clone().unwrap_or_default();
    for name in names {
        assert!(error.contains(name), "error was: {error:?}");
    }
}

#[test]
fn history_keeps_error_of_failed_conversion() {
    if std::env::var_os("KONVERT_V061_CHILD").is_none() {
        let guard = TempDirGuard::new("hist_err_single");
        let xdg = IsolatedXdg::create(guard.path());
        run_isolated_child_test(
            "history_keeps_error_of_failed_conversion",
            guard.path(),
            &xdg,
        );
        return;
    }
    assert_history_error_names(&["broken.avif"]);
}

#[test]
fn history_keeps_errors_of_failed_batch_items() {
    if std::env::var_os("KONVERT_V061_CHILD").is_none() {
        let guard = TempDirGuard::new("hist_err_batch");
        let xdg = IsolatedXdg::create(guard.path());
        run_isolated_child_test(
            "history_keeps_errors_of_failed_batch_items",
            guard.path(),
            &xdg,
        );
        return;
    }
    assert_history_error_names(&["one.avif", "two.avif"]);
}
