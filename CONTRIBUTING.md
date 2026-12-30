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
6. **Public script & version parity:** `scripts/install.sh` is the local source and release-tarball installer, whereas `scripts/web-install.sh` is the standalone web installer fetched directly from `raw.githubusercontent.com/enesehs/konvert/main/scripts/web-install.sh` and verified via `scripts/web-install.sh.sha256`. Whenever you modify `scripts/web-install.sh`, run `./scripts/qa/check-parity.sh` to regenerate `scripts/web-install.sh.sha256`, and verify everything (including 5-file version parity on `main`) with `./scripts/qa/check-parity.sh --check`. (The marketing website lives on the separate orphan `website` branch.)
7. **No emojis:** Keep all source code, CLI output, GUI strings, commit messages, and documentation (including Markdown tables and status badges — use plain text like `Yes`/`No`, never Unicode emojis or `:shortcode:` syntax) completely free of emojis.

## Required Checks Before Opening a PR

Run all checks locally and ensure they pass with zero warnings:

```bash
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
python3 scripts/codegen/gen-i18n.py --check
python3 scripts/codegen/gen-formats.py --check
python3 scripts/codegen/gen-dolphin-actions.py --check
./scripts/qa/check-parity.sh --check
```

If you modified the Qt6 Settings GUI (`gui/`):

```bash
cmake -B gui/build -S gui -GNinja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS="-Wall -Wextra -Wpedantic -Werror"
ninja -C gui/build
```

If you modified the KDE Plasma 6 Dolphin plugin (`integration/kde/`):

```bash
cmake -B integration/kde/build -S integration/kde -GNinja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS="-Wall -Wextra -Wpedantic -Werror"
ninja -C integration/kde/build
```

Run the isolated end-to-end verification suite (requires built `target/release/konvert` and `gui/build/konvert-settings`):

```bash
cargo build --release --locked
python3 scripts/qa/verify-e2e.py
```

### Packaging Pre-Build Requirement (`.deb` / `.rpm`)

`packaging/build-deb.sh` and `packaging/build-rpm.sh` package pre-built binaries and do not invoke `cargo` or `cmake`. Before running either script, build `target/release/konvert` (`cargo build --release --locked`) and `gui/build/konvert-settings` first.

## Pull Request Workflow

1. Fork the repository and create a branch from `main` (e.g., `feat/my-feature` or `fix/issue-name`).
2. Follow [Conventional Commits](https://www.conventionalcommits.org/) (`feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `chore:`).
3. Check open [GitHub Issues](https://github.com/enesehs/konvert/issues) or the roadmap for planned items if you are looking for something to work on.
4. Open a Pull Request describing what changed and how it was verified.
