#!/usr/bin/env bash
# Konvert RPM (.rpm) Package Generator for Fedora, openSUSE, and RHEL-based distros.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
RPM_TOPDIR="${ROOT_DIR}/build-rpm-tmp"
ISOLATED_CFG_DIR="$(mktemp -d)"
trap 'rm -rf "${ISOLATED_CFG_DIR}" "${RPM_TOPDIR}"' EXIT

if [ -f "${ROOT_DIR}/VERSION" ]; then
    VERSION="$(tr -d 'v' < "${ROOT_DIR}/VERSION" | tr -d ' \n\r')"
else
    VERSION="0.6.3"
fi
PKG_NAME="konvert"
RPM_ARCH="${RPM_ARCH:-$(uname -m)}"
OUTPUT_DIR="${ROOT_DIR}/packaging"
OUTPUT_RPM="${OUTPUT_DIR}/${PKG_NAME}-${VERSION}-1.${RPM_ARCH}.rpm"

echo "==> 1. Generating Konvert .rpm package (v${VERSION} - ${RPM_ARCH})..."

if ! command -v rpmbuild >/dev/null 2>&1; then
    echo "Error: rpmbuild not found. Install 'rpm' (Debian/Ubuntu) or 'rpm-build' (Fedora)." >&2
    exit 1
fi

if [ ! -f "${ROOT_DIR}/target/release/konvert" ]; then
    echo "Error: ${ROOT_DIR}/target/release/konvert not found. Please run 'cargo build --release' first." >&2
    exit 1
fi

if [ ! -f "${ROOT_DIR}/gui/build/konvert-settings" ]; then
    echo "Error: ${ROOT_DIR}/gui/build/konvert-settings not found. Please build the GUI first." >&2
    exit 1
fi

rm -rf "${RPM_TOPDIR}"
mkdir -p "${RPM_TOPDIR}"/{BUILD,RPMS,SOURCES,SPECS,SRPMS,STAGE}
STAGE="${RPM_TOPDIR}/STAGE"

mkdir -p \
    "${STAGE}/usr/bin" \
    "${STAGE}/usr/share/applications" \
    "${STAGE}/usr/share/metainfo" \
    "${STAGE}/usr/share/man/man1" \
    "${STAGE}/usr/share/kio/servicemenus" \
    "${STAGE}/usr/share/bash-completion/completions" \
    "${STAGE}/usr/share/zsh/site-functions" \
    "${STAGE}/usr/share/fish/vendor_completions.d" \
    "${STAGE}/usr/share/mime/packages" \
    "${STAGE}/usr/share/icons/hicolor/scalable/apps" \
    "${STAGE}/usr/share/icons/hicolor/scalable/actions"

# 1. Binaries
cp "${ROOT_DIR}/target/release/konvert" "${STAGE}/usr/bin/"
cp "${ROOT_DIR}/gui/build/konvert-settings" "${STAGE}/usr/bin/"
chmod 755 "${STAGE}/usr/bin/konvert" "${STAGE}/usr/bin/konvert-settings"

# 2. Desktop entry, AppStream metainfo, man page, license
cp "${ROOT_DIR}/data/desktop/io.github.enesehs.konvert.desktop" "${STAGE}/usr/share/applications/"
cp "${ROOT_DIR}/data/metainfo/io.github.enesehs.konvert.metainfo.xml" "${STAGE}/usr/share/metainfo/"
gzip -9n -c "${ROOT_DIR}/data/man/konvert.1" > "${STAGE}/usr/share/man/man1/konvert.1.gz"
LICENSE_LINE=""
if [ -f "${ROOT_DIR}/LICENSE" ]; then
    cp "${ROOT_DIR}/LICENSE" "${RPM_TOPDIR}/BUILD/LICENSE"
    chmod 644 "${RPM_TOPDIR}/BUILD/LICENSE"
    LICENSE_LINE="%license LICENSE"
fi
chmod 644 \
    "${STAGE}/usr/share/applications/io.github.enesehs.konvert.desktop" \
    "${STAGE}/usr/share/metainfo/io.github.enesehs.konvert.metainfo.xml" \
    "${STAGE}/usr/share/man/man1/konvert.1.gz"

# 3. Dolphin KIO ServiceMenus (isolated XDG_CONFIG_HOME prevents leaking/reading host config.toml)
XDG_CONFIG_HOME="${ISOLATED_CFG_DIR}" "${ROOT_DIR}/target/release/konvert" --sync-menu --menu-dir "${STAGE}/usr/share/kio/servicemenus" --menu-exec "konvert"
chmod 644 "${STAGE}/usr/share/kio/servicemenus"/*.desktop

# 4. Shell completions
"${ROOT_DIR}/target/release/konvert" --completions bash > "${STAGE}/usr/share/bash-completion/completions/konvert"
"${ROOT_DIR}/target/release/konvert" --completions zsh > "${STAGE}/usr/share/zsh/site-functions/_konvert"
"${ROOT_DIR}/target/release/konvert" --completions fish > "${STAGE}/usr/share/fish/vendor_completions.d/konvert.fish"
chmod 644 \
    "${STAGE}/usr/share/bash-completion/completions/konvert" \
    "${STAGE}/usr/share/zsh/site-functions/_konvert" \
    "${STAGE}/usr/share/fish/vendor_completions.d/konvert.fish"

# 5. MIME definitions & icons
if [ -f "${ROOT_DIR}/data/mime/konvert-mime.xml" ]; then
    cp "${ROOT_DIR}/data/mime/konvert-mime.xml" "${STAGE}/usr/share/mime/packages/konvert-mime.xml"
    chmod 644 "${STAGE}/usr/share/mime/packages/konvert-mime.xml"
fi
cp "${ROOT_DIR}/data/icons/logo.svg" "${STAGE}/usr/share/icons/hicolor/scalable/apps/konvert.svg"
cp "${ROOT_DIR}/data/icons/logo.svg" "${STAGE}/usr/share/icons/hicolor/scalable/apps/io.github.enesehs.konvert.svg"
chmod 644 "${STAGE}/usr/share/icons/hicolor/scalable/apps/konvert.svg" "${STAGE}/usr/share/icons/hicolor/scalable/apps/io.github.enesehs.konvert.svg"
if [ -f "${ROOT_DIR}/data/icons/actions/konvert-symbolic.svg" ]; then
    cp "${ROOT_DIR}/data/icons/actions/konvert-symbolic.svg" "${STAGE}/usr/share/icons/hicolor/scalable/apps/konvert-symbolic.svg"
    chmod 644 "${STAGE}/usr/share/icons/hicolor/scalable/apps/konvert-symbolic.svg"
fi

if [ -d "${ROOT_DIR}/data/icons/actions" ]; then
    cp -f "${ROOT_DIR}/data/icons/actions/"*.svg "${STAGE}/usr/share/icons/hicolor/scalable/actions/"
    chmod 644 "${STAGE}/usr/share/icons/hicolor/scalable/actions/"*.svg
fi

for SIZE in 16 24 32 48 64 128 256; do
    DIR="${STAGE}/usr/share/icons/hicolor/${SIZE}x${SIZE}/apps"
    mkdir -p "${DIR}"
    if command -v rsvg-convert >/dev/null 2>&1; then
        rsvg-convert -w "${SIZE}" -h "${SIZE}" "${ROOT_DIR}/data/icons/logo.svg" -o "${DIR}/konvert.png"
    elif command -v magick >/dev/null 2>&1; then
        magick -background none -density 300 "${ROOT_DIR}/data/icons/logo.svg" -resize "${SIZE}x${SIZE}" "${DIR}/konvert.png"
    fi
    if [ -f "${DIR}/konvert.png" ]; then
        cp "${DIR}/konvert.png" "${DIR}/io.github.enesehs.konvert.png"
        chmod 644 "${DIR}/konvert.png" "${DIR}/io.github.enesehs.konvert.png"
    fi
done

ICON_FILES="$(find "${STAGE}/usr/share/icons/hicolor" -type f | sed "s|^${STAGE}||" | sort)"

# 6. Generate .spec file (AutoReqProv disabled for cross-distro Fedora/openSUSE compatibility)
SPEC_FILE="${RPM_TOPDIR}/SPECS/${PKG_NAME}.spec"
cat << EOF > "${SPEC_FILE}"
%define _build_id_links none
%define debug_package %{nil}

Name:           ${PKG_NAME}
Version:        ${VERSION}
Release:        1
Summary:        Offline right-click file converter and optimizer for Linux and KDE Plasma
License:        GPL-3.0-or-later
URL:            https://github.com/enesehs/konvert
AutoReqProv:    no
Requires:       (qt6-qtbase-gui or libQt6Gui6)
Requires:       (qt6-qtsvg or libQt6Svg6)
Requires:       (ffmpeg or ffmpeg-free)
Requires:       ImageMagick
Recommends:     poppler-utils
Recommends:     ghostscript
Recommends:     libreoffice
Recommends:     libjxl-tools
Recommends:     potrace
Recommends:     qpdf
Recommends:     oxipng

%description
Konvert is a fast, offline, parallel right-click file converter and optimizer
for Linux file managers (Dolphin, Nemo, Thunar, Nautilus) and the terminal.

%install
cp -a "${STAGE}/." %{buildroot}/

%post
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t /usr/share/icons/hicolor 2>/dev/null || true
fi
if command -v update-mime-database >/dev/null 2>&1; then
    update-mime-database /usr/share/mime 2>/dev/null || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications 2>/dev/null || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 --noincremental 2>/dev/null || true
fi

%postun
if [ "\$1" -eq 0 ]; then
    if command -v gtk-update-icon-cache >/dev/null 2>&1; then
        gtk-update-icon-cache -f -t /usr/share/icons/hicolor 2>/dev/null || true
    fi
    if command -v update-mime-database >/dev/null 2>&1; then
        update-mime-database /usr/share/mime 2>/dev/null || true
    fi
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database -q /usr/share/applications 2>/dev/null || true
    fi
    if command -v kbuildsycoca6 >/dev/null 2>&1; then
        kbuildsycoca6 --noincremental 2>/dev/null || true
    fi
fi

%files
${LICENSE_LINE}
/usr/bin/konvert
/usr/bin/konvert-settings
/usr/share/applications/io.github.enesehs.konvert.desktop
/usr/share/metainfo/io.github.enesehs.konvert.metainfo.xml
/usr/share/man/man1/konvert.1.gz
/usr/share/kio/servicemenus/*.desktop
/usr/share/bash-completion/completions/konvert
/usr/share/zsh/site-functions/_konvert
/usr/share/fish/vendor_completions.d/konvert.fish
/usr/share/mime/packages/konvert-mime.xml
${ICON_FILES}
EOF

rpmbuild --define "_topdir ${RPM_TOPDIR}" --target "${RPM_ARCH}" -bb "${SPEC_FILE}"

BUILT_RPM="$(find "${RPM_TOPDIR}/RPMS" -name '*.rpm' | head -n 1)"
if [ -z "${BUILT_RPM}" ] || [ ! -f "${BUILT_RPM}" ]; then
    echo "Error: rpmbuild did not produce an .rpm file." >&2
    exit 1
fi

cp "${BUILT_RPM}" "${OUTPUT_RPM}"
rm -rf "${RPM_TOPDIR}"

echo "[OK] RPM package created successfully:"
echo "   ${OUTPUT_RPM}"
ls -lh "${OUTPUT_RPM}"
