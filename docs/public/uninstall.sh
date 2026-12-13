#!/usr/bin/env bash
set -euo pipefail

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

if [ -z "${REAL_HOME}" ] || [ "${REAL_HOME}" = "/" ] || [ ! -d "${REAL_HOME}" ] || [[ "${REAL_HOME}" == *$'\n'* ]]; then
    echo "Error: Could not resolve a valid home directory (REAL_HOME='${REAL_HOME}')." >&2
    exit 1
fi

run_as_real_user() {
    if [ "$(id -u)" -eq 0 ] && [ -n "${SUDO_USER:-}" ]; then
        sudo -u "${REAL_USER}" env \
            USER="${REAL_USER}" \
            HOME="${REAL_HOME}" \
            XDG_CONFIG_HOME="${REAL_HOME}/.config" \
            XDG_DATA_HOME="${REAL_HOME}/.local/share" \
            XDG_CACHE_HOME="${REAL_HOME}/.cache" \
            "$@"
    else
        "$@"
    fi
}

echo "==> Removing file manager integrations..."
if [ -x "${REAL_HOME}/.local/bin/konvert" ]; then
    run_as_real_user "${REAL_HOME}/.local/bin/konvert" --uninstall-all >/dev/null 2>&1 || true
elif command -v konvert >/dev/null 2>&1; then
    run_as_real_user konvert --uninstall-all >/dev/null 2>&1 || true
fi

echo "==> Removing binaries, menus, MIME types, completions, and icons..."
rm -f "${REAL_HOME}/.local/bin/konvert"
rm -f "${REAL_HOME}/.local/bin/konvert-settings"
rm -f "${REAL_HOME}/.local/lib/konvert/konvert-settings"
rmdir "${REAL_HOME}/.local/lib/konvert" 2>/dev/null || true
rm -f "${REAL_HOME}/.local/share/applications/io.github.enesehs.konvert.desktop"
rm -f "${REAL_HOME}/.local/share/metainfo/io.github.enesehs.konvert.metainfo.xml"
rm -f "${REAL_HOME}/.local/share/kio/servicemenus"/konvert*.desktop 2>/dev/null || true
rm -f "${REAL_HOME}/.local/lib/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so" 2>/dev/null || true
rm -f "${REAL_HOME}/.local/lib64/qt6/plugins/kf6/kfileitemaction/konvertfileitemaction.so" 2>/dev/null || true
rm -f "${REAL_HOME}/.local/share/nemo/actions"/konvert*.nemo_action 2>/dev/null || true
rm -rf "${REAL_HOME}/.local/share/nautilus/scripts/Konvert" 2>/dev/null || true
rm -f "${REAL_HOME}/.local/share/nautilus-python/extensions/konvert_nautilus.py" 2>/dev/null || true

NEMO_TREE_FILE="${REAL_HOME}/.config/nemo/actions/actions-tree.json"
if [ -f "${NEMO_TREE_FILE}" ] && command -v python3 >/dev/null 2>&1; then
    run_as_real_user python3 - "${NEMO_TREE_FILE}" << 'PYEOF' 2>/dev/null || true
import json
import os
import sys

path = sys.argv[1]
with open(path, "r", encoding="utf-8") as f:
    data = json.load(f)

children = data.get("toplevel", {}).get("children")
if isinstance(children, list):
    filtered = [
        item for item in children
        if not (isinstance(item, dict) and str(item.get("uuid", "")).startswith("konvert-"))
    ]
    if len(filtered) != len(children):
        data["toplevel"]["children"] = filtered
        tmp = f"{path}.tmp.{os.getpid()}"
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump(data, f, indent=2)
        os.replace(tmp, path)
PYEOF
fi

THUNAR_UCA_FILE="${REAL_HOME}/.config/Thunar/uca.xml"
if [ -f "${THUNAR_UCA_FILE}" ] && grep -q '<unique-id>konvert-' "${THUNAR_UCA_FILE}" 2>/dev/null && command -v python3 >/dev/null 2>&1; then
    run_as_real_user python3 - "${THUNAR_UCA_FILE}" << 'PYEOF' 2>/dev/null || true
import os
import re
import sys

path = sys.argv[1]
with open(path, "r", encoding="utf-8") as f:
    raw = f.read()

pattern = re.compile(r"[ \t]*<action\b[^>]*>.*?</action>\r?\n?", re.DOTALL)
cleaned = pattern.sub(
    lambda m: "" if "<unique-id>konvert-" in m.group(0) else m.group(0),
    raw,
)
if cleaned != raw and "<actions>" in cleaned and "</actions>" in cleaned:
    tmp = f"{path}.tmp.{os.getpid()}"
    with open(tmp, "w", encoding="utf-8") as f:
        f.write(cleaned)
    os.replace(tmp, path)
PYEOF
fi
rm -f "${REAL_HOME}/.local/share/mime/packages/konvert-mime.xml" 2>/dev/null || true
rm -f "${REAL_HOME}/.local/share/man/man1/konvert.1" "${REAL_HOME}/.local/share/man/man1/konvert.1.gz" 2>/dev/null || true
rm -f "${REAL_HOME}/.local/share/bash-completion/completions/konvert" 2>/dev/null || true
rm -f "${REAL_HOME}/.config/fish/completions/konvert.fish" 2>/dev/null || true
rm -f "${REAL_HOME}/.local/share/zsh/site-functions/_konvert" 2>/dev/null || true
find "${REAL_HOME}/.local/share/icons/hicolor" -name "*konvert*" -delete 2>/dev/null || true

if command -v update-mime-database >/dev/null 2>&1 && [ -d "${REAL_HOME}/.local/share/mime" ]; then
    run_as_real_user update-mime-database "${REAL_HOME}/.local/share/mime" >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1 && [ -d "${REAL_HOME}/.local/share/applications" ]; then
    run_as_real_user update-desktop-database "${REAL_HOME}/.local/share/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1 && [ -d "${REAL_HOME}/.local/share/icons/hicolor" ]; then
    run_as_real_user gtk-update-icon-cache -f -t "${REAL_HOME}/.local/share/icons/hicolor" >/dev/null 2>&1 || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
    run_as_real_user kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
fi

echo "[OK] Konvert uninstalled from system successfully."
