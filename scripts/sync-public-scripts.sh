#!/usr/bin/env bash
# Single Source of Truth synchronization for public installer/uninstaller scripts
# and repository-wide version parity verification.
# Usage:
#   ./scripts/sync-public-scripts.sh          # sync docs/public/uninstall.sh and install.sh.sha256
#   ./scripts/sync-public-scripts.sh --check  # verify sync and version parity (for CI)
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SRC_UNINSTALL="${ROOT_DIR}/scripts/uninstall.sh"
PUB_UNINSTALL="${ROOT_DIR}/docs/public/uninstall.sh"
PUB_DIR="${ROOT_DIR}/docs/public"

check_version_parity() {
    python3 - "${ROOT_DIR}" <<'PY'
import json
import re
import sys
from pathlib import Path

root = Path(sys.argv[1])


def norm_ver(raw: str) -> str:
    s = raw.strip()
    if s.startswith("v"):
        s = s[1:]
    return s


def read_text(rel: str) -> str:
    p = root / rel
    if not p.is_file():
        raise RuntimeError(f"Missing file: {rel}")
    return p.read_text(encoding="utf-8")


versions: dict[str, str] = {}

versions["VERSION"] = norm_ver(read_text("VERSION"))
versions["docs/public/VERSION"] = norm_ver(read_text("docs/public/VERSION"))

cargo_text = read_text("Cargo.toml")
m_cargo = re.search(
    r'(?ms)^\[package\]\s.*?^version\s*=\s*"([^"]+)"', cargo_text
)
if not m_cargo:
    raise RuntimeError("Could not parse [package].version in Cargo.toml")
versions["Cargo.toml"] = norm_ver(m_cargo.group(1))

pkgbuild_text = read_text("packaging/PKGBUILD")
m_pkgbuild = re.search(r'(?m)^pkgver=([^\s#]+)', pkgbuild_text)
if not m_pkgbuild:
    raise RuntimeError("Could not parse pkgver in packaging/PKGBUILD")
versions["packaging/PKGBUILD"] = norm_ver(m_pkgbuild.group(1))

pkg_json = json.loads(read_text("docs/package.json"))
if not isinstance(pkg_json.get("version"), str):
    raise RuntimeError("Could not parse version in docs/package.json")
versions["docs/package.json"] = norm_ver(pkg_json["version"])

flatpak_json = json.loads(read_text("packaging/io.github.enesehs.konvert.json"))
flatpak_tag = None
for mod in flatpak_json.get("modules", []):
    for src in mod.get("sources", []):
        if isinstance(src, dict) and isinstance(src.get("tag"), str):
            flatpak_tag = src["tag"]
            break
    if flatpak_tag is not None:
        break
if flatpak_tag is None:
    raise RuntimeError(
        "Could not parse module source tag in packaging/io.github.enesehs.konvert.json"
    )
versions["packaging/io.github.enesehs.konvert.json"] = norm_ver(flatpak_tag)

man_text = read_text("docs/konvert.1")
m_man = re.search(
    r'(?m)^\.TH\s+KONVERT\s+\d+\s+"[^"]*"\s+"konvert\s+([^"]+)"', man_text
)
if not m_man:
    raise RuntimeError("Could not parse .TH header version in docs/konvert.1")
versions["docs/konvert.1"] = norm_ver(m_man.group(1))

canonical = versions["VERSION"]
if not canonical:
    raise RuntimeError("VERSION file is empty")

mismatches = [
    (path, ver) for path, ver in versions.items() if ver != canonical
]
if mismatches:
    print(
        f"ERROR: Version parity check failed (expected {canonical} from VERSION):",
        file=sys.stderr,
    )
    for path, ver in mismatches:
        print(f"  - {path}: {ver} != {canonical}", file=sys.stderr)
    sys.exit(1)

print(f"[OK] Version parity verified across {len(versions)} files ({canonical}).")
PY
}

if [[ "${1:-}" == "--check" ]]; then
    if ! cmp -s "${SRC_UNINSTALL}" "${PUB_UNINSTALL}"; then
        echo "ERROR: docs/public/uninstall.sh is out of sync with scripts/uninstall.sh" >&2
        echo "Run: ./scripts/sync-public-scripts.sh" >&2
        exit 1
    fi
    (cd "${PUB_DIR}" && sha256sum -c install.sh.sha256)
    check_version_parity
    echo "[OK] Public scripts, checksums, and version parity are in sync."
    exit 0
fi

cp "${SRC_UNINSTALL}" "${PUB_UNINSTALL}"
chmod +x "${PUB_UNINSTALL}"
(cd "${PUB_DIR}" && sha256sum install.sh > install.sh.sha256)
echo "[OK] Synced docs/public/uninstall.sh and updated docs/public/install.sh.sha256"
