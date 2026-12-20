#!/usr/bin/env bash
# Adds a value to, or removes it from, a string-list GSettings key, keeping every other entry
# exactly as it is. `gsettings` itself can only replace a whole list. Used by the install
# and uninstall scripts for org.gnome.shell enabled-extensions and disabled-extensions.
#
# The value must be a plain extension UUID (letters, digits, and . _ - @), which GSettings
# always prints as 'value': the list is then edited as text, in the form `gsettings get`
# prints it ("['a', 'b']", or "@as []" when empty), without parsing the other entries.
#
# Usage: scripts/gsettings-list.sh add|remove <schema> <key> <value>
set -euo pipefail

if [[ $# -ne 4 || ("$1" != add && "$1" != remove) ]]; then
    echo "Usage: gsettings-list.sh add|remove <schema> <key> <value>" >&2
    exit 2
fi
action="$1" schema="$2" key="$3" value="$4"
if [[ ! "$value" =~ ^[A-Za-z0-9._@-]+$ ]]; then
    echo "gsettings-list.sh: not a plain extension UUID: $value" >&2
    exit 2
fi

list="$(gsettings get "$schema" "$key")"
list="${list#@as }"
item="'$value'"
case "$list" in
    "[$item]" | "[$item, "* | *", $item]" | *", $item, "*) present=1 ;;
    *) present=0 ;;
esac

if [[ "$action" == add ]]; then
    ((present)) && exit 0
    if [[ "$list" == "[]" ]]; then
        list="[$item]"
    else
        list="${list%]}, $item]"
    fi
else
    ((present)) || exit 0
    while [[ "$list" == "[$item, "* ]]; do
        list="[${list#"[$item, "}"
    done
    list="${list//", $item"/}"
    [[ "$list" == "[$item]" ]] && list="[]"
fi
gsettings set "$schema" "$key" "$list"
