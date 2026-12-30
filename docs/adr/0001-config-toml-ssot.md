# ADR-0001: Configuration TOML Single Source of Truth and Cross-Process Contract

**Date**: 2026-12-13
**Status**: accepted
**Deciders**: Konvert maintainers

## Context

Konvert shares a single user configuration file (`$XDG_CONFIG_HOME/konvert/config.toml`, defaulting to `~/.config/konvert/config.toml`) across four distinct runtime components written in three languages:

1. **Rust CLI (`src/config/`: `schema.rs` & `io.rs`)** — Parses and writes `config.toml` using `serde` + `toml = "0.8"`. `src/config/schema.rs` owns all schema defaults (`GeneralConfig`, `ContextMenuConfig`, `ImageConfig`, `VideoConfig`, `AudioConfig`, `DocumentConfig`, `profiles`), input validation (`validate_quality`, `validate_crf`, `validate_preset`, `validate_hwaccel`, `validate_bitrate`, `validate_pdf_dpi`, `validate_language`, `validate_naming_mode`), legacy action ID migration (`discord_8mb_video` -> `discord_20mb_video`, `discord_8mb_photo` -> `discord_20mb_photo`), and `#[serde(flatten)] extra: BTreeMap<String, toml::Value>` unknown-key preservation; `src/config/io.rs` owns POSIX `flock` serialization (`config.toml.lock`), atomic `.tmp` + `rename` writes, and corrupt-file `.bak` recovery.
2. **Qt6 Settings GUI (`gui/src/configmanager.cpp`)** — Reads configuration primarily via `konvert --dump-config-json` and saves primarily via `konvert --save-config-json -` (both synchronous `save()` and queued `saveAsync()`), with an emergency in-process line-based TOML reader and `QSaveFile` writer (`saveFallbackFromSnapshot`) that tracks bracket depth and preserves unknown sections/keys when the `konvert` binary is unavailable.
3. **Dolphin KF6 Plugin (`integration/kde/konvertfileitemaction.cpp`)** — Executes synchronously inside Dolphin's UI process (`KAbstractFileItemActionPlugin::actions()`). To avoid spawning a subprocess on every right-click, it reads `config.toml` directly (capped at 1 MiB via `kMaxConfigBytes`), caches parsed state by `(dev, ino, size, mtime, ctime)` + SHA-256 content hash (`loadConfigCached()`), and uses a custom line-by-line TOML parser (`stripTomlComment`, `unquoteTomlString`, `parseTomlArrayChunk`) for `[context_menu]` (`enabled_actions`, `pinned_actions`, `dolphin_top_level`, `dolphin_flat_menu`) and `[general].language`.
4. **Nautilus Python Extension (`integration/gnome/konvert_nautilus.py.in` embedded by `src/desktop/nautilus.rs`)** — Executes inside GNOME Files (`Nautilus.MenuProvider`). Reads `config.toml` directly using Python's stdlib `tomllib` (Python 3.11+) with an embedded `_parse_toml_fallback` parser for older runtimes, extracting `[context_menu].enabled_actions` and `[general].language`.

Maintaining four independent TOML parsers creates risk of schema drift, inconsistent default/migration rules, and comment loss when rewriting `config.toml`.

## Decision

1. **Designate `src/config/` (Rust CLI: `schema.rs` & `io.rs`) as the Single Source of Truth (SSoT)** for configuration schema, defaults, validation, legacy migrations, file locking (`flock`), and canonical writes.
2. **Standardize GUI read/write integration on the CLI JSON contract (`--dump-config-json` and `--save-config-json -`)**:
   - `konvert-settings` delegates normal reads and all normal writes to the `konvert` CLI, which validates payloads (`Config::update_from_json`), writes atomically under `flock`, and triggers `--sync-menu` (`src/main.rs`).
   - The C++ fallback parser/writer in `gui/src/configmanager.cpp` is retained strictly as an offline/missing-binary safeguard and must mirror Rust defaults (verified by `scripts/qa/verify-e2e.py`).
3. **Keep lightweight in-process read-only TOML parsing in file manager plugins** (`integration/kde` and `konvert_nautilus.py`) scoped strictly to menu visibility/layout/language keys (`[context_menu]` and `[general].language`), avoiding subprocess spawn latency on every right-click.
4. **Adopt `toml_edit` incrementally inside `src/config/io.rs` for comment-preserving writes**:
   - Currently `Config::to_toml_string()` (`src/config/io.rs`) serializes via `toml::to_string_pretty`, which preserves unknown keys (`extra`) but strips user `#` comments and custom ordering.
   - Because `src/config/io.rs` is the sole canonical writer, migrating `save_to_path` / `--save-config-json` / `--config-set` to a `toml_edit::DocumentMut` read-modify-write pass updates values in place while preserving user comments and formatting, with zero changes to the JSON contract or downstream readers.

## Alternatives Considered

### Alternative 1: Shared C-ABI Library (`libkonvert_config`)
Expose `src/config/` as a Rust `cdylib`/`staticlib` with `cbindgen`-generated C headers linked by `konvert-settings` and `konvertfileitemaction.so`.
- **Pros**: Eliminates the C++ TOML parsers in both `gui` and `integration/kde`; zero subprocess spawn cost for GUI reads/writes; guarantees identical `toml` parsing semantics in C++.
- **Cons**: Introduces FFI/ABI versioning and explicit memory-management (`free_*`) boilerplate; complicates CMake + Cargo cross-compilation and packaging across `.deb`, `.rpm`, AppImage, Flatpak, and Arch `PKGBUILD` (shared library installation, RPATH/SONAME, symbol visibility in a KF6 plugin); still does not cover the Python Nautilus extension without `ctypes`/`cffi`.
- **Why not**: Packaging and cross-distro ABI complexity outweigh the ~5-15 ms spawn cost of `--dump-config-json` / `--save-config-json` for a settings dialog, and Dolphin's stat/SHA-256 cached reader already handles the hot read path cleanly.

### Alternative 2: Invoke `konvert --dump-config-json` from File Manager Plugins
Replace the C++ and Python TOML readers in `integration/kde` and `konvert_nautilus.py` with subprocess calls to `konvert --dump-config-json`.
- **Pros**: Eliminates all non-Rust TOML parsers.
- **Cons**: Adds process-spawn latency inside `Dolphin` and `Nautilus` right-click menu construction (blocking the file manager UI thread on cold cache or slow storage) and breaks menu rendering if `konvert` is temporarily missing from `$PATH`.
- **Why not**: Context-menu construction is latency-sensitive; caching `stat()` + SHA-256 in-process in `integration/kde` and `tomllib` in Python keeps right-click menus instantaneous.

### Alternative 3: Keep `toml::to_string_pretty` Permanently (No `toml_edit`)
Continue rewriting `config.toml` from `serde` structs via `toml = "0.8"`.
- **Pros**: Zero additional dependency; simpler serialization path.
- **Cons**: Any edit via `konvert-settings` or `konvert --config-set` silently destroys user comments and section formatting.
- **Why not**: `toml_edit` solves comment preservation behind the existing `src/config/` boundary without affecting any external interface.

## Consequences

### Positive
- Single validation (`src/config/schema.rs`), locking (`flock`), atomic rename (`src/config/io.rs`), and migration authority in `src/config/`.
- `gui/src/configmanager.cpp` stays pure Qt6 with no Rust FFI/packaging coupling.
- Right-click context menus in Dolphin and Nautilus remain fast and dependency-free at menu-open time.
- Planned `toml_edit` adoption in `src/config/io.rs` is transparent to `gui`, `integration/kde`, and `nautilus`.

### Negative
- Three lightweight fallback/read-only TOML parsers (`configmanager.cpp`, `konvertfileitemaction.cpp`, `nautilus.rs`) remain in the codebase and only support the subset of TOML syntax Konvert emits (standard tables, basic/literal strings, booleans, integers, and string arrays; `nautilus.rs` uses stdlib `tomllib` on Python 3.11+).
- Adding new `[context_menu]` keys or action migrations requires updating the C++/Python menu readers alongside `src/config/schema.rs`.

### Risks
- **Schema/default drift** between Rust `Config::default()` and C++ `ConfigManager::resetDefaults()` or plugin defaults. *Mitigation*: `scripts/qa/verify-e2e.py` (`defaults` section) verifies Rust vs. Qt6 `resetDefaults()` parity and config upgrade safety in CI.
- **TOML edge cases** (e.g., multiline basic/literal strings `"""` / `'''` or dotted keys like `general.language = "tr"`) in hand-written C++ fallback parsers. *Mitigation*: GUI prefers `--dump-config-json` (`toml` crate) whenever `konvert` is present; C++ parsers enforce bracket-depth tracking and size caps (`kMaxConfigBytes = 1 MiB` in `integration/kde`).
