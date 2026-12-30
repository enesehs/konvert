#!/usr/bin/env bash
# ==============================================================================
#  Konvert - Universal One-Line Installer
#  Host: https://raw.githubusercontent.com/enesehs/konvert/main/scripts/web-install.sh
#  Usage: curl -fsSL https://raw.githubusercontent.com/enesehs/konvert/main/scripts/web-install.sh | bash
# ==============================================================================

set -euo pipefail

BOLD="\033[1m"
GREEN="\033[32m"
CYAN="\033[36m"
YELLOW="\033[33m"
RED="\033[31m"
RESET="\033[0m"

REPO="enesehs/konvert"
SKIP_VERIFY=false

for arg in "$@"; do
    case "${arg}" in
        --skip-verify)
            SKIP_VERIFY=true
            ;;
    esac
done

# Detect execution context (root / sudo vs standard user)
if [ "$(id -u)" -eq 0 ] && [ -n "${SUDO_USER:-}" ]; then
    REAL_USER="${SUDO_USER}"
    REAL_HOME="$(getent passwd "${SUDO_USER}" | cut -d: -f6 || true)"
else
    REAL_USER="$(id -un)"
    REAL_HOME="${HOME:-}"
fi

if [ -z "${REAL_USER}" ] || ! id "${REAL_USER}" >/dev/null 2>&1; then
    echo -e "${RED}Error: Could not resolve a valid target user (REAL_USER='${REAL_USER}').${RESET}" >&2
    exit 1
fi

if [ -z "${REAL_HOME}" ] || [ "${REAL_HOME}" = "/" ] || [ ! -d "${REAL_HOME}" ]; then
    echo -e "${RED}Error: Could not resolve a valid home directory (REAL_HOME='${REAL_HOME}').${RESET}" >&2
    exit 1
fi

if [[ "${REAL_HOME}" =~ [[:space:]] ]]; then
    echo -e "${RED}Error: Home directory path '${REAL_HOME}' contains whitespace, which is unsupported.${RESET}" >&2
    exit 1
fi

run_as_real_user() {
    if [ "$(id -u)" -eq 0 ] && [ -n "${SUDO_USER:-}" ]; then
        local real_uid
        real_uid="$(id -u "${REAL_USER}")"
        local env_args=(
            "USER=${REAL_USER}"
            "HOME=${REAL_HOME}"
            "PATH=${REAL_HOME}/.cargo/bin:${PATH}"
            "XDG_CONFIG_HOME=${REAL_HOME}/.config"
            "XDG_DATA_HOME=${REAL_HOME}/.local/share"
            "XDG_CACHE_HOME=${REAL_HOME}/.cache"
        )
        if [ -S "/run/user/${real_uid}/bus" ]; then
            env_args+=(
                "XDG_RUNTIME_DIR=/run/user/${real_uid}"
                "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/${real_uid}/bus"
            )
        fi
        if [ -n "${QT_PLUGIN_PATH:-}" ]; then
            env_args+=("QT_PLUGIN_PATH=${QT_PLUGIN_PATH}")
        fi
        sudo -u "${REAL_USER}" env "${env_args[@]}" "$@"
    else
        "$@"
    fi
}

INSTALL_DIR="${REAL_HOME}/.local/bin"
ICON_DIR="${REAL_HOME}/.local/share/icons/hicolor"
DESKTOP_DIR="${REAL_HOME}/.local/share/applications"
METAINFO_DIR="${REAL_HOME}/.local/share/metainfo"
SERVICEMENU_DIR="${REAL_HOME}/.local/share/kio/servicemenus"
TEMP_DIR="$(mktemp -d)"

cleanup() {
    rm -rf "${TEMP_DIR}"
}
trap cleanup EXIT

echo -e "${CYAN}${BOLD}"
cat << "EOF"
  _  __                          _   
 | |/ /___  _ ____   _____ _ __ | |_ 
 | ' // _ \| '_ \ \ / / _ \ '__|| __|
 | . \ (_) | | | \ V /  __/ |   | |_ 
 |_|\_\___/|_| |_|\_/ \___|_|    \__|
EOF
echo -e " Native File Converter for Linux & KDE Plasma${RESET}"
echo -e " --------------------------------------------------\n"

# 1. OS & Architecture Check
OS="$(uname -s)"
ARCH="$(uname -m)"

if [ "${OS}" != "Linux" ]; then
    echo -e "${RED}Error: Konvert only supports Linux operating systems.${RESET}"
    exit 1
fi

if [ "${ARCH}" != "x86_64" ] && [ "${ARCH}" != "aarch64" ]; then
    echo -e "${RED}Error: Unsupported architecture: ${ARCH}.${RESET}"
    exit 1
fi

echo -e "==> 1. Checking system directories..."
mkdir -p "${INSTALL_DIR}"
mkdir -p "${DESKTOP_DIR}"
mkdir -p "${METAINFO_DIR}"
mkdir -p "${ICON_DIR}/scalable/apps"
mkdir -p "${ICON_DIR}/scalable/actions"
mkdir -p "${SERVICEMENU_DIR}"

# PATH check
if [[ ":$PATH:" != *":${INSTALL_DIR}:"* ]]; then
    echo -e "${YELLOW}Notice: ${INSTALL_DIR} is not currently in your PATH.${RESET}"
    echo -e "Add this to your shell profile (~/.bashrc or ~/.zshrc): export PATH=\"\$HOME/.local/bin:\$PATH\""
fi

# 2. Download / Install Binaries
echo -e "==> 2. Fetching Konvert release package..."

fetch_file() {
    local url="$1"
    local dest="$2"
    if command -v curl >/dev/null 2>&1; then
        curl -sSL -f -o "${dest}" "${url}" 2>/dev/null
    elif command -v wget >/dev/null 2>&1; then
        wget -q -O "${dest}" "${url}" 2>/dev/null
    else
        return 1
    fi
}

resolve_latest_tag() {
    local tag=""
    if command -v curl >/dev/null 2>&1; then
        tag="$(curl -sSL -o /dev/null -w "%{url_effective}" "https://github.com/${REPO}/releases/latest" 2>/dev/null | sed 's#.*/tag/##' | tr -d '\r\n' || true)"
    elif command -v wget >/dev/null 2>&1; then
        tag="$(wget -q --max-redirect=10 --server-response -O /dev/null "https://github.com/${REPO}/releases/latest" 2>&1 \
            | awk '/^  Location:/{url=$2} END{sub(".*/tag/", "", url); gsub(/\r/, "", url); print url}' || true)"
    fi
    if [[ "${tag}" =~ ^v[0-9] ]]; then
        printf '%s' "${tag}"
    fi
}

DOWNLOAD_SUCCESS=false
LATEST_TAG="$(resolve_latest_tag)"
if [[ "${LATEST_TAG}" =~ ^v[0-9] ]]; then
    VERSIONED_URL="https://github.com/${REPO}/releases/download/${LATEST_TAG}/konvert-${LATEST_TAG}-linux-${ARCH}.tar.gz"
else
    LATEST_TAG=""
    VERSIONED_URL=""
fi
FALLBACK_URL="https://github.com/${REPO}/releases/latest/download/konvert-linux-${ARCH}.tar.gz"

if [ -n "${VERSIONED_URL}" ] && fetch_file "${VERSIONED_URL}" "${TEMP_DIR}/konvert.tar.gz"; then
    DOWNLOAD_SUCCESS=true
elif fetch_file "${FALLBACK_URL}" "${TEMP_DIR}/konvert.tar.gz"; then
    DOWNLOAD_SUCCESS=true
fi

if [ "${DOWNLOAD_SUCCESS}" != true ]; then
    echo -e "${RED}Error: Failed to download a verified Konvert release package for Linux ${ARCH}.${RESET}" >&2
    echo -e "Check your network connection or download a release archive directly from:" >&2
    echo -e "  https://github.com/${REPO}/releases" >&2
    exit 1
fi

echo -e "${GREEN}[OK] Release package downloaded successfully.${RESET}"

# Verify sha256 checksum strictly against SHA256SUMS.txt unless --skip-verify is passed
EXPECTED_HASH=""
SUMS_URL="https://github.com/${REPO}/releases/latest/download/SHA256SUMS.txt"
if [ -n "${LATEST_TAG}" ]; then
    SUMS_URL="https://github.com/${REPO}/releases/download/${LATEST_TAG}/SHA256SUMS.txt"
fi
if fetch_file "${SUMS_URL}" "${TEMP_DIR}/SHA256SUMS.txt"; then
    EXPECTED_HASH="$(grep -E "konvert(-[^[:space:]]+)?-linux-${ARCH}\.tar\.gz$" "${TEMP_DIR}/SHA256SUMS.txt" | head -n 1 | awk '{print $1}' || true)"
    if ! [[ "${EXPECTED_HASH}" =~ ^[0-9a-fA-F]{64}$ ]]; then
        EXPECTED_HASH=""
    fi
fi

if [ -n "${EXPECTED_HASH}" ]; then
    echo "==> Verifying package SHA-256 checksum..."
    ACTUAL_HASH="$(sha256sum "${TEMP_DIR}/konvert.tar.gz" | awk '{print $1}')"
    if [ "${EXPECTED_HASH,,}" != "${ACTUAL_HASH,,}" ]; then
        echo -e "${RED}Error: Checksum mismatch! Expected ${EXPECTED_HASH}, got ${ACTUAL_HASH}${RESET}" >&2
        exit 1
    fi
    echo -e "${GREEN}[OK] Checksum verified (${ACTUAL_HASH:0:16}...)${RESET}"
elif [ "${SKIP_VERIFY}" = true ]; then
    echo -e "${YELLOW}Warning: No release checksum found in SHA256SUMS.txt; skipping verification (--skip-verify).${RESET}"
else
    echo -e "${RED}Error: Unable to download or parse release SHA256SUMS.txt. Pass --skip-verify to bypass.${RESET}" >&2
    exit 1
fi

tar -xzf "${TEMP_DIR}/konvert.tar.gz" -C "${TEMP_DIR}"

BUNDLED_INSTALLER="$(find "${TEMP_DIR}" -maxdepth 2 -type f -name "install.sh" | head -n 1 || true)"
if [ -n "${BUNDLED_INSTALLER}" ] && [ -f "${BUNDLED_INSTALLER}" ]; then
    chmod +x "${BUNDLED_INSTALLER}" 2>/dev/null || true
    bash "${BUNDLED_INSTALLER}"
    exit $?
fi

rm -f "${INSTALL_DIR}/konvert" "${INSTALL_DIR}/konvert-settings" 2>/dev/null || true
find "${TEMP_DIR}" -type f -name "konvert" -exec cp -f {} "${INSTALL_DIR}/konvert" \;
find "${TEMP_DIR}" -type f -name "konvert-settings" -exec cp -f {} "${INSTALL_DIR}/konvert-settings" \;
find "${TEMP_DIR}" -type f -name "io.github.enesehs.konvert.desktop" -exec cp -f {} "${DESKTOP_DIR}/" \;
if [ "${INSTALL_DIR}" != "/usr/bin" ] && [ -f "${DESKTOP_DIR}/io.github.enesehs.konvert.desktop" ]; then
    sed -i "s|^Exec=.*|Exec=${INSTALL_DIR}/konvert-settings|" "${DESKTOP_DIR}/io.github.enesehs.konvert.desktop"
fi
find "${TEMP_DIR}" -type f -name "io.github.enesehs.konvert.metainfo.xml" -exec cp -f {} "${METAINFO_DIR}/" \;
chmod 644 "${METAINFO_DIR}/io.github.enesehs.konvert.metainfo.xml" 2>/dev/null || true
find "${TEMP_DIR}" -type f -name "logo.svg" -exec cp -f {} "${ICON_DIR}/scalable/apps/konvert.svg" \;
[ -f "${ICON_DIR}/scalable/apps/konvert.svg" ] && cp -f "${ICON_DIR}/scalable/apps/konvert.svg" "${ICON_DIR}/scalable/apps/io.github.enesehs.konvert.svg" 2>/dev/null || true
[ -f "${ICON_DIR}/scalable/apps/konvert.svg" ] && cp -f "${ICON_DIR}/scalable/apps/konvert.svg" "${ICON_DIR}/scalable/actions/konvert.svg" 2>/dev/null || true
find "${TEMP_DIR}" -type f -name "konvert-symbolic.svg" -exec cp -f {} "${ICON_DIR}/scalable/apps/konvert-symbolic.svg" \; 2>/dev/null || true
[ -f "${ICON_DIR}/scalable/apps/konvert-symbolic.svg" ] && cp -f "${ICON_DIR}/scalable/apps/konvert-symbolic.svg" "${ICON_DIR}/scalable/actions/konvert-symbolic.svg" 2>/dev/null || true
find "${TEMP_DIR}" -type f \( -path "*/icons/actions/*.svg" -o -path "*/icons/*.svg" \) ! -name "logo.svg" -exec cp -f {} "${ICON_DIR}/scalable/actions/" \; 2>/dev/null || true
if [ -f "${ICON_DIR}/scalable/apps/konvert.svg" ]; then
    for size in 16 24 32 48 64 128 256 512; do
        mkdir -p "${ICON_DIR}/${size}x${size}/apps"
        if command -v rsvg-convert >/dev/null 2>&1; then
            rsvg-convert -w "${size}" -h "${size}" "${ICON_DIR}/scalable/apps/konvert.svg" -o "${ICON_DIR}/${size}x${size}/apps/konvert.png" 2>/dev/null || true
        elif command -v magick >/dev/null 2>&1; then
            magick -background none "${ICON_DIR}/scalable/apps/konvert.svg" -resize "${size}x${size}" "${ICON_DIR}/${size}x${size}/apps/konvert.png" 2>/dev/null || true
        fi
        if [ -f "${ICON_DIR}/${size}x${size}/apps/konvert.png" ]; then
            cp -f "${ICON_DIR}/${size}x${size}/apps/konvert.png" "${ICON_DIR}/${size}x${size}/apps/io.github.enesehs.konvert.png" 2>/dev/null || true
        fi
    done
fi
mkdir -p "${REAL_HOME}/.local/share/mime/packages" 2>/dev/null || true
find "${TEMP_DIR}" -type f -name "konvert-mime.xml" -exec cp -f {} "${REAL_HOME}/.local/share/mime/packages/konvert-mime.xml" \; 2>/dev/null || true
if command -v update-mime-database >/dev/null 2>&1; then
    run_as_real_user update-mime-database "${REAL_HOME}/.local/share/mime" >/dev/null 2>&1 || true
fi

chmod 755 "${INSTALL_DIR}/konvert" 2>/dev/null || true
chmod 755 "${INSTALL_DIR}/konvert-settings" 2>/dev/null || true
chmod 644 "${DESKTOP_DIR}/io.github.enesehs.konvert.desktop" 2>/dev/null || true

# Install Man page & Shell completions
MAN_DIR="${REAL_HOME}/.local/share/man/man1"
BASH_COMP_DIR="${REAL_HOME}/.local/share/bash-completion/completions"
FISH_COMP_DIR="${REAL_HOME}/.config/fish/completions"
ZSH_COMP_DIR="${REAL_HOME}/.local/share/zsh/site-functions"
mkdir -p "${MAN_DIR}" "${BASH_COMP_DIR}" "${FISH_COMP_DIR}" "${ZSH_COMP_DIR}" 2>/dev/null || true
find "${TEMP_DIR}" -type f -name "konvert.1" -exec cp -f {} "${MAN_DIR}/konvert.1" \; 2>/dev/null || true
chmod 644 "${MAN_DIR}/konvert.1" 2>/dev/null || true
run_as_real_user "${INSTALL_DIR}/konvert" --completions bash > "${BASH_COMP_DIR}/konvert" 2>/dev/null || true
run_as_real_user "${INSTALL_DIR}/konvert" --completions fish > "${FISH_COMP_DIR}/konvert.fish" 2>/dev/null || true
run_as_real_user "${INSTALL_DIR}/konvert" --completions zsh > "${ZSH_COMP_DIR}/_konvert" 2>/dev/null || true
chmod 644 "${BASH_COMP_DIR}/konvert" "${FISH_COMP_DIR}/konvert.fish" "${ZSH_COMP_DIR}/_konvert" 2>/dev/null || true

# 3. Synchronize File Manager Context Menus
echo -e "==> 3. Integrating file manager right-click menus..."
run_as_real_user "${INSTALL_DIR}/konvert" --install-all >/dev/null 2>&1 || true
run_as_real_user "${INSTALL_DIR}/konvert" --sync-menu --menu-dir "${SERVICEMENU_DIR}" >/dev/null 2>&1 || true
if compgen -G "${SERVICEMENU_DIR}/konvert_*.desktop" >/dev/null; then
    chmod -f 755 "${SERVICEMENU_DIR}"/konvert_*.desktop 2>/dev/null || true
fi

# Verify Qt6 runtime shared libraries for konvert-settings
if [ -f "${INSTALL_DIR}/konvert-settings" ] && command -v ldd >/dev/null 2>&1; then
    LDD_OUT="$(ldd "${INSTALL_DIR}/konvert-settings" 2>&1 || true)"
    if echo "${LDD_OUT}" | grep -q "=> not found"; then
        echo -e "${YELLOW}[WARN] Missing Qt6 runtime libraries detected for konvert-settings:${RESET}"
        echo "${LDD_OUT}" | grep "=> not found" || true
        INSTALL_CMD=""
        if command -v apt-get >/dev/null 2>&1; then
            if command -v apt-cache >/dev/null 2>&1 && apt-cache show libqt6widgets6t64 2>/dev/null | grep -q '^Filename:'; then
                INSTALL_CMD="apt-get update && apt-get install -y libqt6widgets6t64 libqt6gui6t64 libqt6core6t64 libqt6network6t64 libqt6svg6"
            else
                INSTALL_CMD="apt-get update && apt-get install -y libqt6widgets6 libqt6gui6 libqt6core6 libqt6network6 libqt6svg6"
            fi
        elif command -v dnf >/dev/null 2>&1; then
            INSTALL_CMD="dnf install -y qt6-qtbase qt6-qtsvg"
        elif command -v zypper >/dev/null 2>&1; then
            INSTALL_CMD="zypper install -y libQt6Core6 libQt6Gui6 libQt6Widgets6 libQt6Network6 libQt6Svg6"
        elif command -v pacman >/dev/null 2>&1; then
            INSTALL_CMD="pacman -S --needed qt6-base qt6-svg"
        fi
        if [ -n "${INSTALL_CMD}" ]; then
            if [ "$(id -u)" -eq 0 ]; then
                sh -c "${INSTALL_CMD}" || echo -e "${YELLOW}Run manually: sudo ${INSTALL_CMD}${RESET}" >&2
            elif command -v sudo >/dev/null 2>&1 && [ -r /dev/tty ]; then
                printf "Install missing Qt6 runtime libraries now with sudo? [Y/n] " > /dev/tty
                read -r REPLY < /dev/tty || REPLY="n"
                if [ -z "${REPLY}" ] || [[ "${REPLY}" =~ ^[YyEe]$ ]]; then
                    sudo sh -c "${INSTALL_CMD}" || echo -e "${YELLOW}Run manually: sudo ${INSTALL_CMD}${RESET}" >&2
                else
                    echo -e "${YELLOW}To fix konvert-settings, run: sudo ${INSTALL_CMD}${RESET}" >&2
                fi
            else
                echo -e "${YELLOW}To fix konvert-settings, run: sudo ${INSTALL_CMD}${RESET}" >&2
            fi
        fi
    elif echo "${LDD_OUT}" | grep -q "version .* not found"; then
        echo -e "${YELLOW}[WARN] konvert-settings requires a newer system library version than installed on this host:${RESET}"
        echo "${LDD_OUT}" | grep "version .* not found" || true
        echo -e "${YELLOW}Use the AppImage release or build the GUI locally against your system Qt6.${RESET}"
    fi
fi

# Update desktop & icon caches
if command -v update-desktop-database >/dev/null 2>&1; then
    run_as_real_user update-desktop-database "${DESKTOP_DIR}" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    run_as_real_user gtk-update-icon-cache -f -t "${ICON_DIR}" >/dev/null 2>&1 || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
    run_as_real_user kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
fi

# Fix ownership if run with sudo
if [ "$(id -u)" -eq 0 ] && [ -n "${SUDO_USER:-}" ]; then
    chown -R "${REAL_USER}:" "${INSTALL_DIR}/konvert" 2>/dev/null || true
    [ -f "${INSTALL_DIR}/konvert-settings" ] && chown -R "${REAL_USER}:" "${INSTALL_DIR}/konvert-settings" 2>/dev/null || true
    chown -R "${REAL_USER}:" "${DESKTOP_DIR}/io.github.enesehs.konvert.desktop" "${METAINFO_DIR}/io.github.enesehs.konvert.metainfo.xml" 2>/dev/null || true
    chown -R "${REAL_USER}:" "${SERVICEMENU_DIR}" 2>/dev/null || true
    chown -R "${REAL_USER}:" "${ICON_DIR}" "${REAL_HOME}/.local/share/mime" 2>/dev/null || true
    chown -R "${REAL_USER}:" "${MAN_DIR}" "${BASH_COMP_DIR}" "${FISH_COMP_DIR}" "${ZSH_COMP_DIR}" 2>/dev/null || true
fi

echo -e "\n${GREEN}${BOLD}[OK] Konvert installed successfully!${RESET}"
echo -e "--------------------------------------------------"
echo -e "• Open settings GUI:                ${CYAN}konvert -s${RESET}"
echo -e "• Convert files via CLI:            ${CYAN}konvert -t webp image.png${RESET}"
echo -e "• In Dolphin file manager:          ${BOLD}Right-click${RESET} any image or video to use Konvert."
echo -e "• Website: ${CYAN}https://enesehs.dev${RESET} • GitHub: ${CYAN}https://github.com/${REPO}${RESET}\n"
