#!/usr/bin/env bash
# Turns g-stats on after `just install` copied it into place, whatever the situation:
#
# - The running GNOME Shell already knows the extension (an update, or a reinstall in the
#   same session): enable it, or, if it is already running, restart it so the new build
#   takes over at once (as `just reload` does).
# - The shell does not know it yet (first install: the shell only discovers extensions when
#   it starts): add it to the `enabled-extensions` setting, which is what enabling does, so
#   it starts by itself after the one log-out and log-in. `gnome-extensions enable` would
#   refuse here ("doesn't exist").
#
# Usage: scripts/enable-extension.sh <uuid>
set -euo pipefail

uuid="$1"
here="$(cd "$(dirname "$0")" && pwd)"

state=""
if info="$(gnome-extensions info "$uuid" 2>/dev/null)"; then
    state="$(sed -n 's/^ *State: //p' <<<"$info")"
fi

case "$state" in
    "")
        # Not known to the running shell (or no shell reachable, such as over SSH).
        "$here/gsettings-list.sh" remove org.gnome.shell disabled-extensions "$uuid"
        "$here/gsettings-list.sh" add org.gnome.shell enabled-extensions "$uuid"
        echo
        echo "g-stats is installed and enabled. Log out and back in once: GNOME Shell discovers new"
        echo "extensions only when it starts, and g-stats will then appear in the top bar by itself."
        echo "Later updates apply without logging out ('just install' or 'just reload')."
        ;;
    ACTIVE)
        gnome-extensions disable "$uuid"
        gnome-extensions enable "$uuid"
        echo "g-stats updated: the new build is running ('just logs' shows its id)."
        ;;
    *)
        gnome-extensions enable "$uuid"
        sleep 1
        state="$(gnome-extensions info "$uuid" | sed -n 's/^ *State: //p')"
        if [[ "$state" == "ACTIVE" ]]; then
            echo "g-stats enabled: it is in the top bar now."
        else
            echo "g-stats is installed but its state is $state; see docs/troubleshooting.md." >&2
            exit 1
        fi
        ;;
esac

if [[ "$(gsettings get org.gnome.shell disable-user-extensions)" == "true" ]]; then
    echo "Note: user extensions are switched off. Turn them on in the Extensions app, or with:"
    echo "  gsettings set org.gnome.shell disable-user-extensions false"
fi
