#!/usr/bin/env bash
# Removes g-stats for the current user (`just uninstall`; `just purge` adds --purge):
#
# 1. If the running GNOME Shell knows the extension, `gnome-extensions uninstall` disables
#    it (which stops its daemon), unloads it and deletes its directory, without a log-out.
# 2. Whatever is left of the directory is deleted (for example when no shell is reachable).
# 3. The extension is removed from the enabled-extensions and disabled-extensions settings,
#    so nothing refers to it any more.
# 4. The configuration (~/.config/g-stats) is kept, unless --purge is given.
#
# Nothing outside these places was ever installed: g-stats has no system files, services or
# packages.
#
# Usage: scripts/uninstall-extension.sh <uuid> <extension-dir> [--purge]
set -euo pipefail

uuid="$1"
target="$2"
purge="${3:-}"
here="$(cd "$(dirname "$0")" && pwd)"
config_dir="${XDG_CONFIG_HOME:-$HOME/.config}/g-stats"

# Refuse anything that does not look like this extension's directory.
[[ "$(basename "$target")" == "$uuid" ]] || {
    echo "Not the g-stats extension directory: $target" >&2
    exit 1
}

if gnome-extensions info "$uuid" >/dev/null 2>&1; then
    gnome-extensions uninstall "$uuid" || echo "The shell could not uninstall it; deleting the files."
fi
if [[ -e "$target" ]]; then
    rm -rf "$target"
fi
"$here/gsettings-list.sh" remove org.gnome.shell enabled-extensions "$uuid"
"$here/gsettings-list.sh" remove org.gnome.shell disabled-extensions "$uuid"

# A daemon that is still running from the deleted directory (only possible if the shell was
# not reachable above) stops by itself when the shell disables the extension or exits; say so.
if pgrep -f "$target/" >/dev/null; then
    echo "Note: g-stats is still running in this session; it disappears at the next log-out."
fi
echo "g-stats is uninstalled."

if [[ "$purge" == "--purge" ]]; then
    if [[ -e "$config_dir" ]]; then
        rm -rf "$config_dir"
        echo "Configuration deleted: $config_dir"
    else
        echo "No configuration to delete ($config_dir does not exist)."
    fi
elif [[ -e "$config_dir" ]]; then
    echo "Your configuration was kept: $config_dir ('just purge' deletes it too)."
fi
