#!/usr/bin/env bash
# Checks a release zip (`just package`, or the one the release workflow built) and installs
# it the way the README and the release notes tell users to, inside a sandbox: a private
# D-Bus session, its own settings database and XDG folders, and an isolated, invisible GNOME
# Shell. Your real extension folder and settings are never touched.
#
# 1. The checksum, if a SHA256SUMS file sits next to the zip, and the contents: the
#    extension's files, the version, an executable daemon that reports the same version,
#    and nothing of the development layout.
# 2. `gnome-extensions install --force <zip>`, then a "log-in" (the shell starts) and
#    `gnome-extensions enable`: g-stats must be ACTIVE, with one daemon from the installed
#    folder.
# 3. An update: `gnome-extensions install --force` again over the running one.
# 4. `gnome-extensions uninstall`: stopped and deleted.
#
# Usage: scripts/package-test.sh [zip] [version]
#   (defaults: build/g-stats.zip and the version in Cargo.toml)
set -euo pipefail

uuid="g-stats@ailequal.github.io"
repo="$(cd "$(dirname "$0")/.." && pwd)"
zip="$(realpath "${1:-$repo/build/g-stats.zip}")"
version="${2:-$("$repo/scripts/release-plan.sh" 2>/dev/null | sed -n 's/^version=//p')}"
dev="$repo/.dev/package-test"
status=0
fail() { echo "FAIL: $*"; status=1; }

[[ -f "$zip" ]] || { echo "No zip at $zip: run 'just package' first." >&2; exit 1; }
rm -rf "$dev"
mkdir -p "$dev/unpacked" "$dev/data" "$dev/config" "$dev/cache"

# 1. Checksum and contents.
sums="$(dirname "$zip")/SHA256SUMS"
if [[ -f "$sums" ]]; then
    (cd "$(dirname "$zip")" && grep " $(basename "$zip")\$" SHA256SUMS | sha256sum -c --quiet -) \
        && echo "1. Checksum matches SHA256SUMS" || fail "checksum does not match SHA256SUMS"
fi
unzip -q "$zip" -d "$dev/unpacked"
u="$dev/unpacked"
for f in extension.js metadata.json stylesheet.css LICENSE icons bin/g-stats-daemon; do
    [[ -e "$u/$f" ]] || fail "missing from the zip: $f"
done
for f in dev-loader.js generated builds; do
    [[ ! -e "$u/$f" ]] || fail "development file in the zip: $f"
done
grep -q "\"uuid\": \"$uuid\"" "$u/metadata.json" || fail "metadata.json has another uuid"
grep -q "\"version-name\": \"$version\"" "$u/metadata.json" \
    || fail "metadata.json version-name is not $version"
[[ -x "$u/bin/g-stats-daemon" ]] || fail "the daemon is not executable"
hello="$(timeout 5 "$u/bin/g-stats-daemon" </dev/null 2>/dev/null | head -n 1 || true)"
[[ "$hello" == "{\"type\":\"hello\",\"protocol\":1,\"version\":\"$version\"}" ]] \
    || fail "the daemon says '$hello', expected version $version"
[[ $status -eq 0 ]] && echo "1. Contents: extension files, version $version, executable daemon"

# 2-4. Install, log in, enable, update, uninstall: the documented commands.
export XDG_CONFIG_HOME="$dev/config" XDG_DATA_HOME="$dev/data" XDG_CACHE_HOME="$dev/cache"
export G_MESSAGES_DEBUG="GNOME Shell"
export PT_UUID="$uuid" PT_ZIP="$zip" PT_LOG="$dev/shell.log" PT_REPO="$repo"
export PT_TARGET="$dev/data/gnome-shell/extensions/$uuid"

dbus-run-session -- bash -c '
    set -euo pipefail
    "$PT_REPO/scripts/sandbox-settings.sh"
    status=0
    fail() { echo "FAIL: $*"; status=1; }
    state() { gnome-extensions info "$PT_UUID" 2>/dev/null | sed -n "s/^ *State: //p"; }
    daemons() { pgrep -P "$shell" -f g-stats-daemon | grep -c . || true; }

    gnome-extensions install --force "$PT_ZIP" || fail "gnome-extensions install failed"
    gnome-shell --headless --wayland --no-x11 --mode=ubuntu \
        --wayland-display=g-stats-package --virtual-monitor 1920x1080 >>"$PT_LOG" 2>&1 &
    shell=$!
    sleep 6
    gnome-extensions enable "$PT_UUID" || fail "gnome-extensions enable failed"
    sleep 3
    [[ "$(state)" == ACTIVE && "$(daemons)" == 1 ]] \
        && pgrep -P "$shell" -af g-stats-daemon | grep -q "$PT_TARGET/bin/g-stats-daemon" \
        && echo "2. Installed from the zip, enabled after the log-in: ACTIVE, one daemon" \
        || fail "after install and enable: state $(state), daemons $(daemons)"

    gnome-extensions install --force "$PT_ZIP" || fail "installing over it failed"
    [[ -x "$PT_TARGET/bin/g-stats-daemon" && "$(state)" == ACTIVE ]] \
        && echo "3. Update: installed again over the running one" \
        || fail "update: state $(state)"

    gnome-extensions uninstall "$PT_UUID" || fail "gnome-extensions uninstall failed"
    sleep 1
    [[ ! -e "$PT_TARGET" && "$(daemons)" == 0 && -z "$(state)" ]] \
        && echo "4. Uninstalled: stopped and deleted" \
        || fail "uninstall: state $(state), daemons $(daemons)"

    kill "$shell"; wait "$shell" 2>/dev/null || true
    exit "$status"
' 2>>"$dev/session.log" || status=1

echo "--- errors in the shell log ($dev/shell.log) ---"
grep -iE "JS ERROR|TypeError|SyntaxError|ReferenceError" "$dev/shell.log" | head -20 || true
[[ $status -eq 0 ]] && echo "PACKAGE TEST PASSED" || echo "PACKAGE TEST FAILED"
exit "$status"
