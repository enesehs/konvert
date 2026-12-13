# Contributing to Konvert

Thank you for your interest in contributing to **Konvert**. Please follow these guidelines to keep the codebase safe, fast, and maintainable.

## Development Setup

- **Rust toolchain:** Rust 2024 edition (`cargo`, `rustfmt`, `clippy`)
- **Qt6 GUI:** `cmake`, `ninja`, `qt6-base` (Widgets, Core, Gui, Network), `qt6-svg`
- **Dolphin KF6 Plugin:** `cmake`, `ninja`, `extra-cmake-modules`, `qt6-base`, `kcoreaddons`, `kio` (`KF6CoreAddons`, `KF6KIO`)
- **Verification & linting:** `python3`, `shellcheck`, `clang-tidy`
- **Runtime delegates (for testing):** `ffmpeg`, `imagemagick`, `ghostscript`, `poppler-utils`, `qpdf`, `libjxl-tools`, `potrace`

## Code & Safety Rules

1. **No panics in production Rust code:** Do not use `.unwrap()` or `.expect()` outside tests. Propagate errors cleanly with `Result` and `?`.
2. **No shell execution:** Never invoke external tools through `sh -c` or string-interpolated shell commands. Always use direct `std::process::Command` argument arrays and sanitize file paths.
3. **Atomic file I/O:** Write outputs to temporary `.part` files and commit atomically, respecting collision avoidance and `--backup` semantics.
4. **Offline & zero telemetry:** Konvert must remain 100% offline. Network requests are only allowed in explicit update-check commands (`--check-update`).
5. **Cross-distro Qt6 compatibility:** Keep `CMAKE_POSITION_INDEPENDENT_CODE ON` in `gui/CMakeLists.txt` and avoid relying on unreleased Qt6 APIs.
6. **Public script & version parity:** `scripts/install.sh` is the local source and release-tarball installer, whereas `docs/public/install.sh` is the hosted universal web installer (`https://enesehs.dev/konvert/install.sh`) verified via `docs/public/install.sh.sha256` — they serve different installation paths and are intentionally distinct. By contrast, `scripts/uninstall.sh` and `docs/public/uninstall.sh` must remain identical. Whenever you modify `scripts/uninstall.sh` or `docs/public/install.sh`, run `./scripts/sync-public-scripts.sh` to sync `docs/public/uninstall.sh` and regenerate `docs/public/install.sh.sha256`, and verify everything (including 7-file version parity) with `./scripts/sync-public-scripts.sh --check`.
7. **No emojis:** Keep all source code, CLI output, GUI strings, commit messages, and documentation (including Markdown tables and status badges — use plain text like `Yes`/`No`, never Unicode emojis or `:shortcode:` syntax) completely free of emojis.

## Required Checks Before Opening a PR

Run all checks locally and ensure they pass with zero warnings:

```bash
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
python3 scripts/gen-i18n.py --check
python3 scripts/gen-dolphin-actions.py --check
./scripts/sync-public-scripts.sh --check
```

If you modified the Qt6 Settings GUI (`gui/`):

```bash
cmake -B gui/build -S gui -GNinja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS="-Wall -Wextra -Wpedantic -Werror"
ninja -C gui/build
```

If you modified the KDE Plasma 6 Dolphin plugin (`dolphin-plugin/`):

```bash
cmake -B dolphin-plugin/build -S dolphin-plugin -GNinja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS="-Wall -Wextra -Wpedantic -Werror"
ninja -C dolphin-plugin/build
```

Run the isolated end-to-end verification suite (requires built `target/release/konvert` and `gui/build/konvert-settings`):

```bash
cargo build --release --locked
python3 scripts/verify-e2e.py
```

### Packaging Pre-Build Requirement (`.deb` / `.rpm`)

`packaging/build-deb.sh` and `packaging/build-rpm.sh` package pre-built binaries and do not invoke `cargo` or `cmake`. Before running either script, build `target/release/konvert` (`cargo build --release --locked`) and `gui/build/konvert-settings` first.

## Pull Request Workflow

1. Fork the repository and create a branch from `main` (e.g., `feat/my-feature` or `fix/issue-name`).
2. Follow [Conventional Commits](https://www.conventionalcommits.org/) (`feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `chore:`).
3. Check open [GitHub Issues](https://github.com/enesehs/konvert/issues) or the roadmap for planned items if you are looking for something to work on.
4. Open a Pull Request describing what changed and how it was verified.
