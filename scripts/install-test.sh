#!/usr/bin/env bash
# End-to-end check of `just install`, `just uninstall` and `just purge`, run for real but
# inside a sandbox: a private D-Bus session, its own settings database and XDG folders, and
# an isolated, invisible GNOME Shell. Your real extension folder, settings and configuration
# are never touched: the script refuses to run unless `just` resolves the install directory
# inside the sandbox.
#
# Steps, as a user would live them:
# 1. First install, no shell knows g-stats yet: `just install` must pre-enable it.
# 2. "Log in" (the shell starts): g-stats must be running without any enable command.
# 3. `just install` again while it runs: the new build must take over at once.
# 4. Disabled, then `just install`: it must be enabled again.
# 5. `just uninstall`: extension gone, daemon stopped, settings cleaned, config kept.
# 6. `just install` again: handled as a first install (the shell forgot g-stats); then
#    `just purge`: everything gone, the configuration too.
# 7. `just uninstall` and `just purge` again, with nothing installed: no error.
# 8. Without just: the commands of docs/installation.md ("Without just") build, assemble
#    and copy the extension; after a log-in, `gnome-extensions enable` starts it.
# 9. Removal without just: `gnome-extensions uninstall` stops and deletes it.
#
# Usage: scripts/install-test.sh   (builds through `just install` and by hand; a few minutes)
set -euo pipefail

uuid="g-stats@ailequal.github.io"
repo="$(cd "$(dirname "$0")/.." && pwd)"
dev="$repo/.dev/install-test"

rm -rf "$dev"
mkdir -p "$dev/data" "$dev/config" "$dev/cache"
export XDG_CONFIG_HOME="$dev/config" XDG_DATA_HOME="$dev/data" XDG_CACHE_HOME="$dev/cache"
# g-stats logs routine events (enabled, daemon started, first readings) as debug messages.
export G_MESSAGES_DEBUG="GNOME Shell"
export IT_UUID="$uuid" IT_LOG="$dev/shell.log" IT_REPO="$repo"
export IT_TARGET="$dev/data/gnome-shell/extensions/$uuid"

# Safety: the justfile must install into the sandbox, never into the real home.
resolved="$(cd "$repo" && just --evaluate install_dir)"
[[ "$resolved" == "$IT_TARGET" ]] || {
    echo "Refusing to run: just would install into $resolved" >&2
    exit 1
}

dbus-run-session -- bash -c '
    set -euo pipefail
    cd "$IT_REPO"
    "$IT_REPO/scripts/sandbox-settings.sh"
    status=0
    fail() { echo "FAIL: $*"; status=1; }
    shell=""
    start_shell() {
        gnome-shell --headless --wayland --no-x11 --mode=ubuntu \
            --wayland-display=g-stats-install --virtual-monitor 1920x1080 >>"$IT_LOG" 2>&1 &
        shell=$!
        sleep 6
    }
    stop_shell() { kill "$shell"; wait "$shell" 2>/dev/null || true; }
    state() { gnome-extensions info "$IT_UUID" 2>/dev/null | sed -n "s/^ *State: //p"; }
    daemons() { pgrep -P "$shell" -f g-stats-daemon | grep -c . || true; }
    enabled() { gsettings get org.gnome.shell enabled-extensions | grep -q "$IT_UUID"; }

    # 1. First install: no shell running, so nothing knows the extension yet.
    out="$(just install 2>&1)" || { echo "$out"; fail "just install failed"; }
    [[ -f "$IT_TARGET/metadata.json" && -f "$IT_TARGET/builds/current" ]] \
        || fail "files not installed"
    enabled && grep -q "Log out and back in once" <<<"$out" \
        && echo "1. First install: files in place, pre-enabled, log-out message shown" \
        || fail "not pre-enabled: $(gsettings get org.gnome.shell enabled-extensions)"

    # 2. The log-in: g-stats must start by itself.
    start_shell
    [[ "$(state)" == ACTIVE && "$(daemons)" == 1 ]] \
        && echo "2. After the log-in: ACTIVE with one daemon, no enable command needed" \
        || fail "after log-in: state $(state), daemons $(daemons)"

    # 3. Update while running: applied at once.
    first="$(cat "$IT_TARGET/builds/current")"
    out="$(just install 2>&1)" || { echo "$out"; fail "second just install failed"; }
    sleep 3
    second="$(cat "$IT_TARGET/builds/current")"
    grep -q "enabled: file://$IT_TARGET/builds/$second/extension.js" "$IT_LOG" \
        && [[ "$second" != "$first" && "$(state)" == ACTIVE && "$(daemons)" == 1 ]] \
        && echo "3. Update while running: build $second took over at once, one daemon" \
        || fail "update: build $second not running (state $(state), daemons $(daemons))"

    # 4. Disabled by the user, then installed again: enabled again.
    gnome-extensions disable "$IT_UUID"; sleep 1
    out="$(just install 2>&1)" || { echo "$out"; fail "just install after disable failed"; }
    sleep 2
    [[ "$(state)" == ACTIVE && "$(daemons)" == 1 ]] \
        && echo "4. Install after a disable: enabled again" \
        || fail "after disable + install: state $(state), daemons $(daemons)"

    # 5. Uninstall: everything gone except the configuration.
    mkdir -p "$XDG_CONFIG_HOME/g-stats"
    printf "[panel]\nbox = \"left\"\n" >"$XDG_CONFIG_HOME/g-stats/config.toml"
    out="$(just uninstall 2>&1)" || { echo "$out"; fail "just uninstall failed"; }
    sleep 1
    [[ ! -e "$IT_TARGET" ]] || fail "extension directory still there"
    [[ "$(daemons)" == 0 ]] || fail "daemon still running after uninstall"
    enabled && fail "still in enabled-extensions"
    [[ -z "$(state)" ]] || fail "the shell still lists it: $(state)"
    [[ -f "$XDG_CONFIG_HOME/g-stats/config.toml" ]] && grep -q "configuration was kept" <<<"$out" \
        && echo "5. Uninstall: files, daemon and setting gone; configuration kept" \
        || fail "configuration not kept, or not reported"

    # 6. Reinstall after an uninstall: the shell has forgotten the extension, so this is a
    #    first install again (pre-enabled, log-out message). Then purge.
    out="$(just install 2>&1)" || { echo "$out"; fail "reinstall failed"; }
    enabled && grep -q "Log out and back in once" <<<"$out" \
        && echo "6. Reinstall after uninstall: pre-enabled again, log-out message shown" \
        || fail "reinstall after uninstall: not handled as a first install"
    out="$(just purge 2>&1)" || { echo "$out"; fail "just purge failed"; }
    [[ ! -e "$IT_TARGET" && ! -e "$XDG_CONFIG_HOME/g-stats" ]] && ! enabled \
        && echo "   Purge: extension and configuration deleted" \
        || fail "purge left something behind"

    # 7. Both are safe to repeat when nothing is installed.
    just uninstall >/dev/null 2>&1 && just purge >/dev/null 2>&1 \
        && echo "7. Uninstall and purge again, with nothing installed: no error" \
        || fail "uninstall or purge failed with nothing installed"

    # 8. Without just: the documented commands, step by step (the target is the sandbox
    #    folder instead of ~/.local/share/gnome-shell/extensions/<uuid>).
    stop_shell
    (
        set -e
        cargo build --release --locked -p g-stats-daemon
        rm -rf build/extension
        (cd extension && npm ci && npx tsc -p tsconfig.json)
        rm -rf build/extension/generated build/extension/dev-loader.js
        cp extension/metadata.json extension/stylesheet.css LICENSE build/extension/
        cp -r extension/icons build/extension/
        install -Dm755 target/release/g-stats-daemon build/extension/bin/g-stats-daemon
        mkdir -p "$(dirname "$IT_TARGET")"
        rm -rf "$IT_TARGET"
        cp -r build/extension "$IT_TARGET"
    ) >>"$IT_LOG" 2>&1 || fail "manual build and copy failed"
    start_shell
    gnome-extensions enable "$IT_UUID" || fail "gnome-extensions enable failed"
    sleep 3
    [[ "$(state)" == ACTIVE && "$(daemons)" == 1 && ! -e "$IT_TARGET/builds" ]] \
        && pgrep -P "$shell" -af g-stats-daemon | grep -q "$IT_TARGET/bin/g-stats-daemon" \
        && echo "8. Without just: built, copied, enabled after the log-in; one daemon" \
        || fail "manual install: state $(state), daemons $(daemons)"

    # 9. Removal without just.
    gnome-extensions uninstall "$IT_UUID" || fail "gnome-extensions uninstall failed"
    sleep 1
    [[ ! -e "$IT_TARGET" && "$(daemons)" == 0 && -z "$(state)" ]] \
        && echo "9. Removal without just: gnome-extensions uninstall stopped and deleted it" \
        || fail "manual removal: state $(state), daemons $(daemons), folder $(ls -d "$IT_TARGET" 2>/dev/null)"
    enabled && echo "   (it stays in enabled-extensions, harmless)" \
        || echo "   (also removed from enabled-extensions)"

    stop_shell
    exit "$status"
' 2>>"$dev/session.log" && result=0 || result=$?

echo "--- g-stats related log lines ($IT_LOG) ---"
grep -iE "JS ERROR|TypeError|SyntaxError|ReferenceError" "$IT_LOG" | head -20 || true
[[ $result -eq 0 ]] && echo "INSTALL TEST PASSED" || echo "INSTALL TEST FAILED"
exit "$result"
