# Changelog

All notable changes to **Konvert** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.6.3] - 2026-12-30

### Added
- **Comment-Preserving `config.toml` Writes (`toml_edit`):** Adopted `toml_edit` in `src/config/io.rs` (`Config::to_toml_preserving()`) so saving settings via CLI or Qt6 Settings updates values in place while preserving user `#` comments, inline formatting, blank lines, and custom section ordering (updating ADR-0001).

### Changed
- **Performance & Multi-Core Efficiency:**
  - **Hybrid AVIF Fast Path:** Prefer native `avifenc` (`-j` threaded) and ImageMagick `libheif` before falling back to pure-Rust `rav1e`, speeding up 1080p PNG-to-AVIF conversion by ~27x (2075 ms to 77 ms on a 16-core host).
  - **Direct In-Memory BMP & ICO Fast Paths:** Encode BMP and ICO directly via `image-rs` without spawning ImageMagick subprocesses (31% faster single 1080p BMP, 39% faster 8-file batch BMP, 21% faster 1080p ICO).
  - **Dedicated Lossy WebP Fast Path & Fast Intermediate PNG:** Added `cwebp -mt` fast path when installed, switched internal temporary PNG staging to `CompressionType::Fast` + `FilterType::Sub`, vectorized `flatten_to_rgb8` with `as_chunks::<4>`, and used 64 KiB `BufReader` I/O.
  - **PATH Lookup Cache & Per-Job Thread Budgeting:** Added a PATH-aware `RwLock` tool lookup cache in `src/deps.rs`, cached core count, and propagated `per_job_threads()` budgets across `magick` (`MAGICK_THREAD_LIMIT`/`OMP_NUM_THREADS`), `cjxl` (`--num_threads`), `oxipng` (`-t`), `avifenc` (`-j`), and `cwebp` (`-mt`) to prevent thread oversubscription in parallel batches.
  - **Zero-Allocation FFmpeg Progress Loop & KF6 LTO/IPO:** Reused line buffers and a bounded `VecDeque` stderr ring in FFmpeg progress parsing, and enabled CMake LTO/IPO on `integration/kde/konvertfileitemaction.so`.
- **Professional Repository Layout:** Reorganized assets and scripts into `data/{desktop,metainfo,mime,man,icons,i18n,schema}`, `docs/{README.tr.md,adr/,media/}`, `integration/{kde,gnome,xfce,cinnamon}/`, `packaging/`, and `scripts/{codegen,qa}/` (keeping `scripts/{install,uninstall,web-install}.sh` at `scripts/` root for stable raw GitHub URLs), and removed duplicate `gui/logo.svg` in favor of `data/icons/logo.svg`.
- **Rust & C++ Mega-File Modularization & Zero Production Unwraps:** Split `src/converter/video/mod.rs`, `src/converter/paths.rs`, `src/process.rs`, `src/main.rs` (`src/dispatcher/management.rs`), `gui/src/configmanager.cpp` (`configmanager_toml.cpp`, `configmanager_snapshot.h`), and `integration/kde/konvertfileitemaction.cpp` (`config_reader.{h,cpp}`), renamed `src/v061_regressions.rs` to `src/regressions.rs`, and eliminated the last production `.expect()` call in `src/`.
- **Website Separated to Orphan `website` Branch:** Moved the Next.js website out of `main/docs/` into a dedicated orphan `website` branch and switched installer/version references to `raw.githubusercontent.com/enesehs/konvert/main/...`.

### Fixed
- **Subtitle to TXT Literal Braces (#11):** Narrowed `strip_subtitle_markup` in `src/converter/document/subtitle.rs` to strip only ASS/SSA override blocks (`{\...}` with at least one command character) instead of all `{...}` blocks, preserving ordinary braced text such as `{value}`, `{}`, `{\}`, `{i}`, and `{foo\bar}` in both `.srt` and `.vtt` to `.txt` conversions.

## [0.6.2] - 2026-12-27

### Added
- **Full Error Details in History:** Added an optional `error` field to conversion history entries (single, batch, mixed, and merge-PDF) and a clickable `ⓘ` icon with a copyable monospace error-details dialog in Settings → History (#10, thanks @cheack).
- **External Image Decoder Diagnostics:** Preserved trimmed `stderr` output from external decoders on JXL, SVG, and HEIC/AVIF failures (#10, thanks @cheack).

### Fixed
- **Failure Notifications on KDE Plasma:** Always send a regular desktop notification on conversion failure alongside Plasma job termination so instant failures remain visible (#10, thanks @cheack).
- **Security (`RUSTSEC-2026-0724`):** Upgraded `zbus` from `6.2.1` to `6.9.0` to fix D-Bus disconnects triggered by unknown header fields.

## [0.6.1] - 2026-12-14

### Added
- **Configurable Discord Target Profile:** Replaced fixed `discord_20mb` with configurable `discord` (`general.discord_target_size`, default `"10MB"`, safe upload headroom) while keeping `discord_20mb_*` and `discord_8mb_*` backwards-compatible aliases and migrations.
- **Automatic Metadata Stripping (`--auto-strip-metadata` / `general.auto_strip_metadata`):** Optional toggle across CLI, `config.toml`, Qt6 Settings, and Quick Convert to strip EXIF, GPS, and container metadata during image, video, and audio conversions.
- **Interactive Larger-Output Policy (`general.larger_convert_policy`):** Automatic skipping remains active for compression targets, while format conversions exceeding input size follow `"ask"` (TTY prompt or `konvert-settings --prompt-larger-output` Breeze dialog with *"Remember my choice"*), `"keep"`, or `"skip"` (defaulting safely to keep in non-interactive runs).
- **9-Language Localization Across All Surfaces:** Completed all 9 languages (`en`, `tr`, `de`, `fr`, `es`, `it`, `ru`, `zh`, `ja`) across CLI, Qt6 Settings GUI, Dolphin KF6 plugin, Nautilus, Nemo, and Thunar, with regional locale normalization (`AppTranslator::getActiveLanguage`) and key fallback.
- **Unified Format Schema & `--doctor` `libheif` Check:** Single-source `schema/formats.json` (`scripts/gen-formats.py`) driving Rust, Qt6, Dolphin KF6, and Nautilus extension/MIME tables, plus `libheif` HEIC/AVIF codec diagnostics in `konvert --doctor` and `--batch-remove` CLI support.
- **Website & Architecture Docs:** Added `/roadmap` page and *What's New* section on `enesehs.dev/konvert`, updated `docs/adr/0001-config-toml-ssot.md`, and refreshed architecture diagrams in `README.md` / `readme/README_tr.md`.

### Changed
- **Modular Rust Architecture & Central Plumbing:** Split monolithic Rust modules (`converter/{image,document,mod}`, `desktop/dolphin`, `dispatcher`, `config`) into focused submodules, removed `CURRENT_OUTPUT_POLICY` `thread_local!` in favor of explicit `OutputPolicy`, unified `FileLock` (`EINTR`-safe `flock`), `PidLockGuard`, `TempFileGuard`, and centralized `ffmpeg_cmd` / `ffprobe_cmd` / `gs_cmd` builders.
- **Qt6 GUI & DE-Independent UX:** Added debounced `QFileSystemWatcher` + async `ConfigManager::loadAsync` / `saveAsync` queue, D-Bus `org.freedesktop.FileManager1.ShowItems` (replacing hardcoded `dolphin --select`), `QLockFile` stale lock recovery, and non-blocking `QuickConvertDialog` queue actions.

### Fixed
- **Security & Path/Protocol Sanitization:** Added `sanitize_cli_path`, `-protocol_whitelist file,pipe` on FFmpeg/ffprobe inputs (blocking `#EXTM3U` SSRF), `im_input_arg` escaping (`[...]`, `*`, `?`, `-`, `:`), `%`-free staging for Ghostscript/`pdfseparate`/`image2`, RFC 3986 `file://` URI encoding for LibreOffice, and `--` delimiters across Nautilus scripts and Trash helpers.
- **Data Integrity, Signals & Desktop Integrators:** Fixed `compress_pdf_with_options` 2nd Ghostscript pass error/0-byte commit guard, `rotate_image`/`flip_image` panic and `.gif`/lossy `.webp` handling, `oxipng` pre-commit execution, `paths_refer_to_same_target` (`..` + `(dev, ino)`), symlink Trash `.trashinfo`/`EXDEV`, `--watch` `SIGINT` cancellation, D-Bus `KdeJobView` 300ms timeout cleanup, Dolphin KF6 `mostLocalUrl()`/`dolphin_top_level`/cache fixes, Thunar/Nemo/Nautilus integrator bugs, and hardened packaging/install scripts.

## [0.6.0] - 2026-12-10

### Added
- **Russian Qt6 Settings GUI Localization & Localized History Status:** Completed full Russian (`ru`) translations across the Qt6 Settings GUI (`gui/src/translator.h`), action labels/descriptions, and localized History status tags under `i18n/translations.json` (expanding Qt6 GUI localization from 5 to 6 languages: EN, TR, DE, FR, ES, RU) (#3, thanks @cheack).
- **One-Shot "Convert with Options..." Dialog (`--quick-convert`) & Cross-Directory Batch Queue (`--batch-add` / `--batch-open`):** Added a native Qt6 Breeze dialog for per-category target selection, one-shot quality/CRF/naming/Trash/skip overrides without altering saved defaults (#2, thanks @Nanainainai), and a `flock`-safe persistent JSON batch queue (`--batch-add`, `--batch-list`, `--batch-list-json`, `--batch-clear`, `--batch-open`) for collecting files across multiple directories (#5, thanks @Nanainainai).
- **Mixed Multi-Media Selection & `3GP` Video Support:** Added per-category batch routing flags (`--target-image`, `--target-video`, `--target-audio`, `--target-doc`, `--target-subtitle`, `--ignore-unsupported`) plus `konvert_mixed.desktop` for multi-type selections, and full `3GP`/`3G2` detection and encoding (`libx264` baseline level 3.0 + AAC) (#4, thanks @Nanainainai).
- **Skip Larger Outputs (`--skip-if-larger` / `general.skip_if_larger`):** Discards newly generated outputs that are larger than or equal to the input file across all single-file conversions and compressions (including `compress_pdf_with_options`), keeping the original intact without Trash removal (#9, thanks @Nanainainai).
- **Hierarchical Menus Across All Four File Managers:**
  - **KDE Dolphin:** Top-level right-click placement (`X-KDE-Priority=TopLevel`), configurable pinned root actions (`context_menu.pinned_actions`), `_SEPARATOR_` grouping (`Convert`, `Compress`, `Transform`, `Extract`, `Tools`), and `context_menu.dolphin_flat_menu` toggle for KDE Frameworks KIO 6.29 Bug 524239 (#7, thanks @sbstn87 and @Nanainainai).
  - **GNOME Files (Nautilus):** Daemon-less `nautilus-python` `NESTED` cascading submenu extension (`konvert_nautilus.py`) reading `config.toml` live, plus a hierarchical `Konvert/{Convert,Compress,Transform,Extract,Tools}/` script fallback.
  - **Cinnamon Nemo:** Structured `actions-tree.json` submenu management (`sync_nemo_actions_tree`) preserving non-Konvert user nodes with `.bak` backup and clean uninstall.
  - **XFCE Thunar:** Nested `<submenu>Konvert/{Group}</submenu>` hierarchy in `uca.xml`.
- **Image Rotation & Flipping:** Added `--rotate <90|180|270>` and `--flip <horizontal|vertical|h|v>` (plus `-t rotate-90|180|270`, `-t flip-h|flip-v`) using in-memory `image-rs` and ImageMagick fallback for SVG/HEIC/HEIF/JXL/AVIF.
- **PDF Split & Page Reorder:** Added `--split-pdf` (`qpdf --split-pages=1` -> `pdfseparate` -> Ghostscript fallback) and `--pdf-pages <SPEC>` (`qpdf` -> Ghostscript fallback) with strict page-spec validation and optional `qpdf` detection in `--doctor`.
- **Offline QR Code Decoder (`--decode-qr`):** Added offline QR decoding via `rqrr` that prints decoded payloads to stdout and copies them to the clipboard (`wl-copy` / `xclip` / `xsel`) without touching or trashing the source image.
- **EBU R128 Audio Normalization & Lossless Video Mute:** Added `-t normalize` (`loudnorm=I=-16:TP=-1.5:LRA=11`) for audio and `-t remove-audio` (`-c:v copy -an`) for lossless video muting.
- **Subtitle Conversion (`.srt` / `.vtt` <-> `.txt`):** Pure-Rust conversion between `.srt`, `.vtt`, and clean plain `.txt` (stripping cue indices, timestamps, `WEBVTT`/`NOTE` headers, and formatting tags).
- **First-Launch Missing Integration Banner:** Added `--integration-status-json` and a non-intrusive Qt6 Settings banner that detects unconfigured file managers and offers one-click `--install-all` setup.
- **Optional Foreground Watch Folder Mode (`--watch` / `--watch-interval`):** Opt-in foreground folder watcher with 2-poll size+mtime stability checks, hidden/temp file filtering, input/output deduplication, and `SIGINT`/`SIGTERM` handling (zero background daemon by default).

### Changed
- **Benchmark Fidelity & Precision Upgrade (`scripts/benchmark.py`):** Fixed the JXL lossless path, corrected size delta formatting (`fmt_delta_pct`), switched timings to millisecond precision with `files/s` and `MB/s` throughput, added pixel-exact `magick compare` / PCM SHA-256 lossless verification, expanded audio/video coverage, and added `--quick` / `--json` modes.
- **Repository `tests/` Cleanup:** Relocated `tests/config_regression.rs` tests into `src/config.rs`, replaced the `orientation_6.jpg` binary fixture with a pure-Rust EXIF JPEG generator in `src/converter/image.rs`, and untracked the legacy `tests/` fixture files from Git.

### Fixed
- **Trash-Safe Filename Preservation (#8, thanks @Nanainainai):** Restores clean original filenames (e.g. `photo.jpg` instead of `photo_compressed.jpg` or `photo_rotated.jpg`) after `--delete-original` successfully moves the original file to the desktop Trash during in-place or suffixed conversions/compressions.
- **Dolphin Top-Level Placement & KIO 6.29 Diagnostics (#7, thanks @sbstn87, @Nanainainai):** Moved Dolphin actions out of the nested `Actions` menu to top-level right-click placement by default, added root action pinning, and added a non-failing `konvert --doctor` warning for KDE Frameworks `6.29.*` KIO Bug 524239.

### Community & Thanks
Thanks to @cheack (#3), @sbstn87 (#7), and @Nanainainai (#2, #4, #5, #7, #8, #9) for bug reports, UX feedback, and localization contributions.

## [0.5.2] - 2026-12-01

### Added
- **RPM Packaging (`.rpm`):** Added `packaging/build-rpm.sh` and automated `x86_64` / `aarch64` `.rpm` release artifacts in GitHub Actions for Fedora and openSUSE.
- **Trash-Safe Original Cleanup (`--delete-original` / `general.delete_original`):** Moves original input files to the desktop Trash (via `gio trash`, `kioclient`, `trash-put`, or FreeDesktop Trash Spec v1.0 — never permanently deletes) only after a verified, non-empty output is created. Configurable via CLI, `config.toml`, and Qt6 Settings (#2, thanks @Nanainainai).
- **Skip Matching Extensions (`--skip-same-ext` / `general.skip_same_ext`):** Skips batch/single inputs whose extension already matches the target format (normalizing `.jpg`/`.jpeg`, `.tif`/`.tiff`, `.heic`/`.heif`) while still running transformative actions like `compress`, `resize`, and `strip-metadata` (#2, thanks @Nanainainai).
- **Output Naming Mode (`--naming replace|append`):** Choose between replacing the extension (`image.jxl`, default) or appending (`image.png.jxl`) across CLI, `config.toml`, and Qt6 Settings (#1, thanks @ben2talk).
- **Audio Context Menu Targets:** Added `to_opus`, `to_flac`, `to_ogg`, `to_aac`, and `to_m4a` actions to Dolphin, Nemo, Thunar, Nautilus, and the Qt6 Settings Music tab (#1, thanks @ben2talk).
- **Single-Source i18n & Script Sync:** Unified Rust (`src/i18n_generated.rs`) and Qt6 (`gui/src/translator.h`) translations under `i18n/translations.json` (`scripts/gen-i18n.py --check`) and unified `scripts/uninstall.sh` / `docs/public/uninstall.sh` (`scripts/sync-public-scripts.sh --check`).
- **Expanded E2E & Parser Tests:** Added real `ffmpeg` audio/video transcode tests, FreeDesktop Trash / same-extension unit tests, and malformed/edge-case tests for magic-byte, XML, DOCX, and UDF parsers.

### Changed
- **Discord Target Preset Updated to 20 MB:** Updated context menus, Qt6 UI, and default preset to `discord_20mb` (20 MiB) while keeping `discord_8mb` as a compatible CLI alias and auto-migrating existing `config.toml` entries.
- **Honest Progress Reporting:** Replaced time-based simulated percentages (`15 + 6t`) in `src/dispatcher/` with indeterminate elapsed-time notifications when a delegate does not emit real progress, and deduplicated single/merge worker loops.
- **Modularized Codebase & Scoped OutputPolicy:** Moved `FORCE_OVERWRITE` and `CREATE_BACKUP` out of global atomics into `ConvertOptions` / scoped `OutputPolicy`, split `gui/src/mainwindow.cpp`, `src/converter/mod.rs`, `src/converter/video.rs`, and `src/dispatcher.rs` into focused submodules, and standardized code comments in English.
- **Package-First Documentation:** Prioritized AUR, `.deb`, `.rpm`, and AppImage ahead of the inspectable script installer in `README.md` and `README_tr.md`, and documented binary 1024-based size units and MP4 target-size containers.

### Fixed
- **Lossy JXL Compatibility & Lossless Naming (#1, thanks @ben2talk):** Switched `cjxl` lossy encoding from `-q` to `-d` (Butteraugli distance) with captured stderr error reporting, and removed the `_jxl_lossless` filename suffix so lossless JXL outputs `filename.jxl` by default.
- **Corrupt ZIP UDF Guard & Temp Hygiene:** Rejected corrupt `PK\x03\x04` archives from falling back to plain-XML UDF reading, moved FFmpeg 2-pass log prefixes into private `0700` temp directories, preserved negative savings in `calculate_savings_pct`, added `curl` to `--doctor`, and untracked `.directory`.

### Community & Thanks
Thanks to @ben2talk (#1) and @Nanainainai (#2) for detailed bug reports and feature suggestions, and to the r/kde community for packaging and feedback input.

## [0.5.1] - 2026-11-28

### Fixed
- **KDE Plasma 6 Dolphin Submenu Icon:** Prepend `00_openSettings` (`Icon=konvert-symbolic`) as the first action in Dolphin ServiceMenus so Plasma 6 renders `konvert-symbolic` on the parent `Konvert` menu item while keeping per-action icons inside the submenu.
- **Qt6 Network PIE Linking:** Enable `CMAKE_POSITION_INDEPENDENT_CODE ON` in `gui/CMakeLists.txt` to prevent `GNU_PROPERTY_1_NEEDED_INDIRECT_EXTERN_ACCESS` / copy relocation errors on `QLocalServer` against Qt 6.10.
- **Debian 13 Trixie & Qt6 Runtime Compatibility:** Pin `x86_64` CI release builds to `ubuntu-24.04` (Qt 6.4/6.8 ABI compatibility) and update `install.sh` to detect `t64` package availability and version mismatches cleanly.

## [0.5.0] - 2026-11-27

### Added
- **Live Job Control (`--pause`, `--resume`, `--cancel`):** Process-group pause/resume/cancel via `JobControl` (`SIGSTOP`/`SIGCONT`/`SIGTERM`->`SIGKILL`), KDE Plasma 6 `JobViewV2` `suspendRequested`/`resumeRequested`/`cancelRequested` signals, and Qt6 Active Process Monitor controls.
- **Single-Instance GUI Activation:** Launching `konvert -s` while running raises and focuses the existing Qt6 Settings window via `QLocalServer`/`QLocalSocket`.
- **Expanded E2E & Unit Test Coverage:** Isolated test directories and added unit + end-to-end verification across images, videos, audios, and documents.

### Changed
- **Video Quality & Hardware Acceleration:** Fixed `vp9_vaapi`/`av1_vaapi` CQP mapping, SVT-AV1 numeric preset mapping, NVENC VBR (`-rc vbr -b:v 0`), `libvpx-vp9` row-MT tuning, and aspect-preserving 2-pass target sizing.
- **Image & Document Reliability:** Added AVIF decoding via ImageMagick/avifdec, alpha-over-white RGB flattening, lossless video metadata stripping (`-map_metadata -1 -c copy`), and LibreOffice isolated temporary `--outdir` handling.
- **Desktop Integrations & Packaging:** Preserved `konvert-compress` action icons on Compress Image/Video/PDF while keeping `konvert-symbolic` on submenus, hardened Thunar `uca.xml`/Dolphin `.desktop` quoting, unified `install.sh`/`uninstall.sh`, and updated `.deb`/CI validation.
- **Full i18n Parity:** Extended `src/i18n.rs`, `doctor.rs`, `gui/src/translator.h`, and `mainwindow.cpp` to eliminate hardcoded UI language ternaries and support all 9 selector languages.

## [0.4.0] - 2026-11-19

### Added
- **Single Source of Truth (SSoT) Architecture:** Single-writer configuration persistence via `konvert --save-config-json -` and `#[serde(flatten)] extra` preserving custom profile sections (`[profiles.*]`) across updates.
- **KDE Plasma Live D-Bus Progress & ETA Notifications:** In-place notification updates with dynamic `"x-kde-progress"` hints, real ETA reporting, and smooth visual feedback without flooding the notification center.
- **True Potrace SVG Vector Tracing:** Integrated `magick -> flatten pbm:- | potrace -s - -o output.svg` vector pipeline with graceful bitmap embed fallback when Potrace is absent.
- **System Diagnostic Doctor CLI (`konvert --doctor`):** Comprehensive system environment diagnostics verifying 10 external tool dependencies with one-click copyable package manager commands (Arch, Debian/Ubuntu, Fedora) and Qt6 GUI integration.
- **KDE Plasma 6 Accent Color Integration:** Dynamic symbolic icon (`konvert-symbolic.svg`) bound to `.ColorScheme-Highlight` and native theme CSS classes.
- **Security & Threat Model Documentation:** Formal threat model covering Ghostscript/ImageMagick delegate CVE risks, direct POSIX exec injection protection, and 50 MB DoS bounds.

### Changed
- **Modular CLI Architecture:** Refactored 1,200+ line monolithic `src/main.rs` into specialized submodules (`src/process.rs`, `src/gui.rs`, `src/update.rs`, `src/dispatcher.rs`).
- **Core Engine i18n Standardization:** Replaced 35+ hardcoded error messages across `src/converter/` with localized `crate::i18n::t(...)` keys.
- **Benchmark Baselines & Speedup Grounding:** Added bare CLI baseline single-file execution metrics (`cjxl`, `magick`, `ffmpeg`) proving Rayon batch throughput gains (~7-8x speedup).
- **Hype-Free Grounded Terminology:** Replaced "ultra-fast" with "fast, lightweight" and unified supported formats count to "35+ format".

### Fixed
- Fixed critical config data loss bug where Qt6 GUI `ConfigManager::save()` wiped out custom profile tables.
- Fixed 7 dead language selector links in documentation headers.
- Fixed `Cargo.toml` metadata to explicitly list all 4 supported desktop file managers.

## [0.3.0] - 2026-11-12

### Added
- **Multi-Threaded Rayon Parallel Engine:** Capped parallel batch conversions with `--jobs <N>` and smart CPU core budget.
- **Conversion Presets & Profiles:** Added `--profile <web|balanced|archive|lossless>`, `--list-profiles`, `--save-profile <name>`, and customizable profiles in `config.toml`.
- **Unix stdin/stdout Pipeline (`-`):** Stream conversions directly via pipes with automatic magic-byte format detection (`cat in.png | konvert -t webp - > out.webp`).
- **Accurate Batch Progress & ETA:** Dynamic time estimation (`ETA: Xs` / `Xm Ys`) and smooth single-task progression.
- **AppImage Packaging & Update Checking:** Added `packaging/build-appimage.sh` for portable bundles and `--check-update` for online GitHub release checks.
- **Data Safety Guarantees:** Atomic `.part` file creation, collision prevention (`_2`, `_3`), and optional `.bak` backups before overwriting (`--backup`).
- **Expanded Format Ecosystem:** Native support for JPEG XL (`.jxl`), AVIF, QOI, HEIC, ICO, BMP, TIFF, and SVG output via ImageMagick (Potrace vector tracing added in 0.4.0).
- **Document Enhancements:** Direct UDF (UYAP) and DOCX to PDF/TXT with structural extraction for tables, headers, footers, and 50MB DoS memory guards.
- **Multi-Desktop Context Menus:** Native integration scripts for KDE Dolphin, Cinnamon Nemo, XFCE Thunar, and GNOME Nautilus with Lucide SVG action icons.
- **Multi-Language (i18n):** Full support for 9 languages in CLI (`--lang <code>`) and 5 in the Qt6 Settings GUI.
- **Shell Completions & Man Page:** Added `docs/konvert.1` and `--completions <bash|zsh|fish>`.
- **Multi-Architecture CI/CD:** GitHub Actions matrix with native `aarch64` and `x86_64` builds, Flatpak validation, and automated PKGBUILD checksum updating.

### Changed
- Refactored `TargetAction::parse` to eliminate substring matching and enforce strict unit parsing.
- Enhanced PDF compression using direct Ghostscript engine with automatic policy.xml diagnostic hints.
- Qt6 GUI modernized: Dedicated Settings tab, output folder selector, live process monitor, and `QFileSystemWatcher` multi-instance sync.
- Removed community dedication frame from About tab for a cleaner, unified layout.

### Fixed
- Fixed photo orientation bug where EXIF tags were lost during native decoding (`decode_oriented`).
- Fixed process cancellation (`--cancel`) to validate PID ownership and terminate child process groups cleanly.
- Fixed installer permission error caused by unbound `TARGET_HOME` variable.
- Fixed Thunar `uca.xml` parser bug that previously destroyed user custom actions upon removal.
- Fixed target-size logic that previously processed files already smaller than the requested limit.

---

## [0.2.0] - 2026-11-11

### Added
- Initial Qt6 C++ Breeze-themed Settings GUI.
- KIO ServiceMenu desktop integration for KDE Plasma 6.
- History recording with local disk savings tracking.
- Ghostscript PDF compression and multi-image PDF merge.
- Video Discord (8 MB) and Email (25 MB) target sizing presets.
