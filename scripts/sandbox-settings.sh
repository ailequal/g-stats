#!/usr/bin/env bash
# Applies the settings of a g-stats test sandbox. Must run inside the sandbox's private
# D-Bus session (dbus-run-session) with the sandbox's XDG_CONFIG_HOME, so it writes to the
# sandbox's own dconf database and never to the real session's.
#
# Usage: sandbox-settings.sh [extension-uuid-to-enable]
set -euo pipefail

gsettings set org.gnome.shell disable-user-extensions false

# Ubuntu-mode extensions are disabled: some (desktop icons, snapd prompting) talk to services
# outside the sandbox and would disturb the real session. The list is read with gjs, GNOME
# Shell's own JavaScript runtime; its JSON array is also valid GSettings syntax.
gsettings set org.gnome.shell disabled-extensions "$(gjs -c '
    const [, bytes] = imports.gi.GLib.file_get_contents("/usr/share/gnome-shell/modes/ubuntu.json");
    print(JSON.stringify(JSON.parse(new TextDecoder().decode(bytes)).enabledExtensions));
')"

if [[ -n "${1:-}" ]]; then
    gsettings set org.gnome.shell enabled-extensions "['$1']"
else
    gsettings set org.gnome.shell enabled-extensions "[]"
fi

# A fresh dconf database means default file indexing, which would crawl the real home
# folder from scratch on every test run. (A machine without the indexer, such as a CI
# runner with only GNOME Shell installed, has nothing to turn off.)
if gsettings list-schemas | grep -qx org.freedesktop.Tracker3.Miner.Files; then
    gsettings set org.freedesktop.Tracker3.Miner.Files index-recursive-directories "[]"
    gsettings set org.freedesktop.Tracker3.Miner.Files index-single-directories "[]"
fi
