#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# İki yerleşim desteklenir:
#   1) Kaynak ağacı:  <repo>/scripts/install.sh   (ROOT = repo kökü)
#   2) Release tarball: <paket>/install.sh + hazır binary'ler (ROOT = paket dizini)
if [ -f "${SCRIPT_DIR}/Cargo.toml" ]; then
  ROOT_DIR="${SCRIPT_DIR}"
elif [ -f "${SCRIPT_DIR}/../Cargo.toml" ]; then
  ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
else
  ROOT_DIR="${SCRIPT_DIR}"
fi
cd "${ROOT_DIR}"

PREBUILT=0
if [ -x "${SCRIPT_DIR}/konvert" ] && [ -x "${SCRIPT_DIR}/konvert-settings" ]; then
  PREBUILT=1
fi

# Detect execution context (root / sudo vs standard user)
if [ "$(id -u)" -eq 0 ] && [ -n "${SUDO_USER:-}" ]; then
  REAL_USER="${SUDO_USER}"
  REAL_HOME="$(getent passwd "${SUDO_USER}" | cut -d: -f6 || true)"
else
  REAL_USER="$(id -un)"
  REAL_HOME="${HOME:-}"
fi

if [ -z "${REAL_USER}" ] || ! id "${REAL_USER}" >/dev/null 2>&1; then
  echo "Error: Could not resolve a valid target user (REAL_USER='${REAL_USER}')." >&2
  exit 1
fi

if [ -z "${REAL_HOME}" ] || [ "${REAL_HOME}" = "/" ] || [ ! -d "${REAL_HOME}" ]; then
  echo "Error: Could not resolve a valid home directory (REAL_HOME='${REAL_HOME}')." >&2
  exit 1
fi

if [[ "${REAL_HOME}" =~ [[:space:]] ]]; then
  echo "Error: Home directory path '${REAL_HOME}' contains whitespace, which is unsupported." >&2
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

resolve_user_qt_plugin_path() {
  local qpp="${QT_PLUGIN_PATH:-}"
  if [ -z "${qpp}" ] && [ "$(id -u)" -eq 0 ] && [ -n "${SUDO_USER:-}" ]; then
    if command -v systemctl >/dev/null 2>&1; then
      qpp="$(run_as_real_user systemctl --user show-environment 2>/dev/null | sed -n 's/^QT_PLUGIN_PATH=//p' | head -n 1 || true)"
    fi
    if [ -z "${qpp}" ] && [ -d "${REAL_HOME}/.config/environment.d" ]; then
      qpp="$(grep -h '^QT_PLUGIN_PATH=' "${REAL_HOME}/.config/environment.d/"*.conf 2>/dev/null | tail -n 1 | cut -d= -f2- || true)"
    fi
  fi
  printf '%s' "${qpp}"
}

qt_plugin_path_contains() {
  local target="${1%/}"
  local rest="${2:-}"
  local entry
  while [ -n "${rest}" ]; do
    if [[ "${rest}" == *:* ]]; then
      entry="${rest%%:*}"
      rest="${rest#*:}"
    else
      entry="${rest}"
      rest=""
    fi
    if [ -n "${entry}" ] && [ "${entry%/}" = "${target}" ]; then
      return 0
    fi
  done
  return 1
}

if [ "${PREBUILT}" -eq 1 ]; then
  echo "==> 1. Using prebuilt binaries from ${SCRIPT_DIR} (no compilation needed)."
else
  echo "==> 1. Building Rust Core Engine (konvert)..."
  run_as_real_user cargo build --release --locked

  echo "==> 2. Building Qt6 / KDE Settings GUI (konvert-settings)..."
  if command -v cmake >/dev/null 2>&1; then
    run_as_real_user cmake -B gui/build -S gui -DCMAKE_BUILD_TYPE=Release
    run_as_real_user cmake --build gui/build
  else
    echo "Warning: cmake not found; the settings GUI will not be installed." >&2
  fi

  if [ -f "${ROOT_DIR}/integration/kde/CMakeLists.txt" ] && command -v cmake >/dev/null 2>&1; then
    echo "==> 3. Building optional KDE Dolphin native KF6 plugin (konvertfileitemaction.so)..."
    if run_as_real_user cmake -B integration/kde/build -S integration/kde -DCMAKE_BUILD_TYPE=Release >/dev/null 2>&1; then
      if run_as_real_user cmake --build integration/kde/build; then
        echo "[OK] Built native Dolphin KF6 plugin."
      else
        echo "[WARN] Optional Dolphin KF6 plugin build failed; using .desktop ServiceMenus fallback for Dolphin." >&2
        rm -rf integration/kde/build 2>/dev/null || true
      fi
    else
      echo "[INFO] KDE KF6 KIO headers not found; using .desktop ServiceMenus fallback for Dolphin."
      rm -rf integration/kde/build 2>/dev/null || true
    fi
  fi
fi

INSTALL_DIR="${REAL_HOME}/.local/bin"
ICON_DIR="${REAL_HOME}/.local/share/icons/hicolor"
DESKTOP_DIR="${REAL_HOME}/.local/share/applications"
METAINFO_DIR="${REAL_HOME}/.local/share/metainfo"
SERVICEMENU_DIR="${REAL_HOME}/.local/share/kio/servicemenus"
DOLPHIN_PLUGIN_ROOT="${REAL_HOME}/.local/lib/qt6/plugins"
DOLPHIN_PLUGIN_DIR="${DOLPHIN_PLUGIN_ROOT}/kf6/kfileitemaction"
DOLPHIN_PLUGIN_INSTALLED=0

mkdir -p "${INSTALL_DIR}"
mkdir -p "${DESKTOP_DIR}"
mkdir -p "${METAINFO_DIR}"
mkdir -p "${SERVICEMENU_DIR}"

echo "==> Copying binaries to ${INSTALL_DIR}..."
# Remove existing targets first to avoid ETXTBSY (Text file busy) or root-owned permission lockouts
rm -f "${INSTALL_DIR}/konvert" 2>/dev/null || sudo rm -f "${INSTALL_DIR}/konvert" 2>/dev/null || true

if [ "${PREBUILT}" -eq 1 ]; then
  install -m 755 "${SCRIPT_DIR}/konvert" "${INSTALL_DIR}/konvert"
  rm -f "${INSTALL_DIR}/konvert-settings" 2>/dev/null || sudo rm -f "${INSTALL_DIR}/konvert-settings" 2>/dev/null || true
  install -m 755 "${SCRIPT_DIR}/konvert-settings" "${INSTALL_DIR}/konvert-settings"
else
  install -m 755 target/release/konvert "${INSTALL_DIR}/konvert"

  if [ -f gui/build/konvert-settings ]; then
    rm -f "${INSTALL_DIR}/konvert-settings" 2>/dev/null || sudo rm -f "${INSTALL_DIR}/konvert-settings" 2>/dev/null || true
    install -m 755 gui/build/konvert-settings "${INSTALL_DIR}/konvert-settings"
  fi
fi

DOLPHIN_PLUGIN_SRC=""
if [ "${PREBUILT}" -eq 1 ] && [ -f "${SCRIPT_DIR}/konvertfileitemaction.so" ]; then
  DOLPHIN_PLUGIN_SRC="${SCRIPT_DIR}/konvertfileitemaction.so"
elif [ -f "${ROOT_DIR}/integration/kde/build/konvertfileitemaction.so" ]; then
  DOLPHIN_PLUGIN_SRC="${ROOT_DIR}/integration/kde/build/konvertfileitemaction.so"
elif [ -f "${SCRIPT_DIR}/konvertfileitemaction.so" ]; then
  DOLPHIN_PLUGIN_SRC="${SCRIPT_DIR}/konvertfileitemaction.so"
fi

if [ -n "${DOLPHIN_PLUGIN_SRC}" ]; then
  echo "==> Installing optional KDE Dolphin native KF6 plugin to ${DOLPHIN_PLUGIN_DIR}..."
  mkdir -p "${DOLPHIN_PLUGIN_DIR}"
  rm -f "${DOLPHIN_PLUGIN_DIR}/konvertfileitemaction.so" 2>/dev/null || sudo rm -f "${DOLPHIN_PLUGIN_DIR}/konvertfileitemaction.so" 2>/dev/null || true
  install -m 755 "${DOLPHIN_PLUGIN_SRC}" "${DOLPHIN_PLUGIN_DIR}/konvertfileitemaction.so"
  DOLPHIN_PLUGIN_INSTALLED=1
fi

echo "==> Installing system icons (KDE & Hicolor) & Lucide action icons..."
mkdir -p "${ICON_DIR}/scalable/apps"
mkdir -p "${ICON_DIR}/scalable/actions"

cp -f "${ROOT_DIR}/data/icons/logo.svg" "${ICON_DIR}/scalable/apps/konvert.svg"
cp -f "${ROOT_DIR}/data/icons/logo.svg" "${ICON_DIR}/scalable/apps/io.github.enesehs.konvert.svg"
cp -f "${ROOT_DIR}/data/icons/logo.svg" "${ICON_DIR}/scalable/actions/konvert.svg"
[ -f "${ROOT_DIR}/data/icons/actions/konvert-symbolic.svg" ] && cp -f "${ROOT_DIR}/data/icons/actions/konvert-symbolic.svg" "${ICON_DIR}/scalable/apps/konvert-symbolic.svg"
[ -f "${ROOT_DIR}/data/icons/actions/konvert-symbolic.svg" ] && cp -f "${ROOT_DIR}/data/icons/actions/konvert-symbolic.svg" "${ICON_DIR}/scalable/actions/konvert-symbolic.svg"

# Copy Lucide action icons for right-click context menu
if [ -d "${ROOT_DIR}/data/icons/actions" ]; then
  cp -f "${ROOT_DIR}/data/icons/actions/"*.svg "${ICON_DIR}/scalable/actions/" 2>/dev/null || true
fi

# Install custom MIME types (e.g. application/x-udf for *.udf)
MIME_DIR="${REAL_HOME}/.local/share/mime/packages"
mkdir -p "${MIME_DIR}"
if [ -f "${ROOT_DIR}/data/mime/konvert-mime.xml" ]; then
  cp -f "${ROOT_DIR}/data/mime/konvert-mime.xml" "${MIME_DIR}/konvert-mime.xml"
  chmod 644 "${MIME_DIR}/konvert-mime.xml" 2>/dev/null || true
  if command -v update-mime-database >/dev/null 2>&1; then
    run_as_real_user update-mime-database "${REAL_HOME}/.local/share/mime" 2>/dev/null || true
  fi
fi

for size in 16 24 32 48 64 128 256 512; do
  mkdir -p "${ICON_DIR}/${size}x${size}/apps"
  if command -v rsvg-convert >/dev/null 2>&1; then
    rsvg-convert -w $size -h $size "${ROOT_DIR}/data/icons/logo.svg" -o "${ICON_DIR}/${size}x${size}/apps/konvert.png" 2>/dev/null || true
  elif command -v magick >/dev/null 2>&1; then
    magick -background none "${ROOT_DIR}/data/icons/logo.svg" -resize ${size}x${size} "${ICON_DIR}/${size}x${size}/apps/konvert.png" 2>/dev/null || true
  fi
  if [ -f "${ICON_DIR}/${size}x${size}/apps/konvert.png" ]; then
    cp -f "${ICON_DIR}/${size}x${size}/apps/konvert.png" "${ICON_DIR}/${size}x${size}/apps/io.github.enesehs.konvert.png" 2>/dev/null || true
  fi
done

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  run_as_real_user gtk-update-icon-cache -f -t "${ICON_DIR}" 2>/dev/null || true
fi

if command -v kbuildsycoca6 >/dev/null 2>&1; then
  run_as_real_user kbuildsycoca6 --noincremental 2>/dev/null || true
fi

echo "==> Installing desktop launcher and AppStream metainfo..."
cp -f "${ROOT_DIR}/data/desktop/io.github.enesehs.konvert.desktop" "${DESKTOP_DIR}/"
if [ "${INSTALL_DIR}" != "/usr/bin" ] && [ -f "${INSTALL_DIR}/konvert-settings" ]; then
  sed -i "s|^Exec=.*|Exec=${INSTALL_DIR}/konvert-settings|" "${DESKTOP_DIR}/io.github.enesehs.konvert.desktop"
fi
cp -f "${ROOT_DIR}/data/metainfo/io.github.enesehs.konvert.metainfo.xml" "${METAINFO_DIR}/"
chmod 644 "${DESKTOP_DIR}/io.github.enesehs.konvert.desktop" "${METAINFO_DIR}/io.github.enesehs.konvert.metainfo.xml" 2>/dev/null || true
if command -v update-desktop-database >/dev/null 2>&1; then
  run_as_real_user update-desktop-database "${DESKTOP_DIR}" 2>/dev/null || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
  run_as_real_user kbuildsycoca6 --noincremental 2>/dev/null || true
fi

echo "==> Synchronizing desktop file manager context menus..."
rm -f "${SERVICEMENU_DIR}/konvert.desktop" 2>/dev/null || true
run_as_real_user "${INSTALL_DIR}/konvert" --install-all >/dev/null 2>&1 || true
run_as_real_user "${INSTALL_DIR}/konvert" --sync-menu || true
if compgen -G "${SERVICEMENU_DIR}/konvert_*.desktop" >/dev/null; then
  chmod -f 755 "${SERVICEMENU_DIR}"/konvert_*.desktop 2>/dev/null || true
fi

if [ "${DOLPHIN_PLUGIN_INSTALLED}" -eq 1 ] && [ -f "${DOLPHIN_PLUGIN_DIR}/konvertfileitemaction.so" ]; then
  EFFECTIVE_QT_PLUGIN_PATH="$(resolve_user_qt_plugin_path)"
  if ! qt_plugin_path_contains "${DOLPHIN_PLUGIN_ROOT}" "${EFFECTIVE_QT_PLUGIN_PATH}"; then
    echo "[INFO] Native Dolphin KF6 plugin installed to ${DOLPHIN_PLUGIN_DIR}/konvertfileitemaction.so,"
    echo "       but QT_PLUGIN_PATH does not currently include ${DOLPHIN_PLUGIN_ROOT}."
    echo "       .desktop ServiceMenus fallback stays active automatically until QT_PLUGIN_PATH is configured."
    echo "       To activate nested native menus in Plasma 6, create ~/.config/environment.d/konvert-qt-plugins.conf with:"
    echo "         QT_PLUGIN_PATH=${DOLPHIN_PLUGIN_ROOT}:\${QT_PLUGIN_PATH}"
    echo "       Then log out and back in, and run: konvert --sync-menu"
  fi
fi

# Verify Qt6 runtime shared libraries for konvert-settings
if [ -f "${INSTALL_DIR}/konvert-settings" ] && command -v ldd >/dev/null 2>&1; then
  LDD_OUT="$(ldd "${INSTALL_DIR}/konvert-settings" 2>&1 || true)"
  if echo "${LDD_OUT}" | grep -q "=> not found"; then
    echo ""
    echo "[WARN] Missing Qt6 runtime libraries detected for konvert-settings:"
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
        echo "==> Installing missing Qt6 runtime libraries..."
        sh -c "${INSTALL_CMD}" || echo "[WARN] Automatic installation failed. Run: sudo ${INSTALL_CMD}" >&2
      elif command -v sudo >/dev/null 2>&1 && [ -r /dev/tty ]; then
        printf "Install missing Qt6 runtime libraries now with sudo? [Y/n] " > /dev/tty
        read -r REPLY < /dev/tty || REPLY="n"
        if [ -z "${REPLY}" ] || [[ "${REPLY}" =~ ^[YyEe]$ ]]; then
          sudo sh -c "${INSTALL_CMD}" || echo "[WARN] Run manually: sudo ${INSTALL_CMD}" >&2
        else
          echo "[WARN] To fix konvert-settings, run: sudo ${INSTALL_CMD}" >&2
        fi
      else
        echo "[WARN] To fix konvert-settings, run: sudo ${INSTALL_CMD}" >&2
      fi
    fi
  elif echo "${LDD_OUT}" | grep -q "version .* not found"; then
    echo ""
    echo "[WARN] konvert-settings requires a newer system library version than installed on this host:"
    echo "${LDD_OUT}" | grep "version .* not found" || true
    echo "[WARN] Use the AppImage release or build the GUI locally against your system Qt6."
  fi
fi

# Man page & Shell completions
MAN_DIR="${REAL_HOME}/.local/share/man/man1"
BASH_COMP_DIR="${REAL_HOME}/.local/share/bash-completion/completions"
FISH_COMP_DIR="${REAL_HOME}/.config/fish/completions"
ZSH_COMP_DIR="${REAL_HOME}/.local/share/zsh/site-functions"
mkdir -p "${MAN_DIR}" "${BASH_COMP_DIR}" "${FISH_COMP_DIR}" "${ZSH_COMP_DIR}" 2>/dev/null || true
[ -f "${ROOT_DIR}/data/man/konvert.1" ] && cp -f "${ROOT_DIR}/data/man/konvert.1" "${MAN_DIR}/konvert.1" 2>/dev/null || true
chmod 644 "${MAN_DIR}/konvert.1" 2>/dev/null || true
run_as_real_user "${INSTALL_DIR}/konvert" --completions bash > "${BASH_COMP_DIR}/konvert" 2>/dev/null || true
run_as_real_user "${INSTALL_DIR}/konvert" --completions fish > "${FISH_COMP_DIR}/konvert.fish" 2>/dev/null || true
run_as_real_user "${INSTALL_DIR}/konvert" --completions zsh > "${ZSH_COMP_DIR}/_konvert" 2>/dev/null || true
chmod 644 "${BASH_COMP_DIR}/konvert" "${FISH_COMP_DIR}/konvert.fish" "${ZSH_COMP_DIR}/_konvert" 2>/dev/null || true

# If script was run with sudo, fix ownership so standard user owns their local files
if [ "$(id -u)" -eq 0 ] && [ -n "${SUDO_USER:-}" ]; then
  echo "==> Ensuring user ownership for ${REAL_USER}..."
  chown -R "${REAL_USER}:" "${INSTALL_DIR}/konvert" 2>/dev/null || true
  [ -f "${INSTALL_DIR}/konvert-settings" ] && chown -R "${REAL_USER}:" "${INSTALL_DIR}/konvert-settings" 2>/dev/null || true
  chown -R "${REAL_USER}:" "${DESKTOP_DIR}/io.github.enesehs.konvert.desktop" "${METAINFO_DIR}/io.github.enesehs.konvert.metainfo.xml" 2>/dev/null || true
  chown -R "${REAL_USER}:" "${SERVICEMENU_DIR}" 2>/dev/null || true
  if [ "${DOLPHIN_PLUGIN_INSTALLED}" -eq 1 ]; then
    chown -R "${REAL_USER}:" "${REAL_HOME}/.local/lib/qt6" 2>/dev/null || true
  fi
  chown -R "${REAL_USER}:" "${ICON_DIR}" "${REAL_HOME}/.local/share/mime" 2>/dev/null || true
  chown -R "${REAL_USER}:" "${MAN_DIR}" "${BASH_COMP_DIR}" "${FISH_COMP_DIR}" "${ZSH_COMP_DIR}" 2>/dev/null || true
fi

echo ""
echo "[OK] Konvert installed and synchronized successfully!"
echo "To open settings: konvert -s or launch Konvert from your applications menu."
