#!/usr/bin/env bash
# Updates sha256sums in packaging/PKGBUILD for the specified version/tag or downloaded archive.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PKGBUILD_FILE="${SCRIPT_DIR}/PKGBUILD"

if [ ! -f "${PKGBUILD_FILE}" ]; then
    echo "Error: PKGBUILD not found at ${PKGBUILD_FILE}" >&2
    exit 1
fi

ARG="${1:-}"
if [ -n "${ARG}" ] && [ -f "${ARG}" ]; then
    echo "==> Computing sha256 checksum from local archive: ${ARG}"
    SHA256="$(sha256sum "${ARG}" | awk '{print $1}')"
    sed -i "s/^sha256sums=('.*')/sha256sums=('${SHA256}')/" "${PKGBUILD_FILE}"
    echo "==> Updated ${PKGBUILD_FILE} with checksum: ${SHA256}"
    exit 0
fi

if [[ "${ARG}" == */* || "${ARG}" == *.tar.gz || "${ARG}" == *.tgz || "${ARG}" == *.zip ]]; then
    echo "Error: Local archive not found: ${ARG}" >&2
    exit 1
fi

VERSION="${ARG:-$(grep -E '^pkgver=' "${PKGBUILD_FILE}" | cut -d= -f2 | tr -d ' ')}"
VERSION="${VERSION#v}"
ARCHIVE_URL="https://github.com/enesehs/konvert/archive/refs/tags/v${VERSION}.tar.gz"

echo "==> Computing sha256 checksum for v${VERSION}..."
TEMP_FILE="$(mktemp)"
trap 'rm -f "${TEMP_FILE}"' EXIT

if curl -sSL -f -o "${TEMP_FILE}" "${ARCHIVE_URL}"; then
    SHA256="$(sha256sum "${TEMP_FILE}" | awk '{print $1}')"
    echo "==> Got SHA256: ${SHA256}"
    sed -i "s/^sha256sums=('.*')/sha256sums=('${SHA256}')/" "${PKGBUILD_FILE}"
    echo "==> Updated ${PKGBUILD_FILE} with checksum."
else
    echo "Error: Failed to download ${ARCHIVE_URL} (tag v${VERSION} may not exist on GitHub)." >&2
    echo "If you have a local archive, run: ./packaging/update-checksums.sh <path-to-tar.gz>" >&2
    exit 1
fi
