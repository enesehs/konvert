<div align="center">

  <a href="https://enesehs.dev/konvert">
    <img src="docs/media/hero.webp" alt="Konvert Banner" width="100%" />
  </a>

  <h1>Konvert</h1>

  <p>
    <b>A fast, offline, right-click file converter and optimizer for Linux.</b><br>
    Works in Dolphin, Nemo, Thunar and Nautilus, and from the terminal.
  </p>

  <br><br>

  [![CI](https://img.shields.io/github/actions/workflow/status/enesehs/konvert/build.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=CI)](https://github.com/enesehs/konvert/actions/workflows/build.yml)
  [![GitHub Release](https://img.shields.io/github/v/release/enesehs/konvert?style=for-the-badge&logo=github&color=3daee9)](https://github.com/enesehs/konvert/releases)
  [![AUR](https://img.shields.io/aur/version/konvert-bin?style=for-the-badge&logo=archlinux&color=1793d1)](https://aur.archlinux.org/packages/konvert-bin)
  [![License](https://img.shields.io/badge/License-GPL--3.0--or--later-2ecc71?style=for-the-badge)](https://www.gnu.org/licenses/gpl-3.0.html)
  [![Downloads](https://img.shields.io/github/downloads/enesehs/konvert/total?style=for-the-badge&logo=github&color=3daee9&label=Downloads)](https://github.com/enesehs/konvert/releases)

  <br>

  **English** • [Türkçe](docs/README.tr.md)

  <p align="center">
    <a href="#quick-start">Quick Start</a> •
    <a href="#screenshots">Screenshots</a> •
    <a href="#why-konvert">Why Konvert?</a> •
    <a href="#features">Features</a> •
    <a href="#supported-formats">Formats</a> •
    <a href="#cli-usage">CLI Usage</a> •
    <a href="#installation">Installation</a> •
    <a href="#dependencies">Dependencies</a> •
    <a href="#benchmarks">Benchmarks</a> •
    <a href="#architecture">Architecture</a> •
    <a href="#security">Security</a> •
    <a href="#known-issues">Known Issues</a> •
    <a href="#roadmap">Roadmap</a> •
    <a href="#contributing">Contributing</a>
  </p>

</div>

---

> [!TIP]
> **v0.6.3 Performance Jump (vs. v0.6.2):** **26.9× faster** 1080p PNG → AVIF (`2075 ms → 77 ms` via hybrid `avifenc`), **1.65× faster** 8-file batch BMP (`67 ms → 41 ms`), **1.44× faster** 1080p BMP (`29 ms → 20 ms`), and **1.26× faster** 1080p ICO (`28 ms → 22 ms`) via direct in-memory `image-rs` encoders, PATH lookup caching, and per-job thread budgeting. See [Benchmarks](#benchmarks) for details.

## Konvert Promo!

https://github.com/user-attachments/assets/13458754-f370-4913-8db4-10b4dd90179d

## Quick Start

Install via your distro's package manager (see [Installation](#installation) for AppImage, Flatpak, and source builds), verify your tools & right-click menus, and convert:

```bash
# 1. Install
yay -S konvert-bin                   # Arch Linux / AUR
# sudo apt install ./konvert_*.deb   # Debian / Ubuntu (from GitHub Releases)
# sudo dnf install ./konvert-*.rpm   # Fedora / openSUSE (from GitHub Releases)

# 2. Verify external tools & file-manager right-click integration (or run: konvert --install-all)
konvert --doctor

# 3. Convert from the terminal or right-click any file in Dolphin / Nemo / Thunar / Nautilus
konvert -t webp photo.png

# 4. Open the native Qt6 & Breeze settings panel
konvert
```

---

## Screenshots

<p align="center">
  <sub><b>Desktop Right-Click Context Menu Integration</b></sub><br>
  <a href="docs/media/screenshots/screenshot_context_menu_compressed.webp">
    <img src="docs/media/screenshots/screenshot_context_menu_compressed.webp" alt="Desktop Context Menu Integration" width="90%" />
  </a>
</p>

<p align="center">
  <a href="docs/media/screenshots/screenshot_conver_image_compressed.webp" title="Image Conversion & Profiles">
    <img src="docs/media/screenshots/screenshot_conver_image_compressed.webp" alt="Image Conversion & Profiles" width="280" />
  </a>
  <a href="docs/media/screenshots/screenshot_convert_video_compressed.webp" title="Video Conversion & Presets">
    <img src="docs/media/screenshots/screenshot_convert_video_compressed.webp" alt="Video Conversion & Presets" width="280" />
  </a>
  <a href="docs/media/screenshots/screenshot_settings_compressed.webp" title="Qt6 & Breeze Settings">
    <img src="docs/media/screenshots/screenshot_settings_compressed.webp" alt="Qt6 & Breeze Settings" width="280" />
  </a>
  <br>
  <a href="docs/media/screenshots/screenshot_history_compressed.webp" title="Conversion History & Disk Savings">
    <img src="docs/media/screenshots/screenshot_history_compressed.webp" alt="Conversion History & Disk Savings" width="280" />
  </a>
  <a href="docs/media/screenshots/screenshot_about_compressed.webp" title="KDE Developer About Dialog">
    <img src="docs/media/screenshots/screenshot_about_compressed.webp" alt="KDE Developer About Dialog" width="280" />
  </a>
</p>

<p align="center">
  <sub><i>Click any screenshot to view full size: Image Profiles • Video Presets • Qt6 Settings • Conversion History • About Dialog</i></sub>
</p>

---

## Why Konvert?

Built for Linux users who want one consistent right-click and CLI workflow instead of juggling online converters, single-purpose Dolphin service menus, GUI-only batch tools like Converseen, or ad-hoc `ffmpeg`/`magick` shell scripts:

* <img src="docs/media/icons_readme/konvert-shield.svg" width="16" height="16" align="absmiddle" /> **Offline & Zero Telemetry:** Conversions run 100% locally with zero telemetry (network access occurs only if you explicitly run `--check-update`).
* <img src="docs/media/icons_readme/konvert-layers.svg" width="16" height="16" align="absmiddle" /> **Four File Managers, One Config:** Consistent right-click integration for **KDE Dolphin** (including an optional native KF6 plugin), **Cinnamon Nemo**, **XFCE Thunar**, and **GNOME Nautilus**.
* <img src="docs/media/icons_readme/konvert-zap.svg" width="16" height="16" align="absmiddle" /> **Parallel & Atomic by Default:** Rust + Rayon batch execution (`--jobs`), temporary `.part` atomic commits, collision avoidance (`_2`, `_3`), Trash-only `--delete-original`, and zero idle background daemon.
* <img src="docs/media/icons_readme/konvert-compress.svg" width="16" height="16" align="absmiddle" /> **Size-Aware Target Compression:** Two-pass H.264/AAC `.mp4` and image compression for upload limits (`discord` configurable in `config.toml`, default `10MB` with upload headroom; `email_25mb` at 25 MiB; or custom `--target-size`). `--skip-if-larger` is enabled by default, automatically discarding larger compression outputs while following `general.larger_convert_policy` (`ask`/`keep`/`skip`) on format conversions.
* <img src="docs/media/icons_readme/konvert-monitor.svg" width="16" height="16" align="absmiddle" /> **Desktop-Native UX:** Live D-Bus progress notifications, visual conversion history with disk-savings tracking, and a lightweight Qt6 & Breeze settings panel (plus a one-shot `--quick-convert` dialog).

<img src="docs/media/icons_readme/konvert-globe.svg" width="16" height="16" align="absmiddle" /> *Explore full interactive comparison and feature deep-dives at [enesehs.dev/konvert](https://enesehs.dev/konvert).*

---

## Features

| Feature | Description |
|---|---|
| <img src="docs/media/icons_readme/konvert-compress.svg" width="16" height="16" align="absmiddle" /> **Preset Profiles & Auto-Strip** | Built-in presets (`web`, `balanced`, `archive`, `lossless`) plus custom profile creation (`--save-profile <name>`) in `config.toml`, alongside `--auto-strip-metadata` (`general.auto_strip_metadata`) to strip EXIF, GPS, and container tags automatically. |
| <img src="docs/media/icons_readme/konvert-terminal.svg" width="16" height="16" align="absmiddle" /> **Unix Pipeline (`-`)** | Stdin/stdout pipeline support with automatic magic-byte format identification (buffered up to 512 MiB in private `0600` temporary files for shell pipelines). |
| <img src="docs/media/icons_readme/konvert-layers.svg" width="16" height="16" align="absmiddle" /> **Cross-Directory Queue & Watch Mode** | Persistent `flock`-safe batch queue (`--batch-add`, `--batch-remove`, `--batch-open`) and opt-in foreground `--watch <DIR>` folder automation. |
| <img src="docs/media/icons_readme/konvert-document.svg" width="16" height="16" align="absmiddle" /> **Native UDF (UYAP) & Document Tools** | Native Linux support for Turkish UYAP `.udf` and `.docx` files: pure-Rust text/table/HTML extraction, LibreOffice `.pdf` export, Ghostscript compression, and PDF merge, split, and reorder (`--merge-pdf`, `--split-pdf`, `--pdf-pages`). |
| <img src="docs/media/icons_readme/konvert-globe.svg" width="16" height="16" align="absmiddle" /> **Multi-Language (i18n)** | CLI, `--doctor`, core engine errors, Qt6 Settings GUI, and desktop context menus localized in **9 languages (`--lang <code>`: EN, TR, DE, FR, ES, IT, RU, ZH, JA)**. |

---

## Supported Formats

| Category | Input Formats | Target Formats | Engine Capabilities |
|---|---|---|---|
| <img src="docs/media/icons_readme/konvert-image.svg" width="16" height="16" align="absmiddle" /> **Photos** | PNG, JPG, JPEG, WebP, AVIF, JXL, SVG, BMP, ICO, TIFF, QOI, HEIC, HEIF, GIF | WebP, PNG, JPG, SVG, ICO, HEIC, BMP, AVIF, JXL, TIFF, QOI | EXIF Auto-Orientation, EXIF Stripping (`--strip-metadata` / `--auto-strip-metadata`), Rotate (90°/180°/270°) & Flip, 50% & 1080p Resizing, Multi-Image PDF Merge, Potrace SVG Vector Tracing, Offline QR Code Decode |
| <img src="docs/media/icons_readme/konvert-video.svg" width="16" height="16" align="absmiddle" /> **Videos** | MP4, MKV, WebM, AVI, MOV, FLV, TS, WMV, M4V, 3GP, 3G2 | MP4, MKV, WebM, AV1 (SVT-AV1), 3GP, GIF | Discord (configurable, default `10MB`), Email 25 MiB, Custom Target Sizing, Lossless Metadata Stripping, Lossless Video Mute (`remove-audio`), Frame & Audio Extraction, Two-Pass GIF |
| <img src="docs/media/icons_readme/konvert-audio.svg" width="16" height="16" align="absmiddle" /> **Audio** | MP3, WAV, FLAC, OGG, Opus, AAC, M4A, WMA, AIFF | MP3, WAV, FLAC, OGG, Opus, AAC, M4A | Configurable Bitrates (`128k` to `320k`), EBU R128 (`-16 LUFS`) Normalization, Lossless Metadata Stripping, Waveform Video (MP4) Generation |
| <img src="docs/media/icons_readme/konvert-document.svg" width="16" height="16" align="absmiddle" /> **Documents** | UDF (UYAP), DOCX, PDF | PDF, PNG, JPG, TXT, HTML | Multi-DPI Page Rendering (36-1200 DPI), Ghostscript Optimization, PDF Split & Page Reorder (`qpdf`/`pdfseparate`/`gs`), DOCX/UDF Table, Text & HTML Extraction |
| <img src="docs/media/icons_readme/konvert-terminal.svg" width="16" height="16" align="absmiddle" /> **Subtitles** | SRT, VTT | TXT, SRT, VTT | Pure-Rust Subtitle Format Conversion and Clean Plain-Text Extraction (Cue, Timestamp & Tag Stripping) |

---

## CLI Usage

<p align="center">
  <img src="docs/media/cli_demo.webp" alt="Konvert CLI Demo" width="85%" />
</p>

Common examples (run `konvert --help` or `man konvert` for the complete flag reference; tape source in [`docs/media/demo.tape`](docs/media/demo.tape)):

```bash
konvert -t webp -q 85 photo.png                      # Convert image with explicit quality
konvert -t jxl --lossless photo.png                  # Lossless JPEG XL
konvert -t discord video.mp4                         # Two-pass compress video for Discord (default 10 MB; configurable)
konvert --target-size 15MB video.mp4                 # Custom target size (1024-based MiB)
konvert -t webp --auto-strip-metadata photo.jpg      # Strip EXIF/GPS/container tags during conversion
konvert --rotate 90 photo.jpg                        # Rotate (90/180/270) or --flip horizontal|vertical
konvert --merge-pdf p1.png p2.jpg                    # Merge images into a PDF (--split-pdf / --pdf-pages also supported)
konvert -t pdf document.udf                          # Convert UYAP UDF (or DOCX) to PDF (-t txt for pure-Rust text)
konvert -t webp -j 4 --no-skip-if-larger *.png       # Parallel batch; keep larger outputs (--skip-if-larger is on by default)
konvert --target-image webp --target-video mp4 -- *  # Route mixed media types safely in one batch
cat photo.png | konvert -t webp - > out.webp         # Unix stdin/stdout pipeline
konvert --quick-convert photo.png video.mp4          # Open one-shot "Convert with Options..." Qt6 dialog
konvert --doctor                                     # Verify external tools, libheif codecs, GPU encoders, and desktop integration
konvert                                              # Open Qt6 Settings GUI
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

Download the `.deb` release package from [GitHub Releases](https://github.com/enesehs/konvert/releases/latest) or build it locally (requires `dpkg-deb` and pre-built `target/release/konvert` and `gui/build/konvert-settings` binaries):

```bash
# Install downloaded package (automatically resolves dependencies):
sudo apt install ./konvert_*.deb

# Or build from repository (build Rust CLI + Qt6 GUI first):
cargo build --release --locked
cmake -B gui/build -S gui -GNinja -DCMAKE_BUILD_TYPE=Release && ninja -C gui/build
./packaging/build-deb.sh
```

### Method 3: Fedora / openSUSE (`.rpm` Package)

Download the `.rpm` release package from [GitHub Releases](https://github.com/enesehs/konvert/releases/latest) or build it locally (requires `rpm` / `rpm-build` and pre-built `target/release/konvert` and `gui/build/konvert-settings` binaries):

```bash
# Fedora / RHEL-based:
sudo dnf install ./konvert-*.rpm

# openSUSE:
sudo zypper install ./konvert-*.rpm

# Or build from repository (build Rust CLI + Qt6 GUI first):
cargo build --release --locked
cmake -B gui/build -S gui -GNinja -DCMAKE_BUILD_TYPE=Release && ninja -C gui/build
./packaging/build-rpm.sh
```

> [!TIP]
> **Post-install verification:** Native packages register file-manager context menus automatically. Run `konvert --doctor` to verify detected tools and menus, or `konvert --install-all` to register/refresh right-click actions for your desktop environment.

<details>
<summary><b>More installation methods (AppImage, Flatpak, Build from Source, Script Installer)</b></summary>

#### Method 4: Portable AppImage

Download the latest `.AppImage` from the [Releases page](https://github.com/enesehs/konvert/releases/latest), make it executable, and run it (note: portable AppImage runs standalone; use a native package or `konvert --install-all` for system-wide right-click menus):

```bash
chmod +x Konvert-*.AppImage
./Konvert-*.AppImage

# Or build the AppImage yourself:
./packaging/build-appimage.sh
```

#### Method 5: Flatpak (Local Build from Manifest)

```bash
flatpak-builder --user --install --force-clean build-dir packaging/io.github.enesehs.konvert.json
```

#### Method 6: Local Build from Source

```bash
git clone https://github.com/enesehs/konvert.git
cd konvert
./scripts/install.sh
```

#### Alternative: Script Installer (Inspect Before Running)

For distros without a native package above, download and verify the SHA-256 checksum first. The script is hosted directly from [`scripts/web-install.sh`](scripts/web-install.sh) on `main` (fetches the SHA-256 checksummed release tarball and runs the same steps as [`scripts/install.sh`](scripts/install.sh)):

```bash
# 1. Download and verify checksum
curl -fsSL https://raw.githubusercontent.com/enesehs/konvert/main/scripts/web-install.sh -o /tmp/web-install.sh
curl -fsSL https://raw.githubusercontent.com/enesehs/konvert/main/scripts/web-install.sh.sha256 -o /tmp/web-install.sh.sha256
(cd /tmp && sha256sum -c web-install.sh.sha256)

# 2. Inspect before running (optional: less /tmp/web-install.sh), then install
bash /tmp/web-install.sh
```

</details>

---

## Dependencies

Konvert handles JPEG encoding (`image-rs`), `.srt`/`.vtt` subtitles, `.udf`/`.docx` → `.txt`/`.html` extraction, and QR decoding in pure Rust, and delegates other formats to standard system tools. Run `konvert --doctor` anytime to check what is installed on your machine.

| Tool / Package | Status | Used For |
|---|---|---|
| `ffmpeg` / `ffprobe` | **Required (Video & Audio)** | Video & audio transcoding, target-size compression, GIF, audio normalization |
| `imagemagick` (`magick`) | **Required (Images, except JPEG)** | Image conversions, rotate/flip, resize, EXIF strip (HEIC/AVIF requires `libheif` delegate, checked by `konvert --doctor`) |
| `qt6-base`, `qt6-svg` | **Required (GUI)** | Native Qt6 & Breeze Settings / Quick Convert / Batch Queue UI |
| `ghostscript` (`gs`), `poppler` (`pdftoppm`), `qpdf` | Optional | PDF compression, page rendering, split & reorder (bypasses Ubuntu's restricted ImageMagick PDF policy) |
| `libreoffice` (`soffice`) | Optional | `.docx` and `.udf` (UYAP) → `.pdf` rendering |
| `libjxl` (`cjxl`/`djxl`) | Optional | JPEG XL encoding & decoding |
| `potrace`, `oxipng` | Optional | Raster-to-SVG vector tracing and lossless PNG optimization |
| `python-nautilus` | Optional | Dynamic cascading submenus in GNOME Files (Nautilus) |
| `kio`, `kcoreaddons` (KF6) | Optional | Native KDE Plasma 6 Dolphin nested hover plugin (`integration/kde/`) |

---

## Benchmarks

Measured on AMD Ryzen 7 7800X3D (8 cores / 16 threads) with [`scripts/qa/benchmark.py`](scripts/qa/benchmark.py) (batch column passes `-j 8` explicitly; default `--jobs` is `4`).

| Operation | Mode | Output Size | Disk Saved | Bare Tool (Single) | Konvert (Single) | Konvert (Rayon `-j 8` ×50) |
|---|---|---|---|---|---|---|
| **JPEG XL (`.jxl`)** | `--lossless` | 12.4 MiB | **2.4%** | 1.02 s (`cjxl`) | 1.02 s | **43.89 s** (~1.2× vs serial `cjxl`) |
| **WebP (`.webp`)** | `-q 85` | 849.2 KiB | **93.5%** | 604 ms (`magick`) | 600 ms | **4.62 s** (~6.5× vs serial `magick`) |
| **JPEG (`.jpg`)** | `-q 90` | 2.2 MiB | **82.3%** | 194 ms (`magick`) | **187 ms** (`image-rs`) | **1.52 s** (~6.2× vs serial) |
| **Unix Pipe (`-`)** | Stdin -> Stdout (1080p) | Stream | — | — | **152 ms** latency | — |

- **Native In-Memory & Subprocess Execution:** JPEG, BMP, and ICO encoding run in-memory via Rust's `image-rs` (`JpegEncoder`, BMP/ICO encoders). AVIF prefers native threaded `avifenc` (`-j`) before ImageMagick `libheif` and pure-Rust `rav1e`; WebP uses `cwebp -mt` when installed; JXL, video, audio, and documents invoke native tools (`magick`, `cjxl`, `ffmpeg`, `gs`) via POSIX `exec` argument arrays with a PATH-aware lookup cache and per-job thread budgeting (`per_job_threads()`). Across 50 4K PNGs (`12.7 MiB` `3840x2160`), Rayon (`-j 8`) delivers ~6.2–6.5× throughput on single-threaded encoders (`cjxl` already parallelizes internally).
- **Low Footprint:** ~24–28 MiB base RSS for the Rust core (zero Electron/JVM). Peak memory during 4K video transcoding or heavy PDF jobs is governed by FFmpeg and Ghostscript subprocesses.

#### v0.6.2 → v0.6.3 Speedup Comparison (1080p, headless isolated config, 16 threads)

| Case | v0.6.2 (ms) | v0.6.3 (ms) | Speedup | Change |
|---|---:|---:|---:|---:|
| **PNG → AVIF (1080p)** | 2,074.72 | **77.09** | **26.91×** | **-96.3%** |
| **Batch 8× BMP (`-j 4`)** | 67.44 | **40.86** | **1.65×** | **-39.4%** |
| **PNG → BMP (1080p)** | 29.14 | **20.21** | **1.44×** | **-30.6%** |
| **PNG → ICO (1080p)** | 27.80 | **22.07** | **1.26×** | **-20.6%** |
| **Batch 8× WebP (`-j 4`)** | 194.05 | **188.51** | **1.03×** | **-2.9%** |
| **RGBA PNG → JPG (1080p)** | 43.83 | **43.37** | **1.01×** | **-1.0%** |
| **Batch 8× RGBA JPG (`-j 4`)** | 84.63 | **84.08** | **1.01×** | **-0.6%** |
| **Batch 8× JXL (`-j 4`, 4×4 cap)** | 486.76 | 512.11 *(med)* | 0.95× | +5.2% |
| **Batch 8× AVIF (`-j 4`)** | ~5,000+ est. | **257.40** *(med)* | ~20× | ~32 ms/img |

*Note: `cwebp` and `oxipng` were not installed on the test host, so WebP numbers reflect `libwebp` via `image-rs`/`magick`. On systems with `cwebp`, lossy WebP additionally uses `cwebp -mt`.*

*Reproduce throughput measurements locally anytime with `python3 scripts/qa/benchmark.py`.*

---

## Architecture

[![Architecture diagram](https://gitdiagram.com/diagram-badge.svg)](https://gitdiagram.com/enesehs/konvert?utm_source=readme&utm_medium=badge)
[![Ask DeepWiki](https://deepwiki.com/badge.svg)](https://deepwiki.com/enesehs/konvert)

```mermaid
flowchart TD
    DESK["<b>Desktop Integration</b><br>• Detector &amp; desktop entry (<i>detector.rs, entry.rs</i>)<br>• Dolphin (<i>desktop/dolphin/</i>), Nemo, Thunar, Nautilus<br>• Native KF6 Dolphin plugin (<i>integration/kde/</i>)"]
    FM["<b>Desktop File Managers and Shell Pipelines</b><br>KDE Dolphin • Cinnamon Nemo<br>XFCE Thunar • GNOME Nautilus"]
    ENTRY["<b>Entry and Dispatch</b><br>• CLI parser, batch queue, watcher (<i>cli.rs, batch_queue.rs, watch.rs</i>)<br>• Dispatchers (<i>dispatcher/{single,batch,mixed,stdin,integrations}.rs</i>)"]
    CORE["<b>Conversion Core</b><br>• Converters (<i>converter/{image/,document/,video/,audio.rs}</i>)<br>• Dispatch, detection, schema &amp; paths (<i>dispatch.rs, detect.rs, paths.rs, formats_generated.rs</i>)"]
    GUI["<b>Qt6 and Breeze Settings GUI</b><br>• Main window, Quick Convert &amp; Batch Queue (<i>gui/src/</i>)<br>• Generated headers (<i>translator.h, formats_data.h</i>)"]
    PLAT["<b>Platform Support</b><br>• Config (<i>config/{schema,io}.rs</i>), history, i18n, logger<br>• D-Bus notifications, tracked processes (<i>notification.rs, process.rs</i>)<br>• Doctor, deps, update, GUI launcher"]
    EXT["<b>System Tools</b><br>ffmpeg • magick • cjxl • gs • qpdf<br>LibreOffice • potrace"]

    DESK -->|"installs right-click menus"| FM
    DESK -.->|"Dolphin plugin launches"| ENTRY
    FM -->|"right-click, CLI, pipe"| ENTRY
    ENTRY -->|"delegates to"| CORE
    ENTRY -->|"history, progress, processes"| PLAT
    CORE -->|"runs tools via"| PLAT
    GUI -.->|"syncs config to"| PLAT
    PLAT -.->|"executes"| EXT
    ENTRY ~~~ GUI

    classDef desktop fill:#d3f9d8,stroke:#37b24d,color:#1a1a2e
    classDef neutral fill:#e7f5ff,stroke:#339af0,color:#1a1a2e
    classDef entry fill:#dbe4ff,stroke:#5c7cfa,color:#1a1a2e
    classDef core fill:#ffe8cc,stroke:#f08c00,color:#1a1a2e
    classDef gui fill:#ffdeeb,stroke:#e64980,color:#1a1a2e
    classDef platform fill:#e5dbff,stroke:#7950f2,color:#1a1a2e
    classDef ext fill:#f1f3f5,stroke:#868e96,color:#1a1a2e

    class DESK desktop
    class FM neutral
    class ENTRY entry
    class CORE core
    class GUI gui
    class PLAT platform
    class EXT ext
```

Open a section below for the module-level view. Dashed grey boxes are modules that belong to another section, shown only for context.

<details>
<summary><b>1. Entry and dispatch</b> — how a request gets in and is routed</summary>

```mermaid
flowchart LR
    USER(["Linux User"])
    DPLUG["<b>Dolphin Plugin</b><br><i>integration/kde/</i>"]
    MAIN["<b>Rust Entry Point</b><br><i>main.rs</i>"]
    CLI["<b>CLI, Queue &amp; Watch</b><br><i>cli.rs • batch_queue.rs • watch.rs</i>"]
    DISPS["<b>Single, Batch &amp; Mixed</b><br><i>dispatcher/{mod,single,batch,mixed}.rs</i>"]
    STDIN["<b>Stdin Conversion</b><br><i>dispatcher/stdin.rs</i>"]
    INTEG["<b>Integration Commands</b><br><i>dispatcher/integrations.rs</i>"]

    ENGINE["Conversion Core (converter/)"]
    HIST["Conversion History"]
    PROC["Tracked Process Runner"]
    NOTIF["Desktop Notifications"]
    DDET["Desktop Detector"]

    USER -.->|invokes| MAIN
    DPLUG -.->|launches| MAIN
    MAIN -->|parses &amp; queues via| CLI
    MAIN -.->|dispatches to| DISPS
    MAIN -.->|streams via| STDIN
    MAIN -.->|manages menus via| INTEG
    DISPS -->|delegates to| ENGINE
    STDIN -->|delegates to| ENGINE
    DISPS -->|records in| HIST
    DISPS -->|uses| PROC
    DISPS -->|reports via| NOTIF
    INTEG -->|configures| DDET

    classDef entry fill:#dbe4ff,stroke:#5c7cfa,color:#1a1a2e
    classDef desktop fill:#d3f9d8,stroke:#37b24d,color:#1a1a2e
    classDef ref fill:#f8f9fa,stroke:#adb5bd,stroke-dasharray:4 3,color:#495057
    classDef actor fill:#fff3bf,stroke:#f59f00,color:#1a1a2e

    class MAIN,CLI,DISPS,STDIN,INTEG entry
    class DPLUG desktop
    class ENGINE,HIST,PROC,NOTIF,DDET ref
    class USER actor
```

Blue boxes are the entry and dispatch layer.

</details>

<details>
<summary><b>2. Conversion core</b> — converters, format schema/detection, dispatch and paths</summary>

```mermaid
flowchart TD
    DISPREF["Dispatchers<br>single • batch • mixed • stdin"]
    DOCTOR["Diagnostics Doctor"]
    DEPS["Tool Dependency Checker"]
    PROC["Tracked Process Runner"]

    subgraph CORE["Conversion Core"]
        ENGINE["<b>Converter API &amp; Dispatch</b><br><i>converter/{mod,dispatch,options}.rs</i>"]
        IMG["<b>Image Converter</b><br><i>converter/image/{formats,transform,target_size,pdf,qr}.rs</i>"]
        VID["<b>Video Converter</b><br><i>converter/video/{mod,hwaccel,target_size}.rs</i>"]
        AUDIO["<b>Audio Converter</b><br><i>converter/audio.rs</i>"]
        DOC["<b>Document &amp; Subtitle</b><br><i>converter/document/{mod,office,pdf,subtitle}.rs</i>"]
        PATHS["<b>Paths &amp; Command Builders</b><br><i>converter/paths.rs</i>"]
        DETECT["<b>Format Detection</b><br><i>converter/detect.rs</i>"]
        FMTS["<b>Generated Format Schema</b><br><i>formats_generated.rs</i>"]
    end

    DISPREF -->|delegates to| ENGINE
    ENGINE -->|converts with| IMG
    ENGINE -->|converts with| VID
    ENGINE -->|converts with| AUDIO
    ENGINE -->|converts with| DOC
    ENGINE -->|resolves &amp; builds via| PATHS
    ENGINE -->|classifies with| DETECT
    DETECT -->|reads tables from| FMTS

    IMG -->|runs via| PROC
    VID -->|runs via| PROC
    AUDIO -->|runs via| PROC
    DOC -->|runs via| PROC
    IMG -->|checks tools via| DEPS
    DOCTOR -->|inspects| VID

    classDef core fill:#ffe8cc,stroke:#f08c00,color:#1a1a2e
    classDef ref fill:#f8f9fa,stroke:#adb5bd,stroke-dasharray:4 3,color:#495057

    class ENGINE,IMG,VID,AUDIO,DOC,PATHS,DETECT,FMTS core
    class DISPREF,DOCTOR,DEPS,PROC ref

    style CORE fill:#fff4e6,stroke:#f08c00,color:#1a1a2e
```

</details>

<details>
<summary><b>3. Platform support</b> — config, history, notifications, i18n and process control</summary>

```mermaid
flowchart TD
    DISP["Dispatchers"]
    CONV["Converters &amp; Builders"]
    GCM["GUI Config Manager"]
    DOLP["Dolphin Integration"]

    subgraph PLATFORM["Platform Support"]
        CFG["<b>Core Configuration</b><br><i>config/{mod,schema,io}.rs</i>"]
        HIST["<b>Conversion History</b><br><i>history.rs</i>"]
        NOTIF["<b>Desktop Notifications</b><br><i>notification.rs</i>"]
        PROC["<b>Tracked Process Runner &amp; FileLock</b><br><i>process.rs</i>"]
        DOCTOR["<b>Diagnostics Doctor</b><br><i>doctor.rs</i>"]
        DEPS["<b>Tool Dependency Checker</b><br><i>deps.rs</i>"]
        I18N["<b>Localization Runtime</b><br><i>i18n.rs</i>"]
        TRANS["<b>Generated Translations</b><br><i>i18n_generated.rs</i>"]
        WATCH["<b>Folder Watcher</b><br><i>watch.rs</i>"]
        LOGGER["<b>File Logger</b><br><i>logger.rs</i>"]
        UTIL["<b>GUI Launcher &amp; Updates</b><br><i>gui.rs • update.rs</i>"]
    end

    DISP -->|records in| HIST
    DISP -->|uses| PROC
    DISP -->|reports via| NOTIF
    CONV -->|runs via| PROC
    NOTIF -->|runs via| PROC
    CFG -->|locks via| PROC
    LOGGER -->|rotates via| PROC
    DOCTOR -->|checks| DEPS
    I18N -->|looks up in| TRANS
    GCM -.->|syncs config to| CFG
    CFG -->|configures| DOLP

    classDef platform fill:#e5dbff,stroke:#7950f2,color:#1a1a2e
    classDef ref fill:#f8f9fa,stroke:#adb5bd,stroke-dasharray:4 3,color:#495057

    class CFG,HIST,NOTIF,PROC,DOCTOR,DEPS,I18N,TRANS,WATCH,LOGGER,UTIL platform
    class DISP,CONV,GCM,DOLP ref

    style PLATFORM fill:#f3f0ff,stroke:#7950f2,color:#1a1a2e
```

</details>

<details>
<summary><b>4. Settings GUI</b> — Qt6 and Breeze front end</summary>

```mermaid
flowchart TD
    CFG["Core Configuration (config/)"]

    subgraph GUI["Settings GUI (Qt6 — gui/src/)"]
        QTMAIN["<b>Qt GUI Entry</b><br><i>main.cpp</i>"]
        QCD["<b>Quick Convert &amp; Batch Queue</b><br><i>quickconvertdialog.cpp</i>"]
        MW["<b>Main Window &amp; Tabs</b><br><i>mainwindow*.cpp</i>"]
        GCM["<b>GUI Config Manager</b><br><i>configmanager.cpp</i>"]
        GUIGEN["<b>Generated UI Data</b><br><i>translator.h • formats_data.h</i>"]
    end

    QTMAIN -->|opens| QCD
    QTMAIN -->|opens| MW
    MW -->|uses| GCM
    MW -->|reads| GUIGEN
    QCD -->|reads| GUIGEN
    GCM -.->|syncs config to| CFG

    classDef gui fill:#ffdeeb,stroke:#e64980,color:#1a1a2e
    classDef ref fill:#f8f9fa,stroke:#adb5bd,stroke-dasharray:4 3,color:#495057

    class QTMAIN,QCD,MW,GCM,GUIGEN gui
    class CFG ref

    style GUI fill:#fff0f6,stroke:#e64980,color:#1a1a2e
```

</details>

<details>
<summary><b>5. Desktop integration</b> — per-file-manager installers &amp; native Dolphin plugin</summary>

```mermaid
flowchart TD
    INTEG["Integration Commands"]
    CFG["Core Configuration"]
    FMTS["Generated Format Schema"]
    MAIN["Rust Entry Point"]

    subgraph DESKTOP["Desktop Integration"]
        DDET["<b>Detector &amp; Desktop Entry</b><br><i>desktop/{detector,entry}.rs</i>"]
        DPLUG["<b>Dolphin KF6 Plugin</b><br><i>integration/kde/{konvertfileitemaction.cpp,actions_data.h,formats_data.h}</i>"]
        DOLP["<b>Dolphin Integration</b><br><i>desktop/dolphin/{mod,actions,menu,install}.rs</i>"]
        NAUT["<b>Nautilus Integration</b><br><i>desktop/nautilus.rs</i>"]
        NEMO["<b>Nemo Integration</b><br><i>desktop/nemo.rs</i>"]
        THUN["<b>Thunar Integration</b><br><i>desktop/thunar.rs</i>"]
    end

    INTEG -->|configures| DDET
    DDET -->|installs| DOLP
    DDET -->|installs| NAUT
    DDET -->|installs| NEMO
    DDET -->|installs| THUN
    NAUT -->|reuses actions from| DOLP
    NEMO -->|reuses actions from| DOLP
    THUN -->|reuses actions from| DOLP
    DOLP -->|reads categories from| FMTS
    NAUT -->|embeds tables from| FMTS
    NEMO -->|reads extensions from| FMTS
    THUN -->|reads categories from| FMTS
    CFG -->|configures| DOLP
    DPLUG -.->|launches| MAIN

    classDef desktop fill:#d3f9d8,stroke:#37b24d,color:#1a1a2e
    classDef ref fill:#f8f9fa,stroke:#adb5bd,stroke-dasharray:4 3,color:#495057

    class DDET,DPLUG,DOLP,NAUT,NEMO,THUN desktop
    class INTEG,CFG,FMTS,MAIN ref

    style DESKTOP fill:#ebfbee,stroke:#37b24d,color:#1a1a2e
```

</details>

**Why Rust + Qt6/Breeze?** The CLI and file-manager orchestrator are written in Rust for fast startup, zero idle memory, safe process/signal management, and atomic I/O. The optional settings/history UI uses native Qt6 Widgets so it inherits KDE Plasma's Breeze theme, palette, HiDPI scaling, and desktop feel without bundling Electron or a web runtime. On KDE Plasma 6, an optional native `KAbstractFileItemActionPlugin` (`konvertfileitemaction` in `integration/kde/`) provides live nested hover submenus (`Konvert ▸ Rotate & Flip ▸ ...`) with automatic `.desktop` ServiceMenu fallback on other setups.

> [!NOTE]
> **Target-Size Units & Container Behavior:** Size flags (`--target-size`, `email_25mb`) and `parse_size_bytes` use binary 1024-based units (`KB/KiB = 1024`, `MB/MiB = 1024^2`, `GB/GiB = 1024^3`). The `discord` target reads `general.discord_target_size` from `config.toml` (default `"10MB"`, configurable) and applies upload headroom so outputs stay under Discord's decimal MB upload limit (`discord_20mb` and `discord_8mb` remain supported aliases). Target-size video compression outputs H.264 + AAC in an `.mp4` (`+faststart`) container for universal playback across Discord, email clients, and browsers.

---

## Security

Konvert is engineered around a zero-telemetry, 100% offline security posture. Because conversions delegate to system-level external tools for specific formats, users and system administrators should be aware of the following security considerations:

* **External Engine Delegates:** Complex document, image, and vector conversions delegate to system binaries (`ghostscript` for PostScript/PDF rasterization, `imagemagick` for format negotiation, `ffmpeg` for media transcoding, and `libreoffice` for DOCX/UDF-to-PDF rendering). When processing untrusted files from external sources, system administrators should ensure security patches are applied and ImageMagick security policies (`/etc/ImageMagick-7/policy.xml`) restrict vulnerable legacy coders.
* **No Shell Execution & Argument Hardening:** Konvert never executes commands through a shell interpreter (`sh -c`). External tools are invoked via `std::process::Command` (`exec`) argument arrays. Relative input paths are prefixed with `./` via `sanitize_cli_path` (neutralizing leading `-` flags, relative `:` coder/protocol prefixes, and `@` list syntax), `--` end-of-options delimiters are passed before paths where supported (Trash helpers `gio trash`/`kioclient`/`trash-put`, `qpdf`, and Nautilus extension calls), `ffmpeg`/`ffprobe` run with `-nostdin -protocol_whitelist file,pipe`, Ghostscript runs with `-dSAFER`, and `im_input_arg` escapes `[...]`, `*`, and `?` characters before passing input paths to ImageMagick.
* **Denial of Service (DoS) Guards:** XML document extraction (UDF, DOCX) enforces a strict 50 MiB (`50 * 1024 * 1024` bytes) decompression limit to prevent zip-bomb attacks, and stdin pipelines are bounded to 512 MiB (`MAX_STDIN_BYTES`) in private `0600` temporary files.
* **System Diagnostics:** Run `konvert --doctor` at any time to verify the status, path, version, and ImageMagick `libheif` codec support of external delegate binaries.
* **Release Provenance & Checksums:** Release tarballs, `.deb`, `.rpm`, and `.AppImage` artifacts include `SHA256SUMS.txt` and GitHub Actions SLSA Build Provenance attestations (`gh attestation verify <artifact> --repo enesehs/konvert`).
* **Vulnerability Reporting:** See [`SECURITY.md`](SECURITY.md) for our supported versions and private vulnerability reporting process.

---

## Known Issues

- **KDE Frameworks KIO 6.29.0 (Bug 524239):** On systems running KDE Frameworks / KIO `6.29.0` (before `6.30`), Dolphin submenu rendering or Trash operations may trigger [KDE Bug 524239](https://bugs.kde.org/show_bug.cgi?id=524239). As a menu workaround, enable `context_menu.dolphin_flat_menu = true` in `config.toml` (or toggle **Flatten Dolphin submenu** in **Settings -> Desktop Integration**), and upgrade to KDE Frameworks >= `6.30` when available.

---

## Roadmap

Completed releases and detailed release notes (through `v0.6.3` — including FFmpeg/ImageMagick input sanitization, 9-language GUI parity, hybrid `avifenc` / in-memory BMP & ICO fast paths, `toml_edit` comment-preserving saves, and unified `integration/` desktop plugins) are tracked in [`CHANGELOG.md`](CHANGELOG.md).

### Planned (v0.7.0 & Ecosystem)
- [ ] **Chainable Custom Profiles & Preset Editor (`Presets 2.0`):** Multi-step pipelines (e.g. strip EXIF -> resize -> WebP -> Trash original) exposed as one-click context menu actions, plus a visual preset editor and drag-and-drop batch staging tab in `konvert-settings`.
- [ ] **Clipboard Conversion & Tiling-WM Drop Zone:** Convert/compress screenshots or decode QR codes directly from the Wayland/X11 clipboard (`--from-clipboard`), plus an optional floating drop-zone widget (`--drop-zone`) and launcher integrations (KRunner / Walker / Rofi) for Hyprland, Sway, and Niri workflows.
- [ ] **Lossless Trimming & Expanded PDF Tools:** Zero-reencode FFmpeg video/audio trimming (`--trim start..end`), PDF encryption/decryption (`qpdf`), lossless PDF page rotation/watermarking, and optional offline OCR (`ocrmypdf` / `tesseract`) for scanned PDFs.
- [ ] **NDJSON Progress Stream & Rule-Based Watch Mode:** Machine-readable `--json` NDJSON progress/event output for scripts and external UIs, plus recursive folder watching (`--watch --recursive`) with per-extension routing rules.
- [ ] **GPU Session-Aware Scheduling & Quick Preview:** Automatic NVENC/VA-API concurrent session pooling with CPU fallback under high `-j` batch loads, hardware `AV1` / `HEVC` preset tuning, and live before/after size estimation in Quick Convert.
- [ ] **Store & Distro Distribution + CI Benchmarks:** Official Flathub and KDE Store (`store.kde.org`) publishing, NixOS Flake (`flake.nix`), Fedora COPR/OBS packaging, and automated CI performance regression benchmarks with `cargo-audit` / `cargo-deny` gates.

---

## Contributing

Contributions are welcome and appreciated! Please read [`CONTRIBUTING.md`](CONTRIBUTING.md) before submitting changes.

> [!TIP]
> **Explore & Edit Faster:** Open the codebase in your browser via [`github.dev/enesehs/konvert`](https://github.dev/enesehs/konvert) or generate an LLM-ready repository summary with [`gitingest.com/enesehs/konvert`](https://gitingest.com/enesehs/konvert).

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
  <a href="https://enesehs.dev/konvert">
    <img src="docs/media/sign.webp" alt="Konvert" width="160" />
  </a>
  <br><br>
  <b>Developer:</b> <a href="https://github.com/enesehs">enesehs</a> &bull;
  <b>Website:</b> <a href="https://enesehs.dev">https://enesehs.dev</a>
</div>
