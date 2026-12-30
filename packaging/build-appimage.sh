#!/usr/bin/env bash
# Generates an AppImage bundle for Konvert
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
if [ -n "${1:-}" ]; then
    VERSION="${1#v}"
elif [ -f "${ROOT_DIR}/VERSION" ]; then
    VERSION="$(tr -d 'v \n\r' < "${ROOT_DIR}/VERSION")"
else
    VERSION="$(grep '^version =' "${ROOT_DIR}/Cargo.toml" | head -n1 | cut -d'"' -f2)"
fi
ARCH="$(uname -m)"
APPDIR="${ROOT_DIR}/target/AppDir"

echo "==> 1. Building Konvert release binaries..."
cargo build --release --locked --manifest-path "${ROOT_DIR}/Cargo.toml"
cmake -B "${ROOT_DIR}/gui/build" -S "${ROOT_DIR}/gui" -DCMAKE_BUILD_TYPE=Release
cmake --build "${ROOT_DIR}/gui/build"

echo "==> 2. Preparing AppDir layout..."
rm -rf "${APPDIR}"
mkdir -p "${APPDIR}/usr/bin"
mkdir -p "${APPDIR}/usr/share/applications"
mkdir -p "${APPDIR}/usr/share/icons/hicolor/scalable/apps"
mkdir -p "${APPDIR}/usr/share/icons/hicolor/scalable/actions"
mkdir -p "${APPDIR}/usr/share/metainfo"
mkdir -p "${APPDIR}/usr/share/mime/packages"

cp "${ROOT_DIR}/target/release/konvert" "${APPDIR}/usr/bin/"
cp "${ROOT_DIR}/gui/build/konvert-settings" "${APPDIR}/usr/bin/"
chmod 755 "${APPDIR}/usr/bin/konvert" "${APPDIR}/usr/bin/konvert-settings"

# Icon, MIME, metainfo & desktop files (reuse canonical desktop entry)
cp "${ROOT_DIR}/data/icons/logo.svg" "${APPDIR}/konvert.svg"
cp "${ROOT_DIR}/data/icons/logo.svg" "${APPDIR}/io.github.enesehs.konvert.svg"
cp "${ROOT_DIR}/data/icons/logo.svg" "${APPDIR}/usr/share/icons/hicolor/scalable/apps/konvert.svg"
cp "${ROOT_DIR}/data/icons/logo.svg" "${APPDIR}/usr/share/icons/hicolor/scalable/apps/io.github.enesehs.konvert.svg"
if [ -f "${ROOT_DIR}/data/icons/actions/konvert-symbolic.svg" ]; then
    cp "${ROOT_DIR}/data/icons/actions/konvert-symbolic.svg" "${APPDIR}/usr/share/icons/hicolor/scalable/apps/konvert-symbolic.svg"
fi
cp -f "${ROOT_DIR}/data/icons/actions/"*.svg "${APPDIR}/usr/share/icons/hicolor/scalable/actions/"
cp "${ROOT_DIR}/data/mime/konvert-mime.xml" "${APPDIR}/usr/share/mime/packages/"
cp "${ROOT_DIR}/data/metainfo/io.github.enesehs.konvert.metainfo.xml" "${APPDIR}/usr/share/metainfo/io.github.enesehs.konvert.metainfo.xml"

for SIZE in 16 24 32 48 64 128 256; do
    ICON_SIZE_DIR="${APPDIR}/usr/share/icons/hicolor/${SIZE}x${SIZE}/apps"
    mkdir -p "${ICON_SIZE_DIR}"
    if command -v rsvg-convert >/dev/null 2>&1; then
        rsvg-convert -w "${SIZE}" -h "${SIZE}" "${ROOT_DIR}/data/icons/logo.svg" -o "${ICON_SIZE_DIR}/konvert.png"
    elif command -v magick >/dev/null 2>&1; then
        magick -background none -density 300 "${ROOT_DIR}/data/icons/logo.svg" -resize "${SIZE}x${SIZE}" "${ICON_SIZE_DIR}/konvert.png"
    fi
    if [ -f "${ICON_SIZE_DIR}/konvert.png" ]; then
        cp "${ICON_SIZE_DIR}/konvert.png" "${ICON_SIZE_DIR}/io.github.enesehs.konvert.png"
    fi
done

if [ -f "${APPDIR}/usr/share/icons/hicolor/256x256/apps/konvert.png" ]; then
    cp "${APPDIR}/usr/share/icons/hicolor/256x256/apps/konvert.png" "${APPDIR}/.DirIcon"
else
    cp "${ROOT_DIR}/data/icons/logo.svg" "${APPDIR}/.DirIcon"
fi

cp "${ROOT_DIR}/data/desktop/io.github.enesehs.konvert.desktop" "${APPDIR}/io.github.enesehs.konvert.desktop"
cp "${ROOT_DIR}/data/desktop/io.github.enesehs.konvert.desktop" "${APPDIR}/usr/share/applications/io.github.enesehs.konvert.desktop"

# AppRun entrypoint (GUI with no args or file/%F drop, CLI when flags start with '-')
cat << 'EOF' > "${APPDIR}/AppRun"
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "${0}")")"
export PATH="${HERE}/usr/bin:${PATH}"
export LD_LIBRARY_PATH="${HERE}/usr/lib:${LD_LIBRARY_PATH:-}"
export XDG_DATA_DIRS="${HERE}/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"

if [ $# -eq 0 ]; then
    if [ -x "${HERE}/usr/bin/konvert-settings" ]; then
        exec "${HERE}/usr/bin/konvert-settings"
    fi
    exec "${HERE}/usr/bin/konvert"
fi

case "${1}" in
    -*)
        exec "${HERE}/usr/bin/konvert" "$@"
        ;;
    *)
        if [ -x "${HERE}/usr/bin/konvert-settings" ]; then
            exec "${HERE}/usr/bin/konvert-settings" --quick-convert "$@"
        fi
        exec "${HERE}/usr/bin/konvert" "$@"
        ;;
esac
EOF
chmod +x "${APPDIR}/AppRun"

echo "==> 3. Bundling Qt6 & generating AppImage output..."
OUTPUT_FILE="${ROOT_DIR}/packaging/Konvert-${VERSION}-${ARCH}.AppImage"
export APPIMAGE_EXTRACT_AND_RUN="${APPIMAGE_EXTRACT_AND_RUN:-1}"
export NO_STRIP="${NO_STRIP:-1}"

APPIMAGETOOL_BIN=""
if command -v appimagetool >/dev/null 2>&1; then
    APPIMAGETOOL_BIN="$(command -v appimagetool)"
elif [ -x "${ROOT_DIR}/appimagetool" ]; then
    APPIMAGETOOL_BIN="${ROOT_DIR}/appimagetool"
fi

if command -v linuxdeploy >/dev/null 2>&1; then
    CUSTOM_APPRUN="$(mktemp)"
    trap 'rm -f "${CUSTOM_APPRUN}"' EXIT
    cp "${APPDIR}/AppRun" "${CUSTOM_APPRUN}"
    chmod +x "${CUSTOM_APPRUN}"
    rm -f "${APPDIR}/AppRun"

    QMAKE_BIN="$(command -v qmake6 || command -v /usr/lib/qt6/bin/qmake || command -v qmake || true)"
    LDAI_ARGS=(
        --appdir "${APPDIR}"
        --executable "${APPDIR}/usr/bin/konvert-settings"
        --desktop-file "${APPDIR}/io.github.enesehs.konvert.desktop"
        --icon-file "${APPDIR}/konvert.svg"
        --custom-apprun "${CUSTOM_APPRUN}"
    )
    if command -v linuxdeploy-plugin-qt >/dev/null 2>&1; then
        LDAI_ARGS+=(--plugin qt)
    fi

    if [ -n "${APPIMAGETOOL_BIN}" ]; then
        QMAKE="${QMAKE_BIN}" linuxdeploy "${LDAI_ARGS[@]}"
        ARCH="${ARCH}" "${APPIMAGETOOL_BIN}" "${APPDIR}" "${OUTPUT_FILE}"
    else
        OUTPUT="${OUTPUT_FILE}" LDAI_OUTPUT="${OUTPUT_FILE}" \
            QMAKE="${QMAKE_BIN}" linuxdeploy "${LDAI_ARGS[@]}" --output appimage
    fi
elif [ -n "${APPIMAGETOOL_BIN}" ]; then
    ARCH="${ARCH}" "${APPIMAGETOOL_BIN}" "${APPDIR}" "${OUTPUT_FILE}"
else
    echo "Notice: appimagetool not found in PATH."
    echo "AppDir structure prepared successfully at: ${APPDIR}"
    echo "You can package it using: ARCH=${ARCH} appimagetool ${APPDIR} ${OUTPUT_FILE}"
    exit 0
fi

echo "==> AppImage created at ${OUTPUT_FILE}"
