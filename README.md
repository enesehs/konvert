<div align="center">

  <a href="https://enesehs.dev/konvert">
    <img src="assets/hero_compressed.webp" alt="Konvert Banner" width="100%" />
  </a>

  <h1>Konvert</h1>

  <p>
    <b>A fast, offline, right-click file converter and optimizer for Linux.</b><br>
    Works in Dolphin, Nemo, Thunar and Nautilus, and from the terminal.
  </p>

  <a href="https://enesehs.dev/konvert">
    <img src="https://img.shields.io/badge/Try_the_Interactive_Demo_%26_FAQ-enesehs.dev%2Fkonvert-007ebf?style=for-the-badge&logo=googlechrome&logoColor=white&labelColor=1a1a2e" alt="Interactive demo and FAQ" />
  </a>

  <br><br>

  [![CI](https://img.shields.io/github/actions/workflow/status/enesehs/konvert/build.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=CI)](https://github.com/enesehs/konvert/actions/workflows/build.yml)
  [![GitHub Release](https://img.shields.io/github/v/release/enesehs/konvert?style=for-the-badge&logo=github&color=3daee9)](https://github.com/enesehs/konvert/releases)
  [![AUR](https://img.shields.io/aur/version/konvert-bin?style=for-the-badge&logo=archlinux&color=1793d1)](https://aur.archlinux.org/packages/konvert-bin)
  [![License](https://img.shields.io/badge/License-GPL--3.0--or--later-2ecc71?style=for-the-badge)](https://www.gnu.org/licenses/gpl-3.0.html)
  [![Architecture diagram](https://gitdiagram.com/diagram-badge.svg)](https://gitdiagram.com/enesehs/konvert?utm_source=readme&utm_medium=badge)
  [![Ask DeepWiki](https://deepwiki.com/badge.svg)](https://deepwiki.com/enesehs/konvert)

  <br>

  **English** • [Türkçe](readme/README_tr.md)

  <p align="center">
    <a href="#quick-start">Quick Start</a> •
    <a href="#why-konvert">Why Konvert?</a> •
    <a href="#benchmarks">Benchmarks</a> •
    <a href="#screenshots">Screenshots</a> •
    <a href="#features">Features</a> •
    <a href="#installation">Installation</a> •
    <a href="#dependencies">Dependencies</a> •
    <a href="#cli-usage">CLI Usage</a> •
    <a href="#supported-formats">Formats</a> •
    <a href="#architecture">Architecture</a> •
    <a href="#security">Security</a>
  </p>

</div>

---

## How to Use?

https://github.com/user-attachments/assets/e20f2247-27bd-4273-85a9-958fb530db70

## Quick Start

Get up and running in seconds:

```bash
# 1. Install (Arch AUR, or download .deb / .rpm / AppImage from GitHub Releases)
yay -S konvert-bin

# 2. Convert or optimize any file instantly (CLI or right-click in file manager)
konvert -t webp photo.png

# 3. Open the native Qt6 & Breeze settings panel
konvert
```

---

## Why Konvert?

Built for Linux users who want one consistent right-click and CLI workflow instead of juggling online converters, single-purpose Dolphin service menus, GUI-only batch tools like Converseen, or ad-hoc `ffmpeg`/`magick` shell scripts:

* <img src="readme/icons/konvert-shield.svg" width="16" height="16" align="absmiddle" /> **Offline & Zero Telemetry:** Conversions run 100% locally with zero telemetry (network access occurs only if you explicitly run `--check-update`).
* <img src="readme/icons/konvert-layers.svg" width="16" height="16" align="absmiddle" /> **Four File Managers, One Config:** Consistent right-click integration for **KDE Dolphin** (including an optional native KF6 plugin), **Cinnamon Nemo**, **XFCE Thunar**, and **GNOME Nautilus**.
* <img src="readme/icons/konvert-zap.svg" width="16" height="16" align="absmiddle" /> **Parallel & Atomic by Default:** Rust + Rayon batch execution (`--jobs`), temporary `.part` atomic commits, collision avoidance (`_2`, `_3`), Trash-only `--delete-original`, and zero idle background daemon.
* <img src="readme/icons/konvert-compress.svg" width="16" height="16" align="absmiddle" /> **Target-Size Compression:** Two-pass H.264/AAC `.mp4` and image compression for upload limits (Discord 20 MiB, Email 25 MiB, or custom `--target-size`), plus `--skip-if-larger` enabled by default.
* <img src="readme/icons/konvert-document.svg" width="16" height="16" align="absmiddle" /> **Native UDF (UYAP) & Document Tools:** Direct Linux support for Turkish UYAP `.udf` and `.docx` files (pure-Rust text/table/HTML extraction, plus PDF export via LibreOffice) alongside PDF merge/split/reorder.
* <img src="readme/icons/konvert-monitor.svg" width="16" height="16" align="absmiddle" /> **Desktop-Native UX:** Live D-Bus progress notifications, visual conversion history with disk-savings tracking, and a lightweight Qt6 & Breeze settings panel.

<img src="readme/icons/konvert-globe.svg" width="16" height="16" align="absmiddle" /> *Explore full interactive comparison and feature deep-dives at [enesehs.dev/konvert](https://enesehs.dev/konvert).*

---

## Benchmarks

Measured on AMD Ryzen 7 7800X3D (8 cores / 16 threads) with [`scripts/benchmark.py`](scripts/benchmark.py).

### Batch Processing & Speedup (12.7 MB 4K `3840x2160` PNG)

| Operation | Mode | Output Size | Disk Saved | Bare Tool (Single) | Konvert (Single) | Konvert (Rayon `-j 8` ×50) |
|---|---|---|---|---|---|---|
| **JPEG XL (`.jxl`)** | `--lossless` | 12.4 MB | **2.4%** | 1.02 s (`cjxl`) | 1.02 s | **43.89 s** (~1.2× vs serial `cjxl`) |
| **WebP (`.webp`)** | `-q 85` | 849.2 KB | **93.5%** | 604 ms (`magick`) | 600 ms | **4.62 s** (~6.5× vs serial `magick`) |
| **JPEG (`.jpg`)** | `-q 90` | 2.2 MB | **82.3%** | 194 ms (`magick`) | **187 ms** (`image-rs`) | **1.52 s** (~6.2× vs serial) |
| **Unix Pipe (`-`)** | Stdin -> Stdout (1080p) | Stream | — | — | **152 ms** latency | — |

- **Direct Native Orchestration:** JPEG encoding runs in-memory via Rust's `image-rs` (`JpegEncoder`). WebP, JXL, video, audio, and documents invoke native tools directly (`magick`, `cjxl`, `ffmpeg`, `gs`) via POSIX `exec` without shell wrappers. Across 50 files, Rayon (`-j 8`) delivers ~6.2–6.5× batch throughput on single-threaded encoders (`cjxl` already parallelizes internally).
- **Low Footprint:** ~24–28 MB base RSS for the Rust core (zero Electron/JVM). Peak memory during 4K video transcoding or heavy PDF jobs is governed by FFmpeg and Ghostscript subprocesses.

*Reproduce throughput measurements locally anytime with `python3 scripts/benchmark.py`.*

---

## Screenshots

<div align="center">
  <sub><b>Desktop Right-Click Context Menu Integration</b></sub><br>
  <a href="assets/screenshots/screenshot_context_menu_compressed.webp">
    <img src="assets/screenshots/screenshot_context_menu_compressed.webp" alt="Desktop Context Menu Integration" width="90%" />
  </a>
</div>

<br>

<table align="center" width="100%">
  <tr>
    <td width="33.3%" align="center" valign="top">
      <sub><b>Image Conversion & Profiles</b></sub><br>
      <a href="assets/screenshots/screenshot_conver_image_compressed.webp">
        <img src="assets/screenshots/screenshot_conver_image_compressed.webp" alt="Image Conversion UI" width="100%" />
      </a>
    </td>
    <td width="33.3%" align="center" valign="top">
      <sub><b>Video Conversion & Presets</b></sub><br>
      <a href="assets/screenshots/screenshot_convert_video_compressed.webp">
        <img src="assets/screenshots/screenshot_convert_video_compressed.webp" alt="Video Conversion UI" width="100%" />
      </a>
    </td>
    <td width="33.3%" align="center" valign="top">
      <sub><b>Qt6 & Breeze Settings</b></sub><br>
      <a href="assets/screenshots/screenshot_settings_compressed.webp">
        <img src="assets/screenshots/screenshot_settings_compressed.webp" alt="Settings UI" width="100%" />
      </a>
    </td>
  </tr>
</table>

<table align="center" width="100%">
  <tr>
    <td width="50%" align="center" valign="top">
      <sub><b>Conversion History & Disk Savings</b></sub><br>
      <a href="assets/screenshots/screenshot_history_compressed.webp">
        <img src="assets/screenshots/screenshot_history_compressed.webp" alt="History & Previews" width="100%" />
      </a>
    </td>
    <td width="50%" align="center" valign="top">
      <sub><b>KDE Developer About Dialog</b></sub><br>
      <a href="assets/screenshots/screenshot_about_compressed.webp">
        <img src="assets/screenshots/screenshot_about_compressed.webp" alt="About Dialog" width="100%" />
      </a>
    </td>
  </tr>
</table>

---

## Features

| Feature | Description |
|---|---|
| <img src="readme/icons/konvert-layers.svg" width="16" height="16" align="absmiddle" /> **Multi-Desktop Integration** | Separated context actions for Photos, Videos, Audio, and Documents without MIME-type pollution across Dolphin, Nemo, Thunar, and Nautilus. |
| <img src="readme/icons/konvert-zap.svg" width="16" height="16" align="absmiddle" /> **Parallel Native Orchestrator** | Rust + Rayon multi-threaded batch scheduling (`--jobs`), direct POSIX `exec` pipelines, and LTO-optimized release binaries. |
| <img src="readme/icons/konvert-compress.svg" width="16" height="16" align="absmiddle" /> **Preset Profiles** | Built-in presets (`web`, `balanced`, `archive`, `lossless`) plus custom profile creation (`--save-profile <name>`) saved in `config.toml`. |
| <img src="readme/icons/konvert-terminal.svg" width="16" height="16" align="absmiddle" /> **Unix Pipeline (`-`)** | Direct stdin/stdout streaming with automatic magic-byte format identification for shell pipelines. |
| <img src="readme/icons/konvert-shield.svg" width="16" height="16" align="absmiddle" /> **Atomic Data Safety** | All file writes use temporary `.part` files with atomic commits, collision avoidance (`_2`, `_3`), and optional `.bak` backups (`--backup`). |
| <img src="readme/icons/konvert-image.svg" width="16" height="16" align="absmiddle" /> **Next-Gen Image Formats** | Native support for JPEG XL (`.jxl`), AVIF, QOI, WebP, HEIC, ICO, BMP, TIFF, GIF, and raster-to-SVG contour tracing via `potrace` (with automatic bitmap embed fallback). |
| <img src="readme/icons/konvert-document.svg" width="16" height="16" align="absmiddle" /> **Document & PDF Tools** | Direct UDF (UYAP) and DOCX to PDF/TXT conversions with structural table and header extraction, plus multi-image PDF merge. |
| <img src="readme/icons/konvert-globe.svg" width="16" height="16" align="absmiddle" /> **Multi-Language (i18n)** | CLI, `--doctor`, and core engine errors localized in 9 languages (`--lang <code>`: EN, TR, DE, FR, ES, IT, RU, ZH, JA); Qt6 Settings GUI localized in **6 languages (EN, TR, DE, FR, ES, RU)** with a 9-language selector. |

---

## Installation

[![Packaging status](https://repology.org/badge/vertical-allrepos/konvert.svg)](https://repology.org/project/konvert/versions)

### Method 1: Arch Linux / AUR (Recommended)

```bash
# Prebuilt binary (fastest)
yay -S konvert-bin

# Or build from source
yay -S konvert

# (paru works the same way: paru -S konvert-bin)

# Or build locally from PKGBUILD:
cd packaging
makepkg -si
```

### Method 2: Debian / Ubuntu (`.deb` Package)

Download the `.deb` release package from [GitHub Releases](https://github.com/enesehs/konvert/releases/latest) or build it locally:

```bash
# Install downloaded package:
sudo dpkg -i konvert_*.deb
sudo apt-get install -f

# Or build from repository:
./packaging/build-deb.sh
```

### Method 3: Fedora / openSUSE (`.rpm` Package)

Download the `.rpm` release package from [GitHub Releases](https://github.com/enesehs/konvert/releases/latest) or build it locally:

```bash
# Fedora / RHEL-based:
sudo dnf install ./konvert-*.rpm

# openSUSE:
sudo zypper install ./konvert-*.rpm

# Or build from repository:
./packaging/build-rpm.sh
```

### Method 4: Portable AppImage

Download the latest `.AppImage` from the [Releases page](https://github.com/enesehs/konvert/releases/latest), then make it executable and run it:

```bash
chmod +x Konvert-*.AppImage
./Konvert-*.AppImage

# Or build the AppImage yourself:
./packaging/build-appimage.sh
```

### Method 5: Flatpak (Local Build from Manifest)

```bash
flatpak-builder --user --install --force-clean build-dir packaging/io.github.enesehs.konvert.json
```

### Method 6: Local Build from Source

```bash
git clone https://github.com/enesehs/konvert.git
cd konvert
./scripts/install.sh
```

### Alternative: Script Installer (Inspect Before Running)

For distros without a native package above, you can download, inspect, and verify the script before running it. The script hosted at `enesehs.dev/konvert/install.sh` is published directly from [`docs/public/install.sh`](docs/public/install.sh) in this repository (which fetches the SHA-256 checksummed release tarball and runs the same installation steps as [`scripts/install.sh`](scripts/install.sh)):

```bash
curl -fsSL https://enesehs.dev/konvert/install.sh -o /tmp/install.sh
curl -fsSL https://enesehs.dev/konvert/install.sh.sha256 -o /tmp/install.sh.sha256
(cd /tmp && sha256sum -c install.sh.sha256)
less /tmp/install.sh
bash /tmp/install.sh
```

---

## Dependencies

Konvert handles JPEG encoding (`image-rs`), `.srt`/`.vtt` subtitles, `.udf`/`.docx` → `.txt`/`.html` extraction, and QR decoding in pure Rust, and delegates other formats to standard system tools. Run `konvert --doctor` anytime to check what is installed on your machine.

| Tool / Package | Status | Used For |
|---|---|---|
| `ffmpeg` / `ffprobe` | **Required** | Video & audio transcoding, target-size compression, GIF, audio normalization |
| `imagemagick` (`magick`) | **Required** | Image conversions, rotate/flip, resize, EXIF strip |
| `qt6-base`, `qt6-svg` | **Required (GUI)** | Native Qt6 & Breeze Settings / Quick Convert / Batch Queue UI |
| `ghostscript` (`gs`), `poppler` (`pdftoppm`), `qpdf` | Optional | PDF compression, page rendering, split & reorder (bypasses Ubuntu's restricted ImageMagick PDF policy) |
| `libreoffice` (`soffice`) | Optional | `.docx` and `.udf` (UYAP) → `.pdf` rendering |
| `libjxl` (`cjxl`/`djxl`) | Optional | JPEG XL encoding & decoding |
| `potrace`, `oxipng` | Optional | Raster-to-SVG vector tracing and lossless PNG optimization |
| `python-nautilus` | Optional | Dynamic cascading submenus in GNOME Files (Nautilus) |
| `kio`, `kcoreaddons` (KF6) | Optional | Native KDE Plasma 6 Dolphin nested hover plugin (`dolphin-plugin/`) |

---

## CLI Usage

Common examples (run `konvert --help` or `man konvert` for the complete flag reference):

```bash
konvert -t webp -q 85 photo.png                   # Convert image with explicit quality
konvert -t jxl --lossless photo.png               # Lossless JPEG XL
konvert -t discord_20mb video.mp4                 # Two-pass compress video to fit 20 MiB
konvert --target-size 15MB video.mp4              # Custom target size
konvert --rotate 90 photo.jpg                     # Rotate (90/180/270) or --flip horizontal|vertical
konvert --merge-pdf p1.png p2.jpg                 # Merge images into a PDF (--split-pdf / --pdf-pages also supported)
konvert -t pdf document.udf                       # Convert UYAP UDF (or DOCX) to PDF (-t txt for pure-Rust text)
konvert -t webp -j 4 --skip-if-larger *.png       # Parallel batch; skip if output is not smaller
konvert --target-image webp --target-video mp4 *  # Route mixed media types in one batch
cat photo.png | konvert -t webp - > out.webp      # Unix stdin/stdout pipe
konvert --quick-convert photo.png video.mp4       # Open one-shot "Convert with Options..." Qt6 dialog
konvert --doctor                                  # Verify external tools, GPU encoders, and desktop integration
konvert                                           # Open Qt6 Settings GUI
```

> [!NOTE]
> **Opt-in Watch Mode (`--watch`):** Konvert runs **zero background daemon by default**. `--watch <DIR>` is an opt-in foreground watcher (with 2-poll size/mtime stability checks and input/output deduplication). If you want automatic background watching on login, create a user unit at `~/.config/systemd/user/konvert-watch.service`:
> ```ini
> [Unit]
> Description=Konvert Watch Folder
>
> [Service]
> ExecStart=/usr/bin/konvert --watch %h/Downloads/Convert --watch-interval 1500 -t webp --skip-if-larger
> Restart=on-failure
>
> [Install]
> WantedBy=default.target
> ```
> Then enable it with `systemctl --user enable --now konvert-watch.service`.

---

## Supported Formats

| Category | Input Formats | Target Formats | Engine Capabilities |
|---|---|---|---|
| <img src="readme/icons/konvert-image.svg" width="16" height="16" align="absmiddle" /> **Photos** | PNG, JPG, JPEG, WebP, AVIF, JXL, SVG, BMP, ICO, TIFF, QOI, HEIC, HEIF, GIF | WebP, PNG, JPG, SVG, ICO, HEIC, BMP, AVIF, JXL, TIFF, QOI | EXIF Auto-Orientation, EXIF Stripping, Rotate (90°/180°/270°) & Flip, 50% & 1080p Resizing, Multi-Image PDF Merge, Potrace SVG Vector Tracing, Offline QR Code Decode |
| <img src="readme/icons/konvert-video.svg" width="16" height="16" align="absmiddle" /> **Videos** | MP4, MKV, WebM, AVI, MOV, FLV, TS, WMV, M4V, 3GP, 3G2 | MP4, MKV, WebM, AV1, 3GP, GIF | Discord 20 MB, Email 25 MB, Custom Target Sizing, Lossless Metadata Stripping, Lossless Video Mute (`remove-audio`), Frame & Audio Extraction, Two-Pass GIF |
| <img src="readme/icons/konvert-audio.svg" width="16" height="16" align="absmiddle" /> **Audio** | MP3, WAV, FLAC, OGG, Opus, AAC, M4A, WMA, AIFF | MP3, WAV, FLAC, OGG, Opus, AAC, M4A | Configurable Bitrates (`128k` to `320k`), EBU R128 (`-16 LUFS`) Normalization, Lossless Metadata Stripping, Waveform Video (MP4) Generation |
| <img src="readme/icons/konvert-document.svg" width="16" height="16" align="absmiddle" /> **Documents** | UDF (UYAP), DOCX, PDF | PDF, PNG, JPG, TXT, HTML | Multi-DPI Page Rendering (36-1200 DPI), Ghostscript Optimization, PDF Split & Page Reorder (`qpdf`/`pdfseparate`/`gs`), DOCX/UDF Table, Text & HTML Extraction |
| <img src="readme/icons/konvert-terminal.svg" width="16" height="16" align="absmiddle" /> **Subtitles** | SRT, VTT | TXT, SRT, VTT | Pure-Rust Subtitle Format Conversion and Clean Plain-Text Extraction (Cue, Timestamp & Tag Stripping) |

---

## Architecture

[![Architecture diagram of enesehs/konvert](https://gitdiagram.com/enesehs/konvert/diagram.png)](https://gitdiagram.com/enesehs/konvert?utm_source=readme&utm_medium=picture)

**Why Rust + Qt6/Breeze?** The CLI and file-manager orchestrator are written in Rust for fast startup, zero idle memory, safe process/signal management, and atomic I/O. The optional settings/history UI uses native Qt6 Widgets so it inherits KDE Plasma's Breeze theme, palette, HiDPI scaling, and desktop feel without bundling Electron or a web runtime. On KDE Plasma 6, an optional native `KAbstractFileItemActionPlugin` (`dolphin-plugin/`) provides live nested hover submenus (`Konvert ▸ Rotate & Flip ▸ ...`) with automatic `.desktop` ServiceMenu fallback on other setups.

> [!NOTE]
> **Target-Size Units & Container Behavior:** Size flags (`--target-size`, `discord_20mb`, `email_25mb`) use binary 1024-based units (`KB/KiB = 1024`, `MB/MiB = 1024^2`, `GB/GiB = 1024^3`) to match platform upload limits. Target-size video compression outputs H.264 + AAC in an `.mp4` (`+faststart`) container for universal playback across Discord, email clients, and browsers.

---

## Security

Konvert is engineered around a zero-telemetry, 100% offline security posture. Because conversions delegate to system-level external tools for specific formats, users and system administrators should be aware of the following security considerations:

* **External Engine Delegates:** Complex document and vector conversions delegate to system binaries (`ghostscript` for PostScript/PDF rasterization, `imagemagick` for format negotiation, and `libreoffice` for DOCX/UDF rendering). When processing untrusted files from external sources, system administrators should ensure security patches are applied and ImageMagick security policies (`/etc/ImageMagick-7/policy.xml`) restrict vulnerable legacy coders.
* **Input Sanitization & Injection Prevention:** Konvert does not execute commands through a shell interpreter (`sh -c`). All external processes are invoked via direct POSIX `exec` arrays with strictly validated file paths, preventing command injection vulnerabilities.
* **Denial of Service (DoS) Guards:** XML document extraction (UDF, DOCX) enforces a strict 50 MB decompression limit to prevent zip-bomb attacks.
* **System Diagnostics:** Run `konvert --doctor` at any time to verify the status, path, and version of all external delegate binaries.
* **Vulnerability Reporting:** See [`SECURITY.md`](SECURITY.md) for our supported versions and private vulnerability reporting process.

---

## Known Issues

- **KDE Frameworks KIO 6.29.0 (Bug 524239):** On systems running KDE Frameworks / KIO `6.29.0` (before `6.30`), Dolphin submenu rendering or Trash operations may trigger [KDE Bug 524239](https://bugs.kde.org/show_bug.cgi?id=524239). As a menu workaround, enable `context_menu.dolphin_flat_menu = true` in `config.toml` (or toggle **Flatten Dolphin submenu** in **Settings -> Desktop Integration**), and upgrade to KDE Frameworks >= `6.30` when available.

---

## Roadmap

Completed releases and detailed release notes are tracked in [`CHANGELOG.md`](CHANGELOG.md).

### v0.7.0 (Planned)
- [ ] Qt6 Settings GUI localization for remaining selector languages (`it`, `zh`, `ja`).
- [ ] Configurable Discord target-size limit in `config.toml` and additional `ffmpeg` path/protocol hardening.
- [ ] Optional drag-and-drop batch staging tab and preset editor in `konvert-settings`.
- [ ] Additional lossless PDF page rotation/watermark utilities and hardware-accelerated `AV1` / `HEVC` preset tuning.

---

## Contributing

Contributions are welcome and appreciated! Please read [`CONTRIBUTING.md`](CONTRIBUTING.md) before submitting changes.

### Contribution Rules

- **Error Handling & Safety:** No `.unwrap()` or `.expect()` in production Rust code; no `sh -c` shell execution (use direct `Command` arg arrays); keep all file writes atomic (`.part` / `.bak`).
- **Offline Guarantee:** Zero telemetry; conversions must stay 100% offline.
- **Quality Gates:** All PRs must pass formatting, lints, and tests with zero warnings:
  - `cargo fmt -- --check`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo test`
  - Qt6 GUI changes must also build cleanly via `cmake -B gui/build -S gui -DCMAKE_BUILD_TYPE=Release && cmake --build gui/build`.

### Workflow

1. Fork the repository.
2. Create your feature branch (`git checkout -b feat/amazing-feature`).
3. Commit your changes using Conventional Commits (`git commit -m 'feat: add amazing feature'`).
4. Run the checks above and ensure everything passes.
5. Push to your branch (`git push origin feat/amazing-feature`) and open a **Pull Request**.

### Contributors

[![Contributors](https://contrib.rocks/image?repo=enesehs/konvert)](https://github.com/enesehs/konvert/graphs/contributors)

---

## License

This project is licensed under the **GNU General Public License v3.0 or later (GPL-3.0-or-later)**. See the [LICENSE](LICENSE) file for details.

---

<div align="center">
  <b>Developer:</b> <a href="https://github.com/enesehs">enesehs</a> &bull;
  <b>Website:</b> <a href="https://enesehs.dev">https://enesehs.dev</a>
</div>
