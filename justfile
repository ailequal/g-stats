# g-stats task runner. Run `just` to list recipes; see docs/development.md for the workflow.

set shell := ["bash", "-euo", "pipefail", "-c"]

uuid := "g-stats@ailequal.github.io"
root := justfile_directory()
build_dir := root / "build"
stage_dir := build_dir / "extension"
ext_src := root / "extension"
install_dir := env("XDG_DATA_HOME", env("HOME") / ".local/share") / "gnome-shell/extensions" / uuid
dev_dir := root / ".dev"

# List available recipes
default:
    @just --list --unsorted

# ─── Setup ──────────────────────────────────────────────────────────────────────

# Install the pinned TypeScript toolchain (run once after cloning; `just install` does it if needed)
setup:
    cd {{ ext_src }} && npm ci

# Check that this machine can build and run g-stats (tested only on Ubuntu 26.04 LTS)
preflight:
    scripts/preflight.sh

[private]
_setup-if-needed:
    @test -d {{ ext_src }}/node_modules || { echo "Installing the TypeScript tools (once)..."; cd {{ ext_src }} && npm ci; }

# ─── Build ──────────────────────────────────────────────────────────────────────

# Build the daemon and the extension, and stage them in build/extension
build: build-daemon build-extension stage

# Build the release daemon binary
build-daemon:
    cargo build --release --locked -p g-stats-daemon

# Compile the TypeScript extension
build-extension:
    @test -d {{ ext_src }}/node_modules || { echo "The TypeScript tools are missing: run 'just setup' first." >&2; exit 1; }
    rm -rf {{ stage_dir }}
    cd {{ ext_src }} && npx tsc -p tsconfig.json

# Assemble the installable extension directory (expects build-daemon and build-extension)
[private]
stage:
    # Generated protocol types are type-only: their compiled modules are empty and unused.
    rm -rf {{ stage_dir }}/generated
    cp {{ ext_src }}/metadata.json {{ ext_src }}/stylesheet.css {{ root }}/LICENSE {{ stage_dir }}/
    cp -r {{ ext_src }}/icons {{ stage_dir }}/
    install -Dm755 {{ root }}/target/release/g-stats-daemon {{ stage_dir }}/bin/g-stats-daemon
    # The development loader is for `just install` only, never part of the extension itself.
    mv {{ stage_dir }}/dev-loader.js {{ build_dir }}/dev-loader.js

# Regenerate the TypeScript protocol types from crates/protocol
gen-types:
    rm -rf {{ ext_src }}/src/generated
    cargo test --quiet -p g-stats-protocol export_bindings > /dev/null

# Build the release zip, build/g-stats.zip, and its checksum, build/SHA256SUMS
package: build
    rm -f {{ build_dir }}/g-stats.zip {{ build_dir }}/SHA256SUMS
    cd {{ stage_dir }} && zip -qrX {{ build_dir }}/g-stats.zip .
    cd {{ build_dir }} && sha256sum g-stats.zip > SHA256SUMS
    @echo "Created build/g-stats.zip and build/SHA256SUMS"

# Check a release zip and install it as users do, in a headless sandbox (default: build/g-stats.zip)
package-test zip="":
    scripts/package-test.sh {{ zip }}

# Set the version everywhere it is written (Cargo, the extension, the Python helpers)
set-version version:
    scripts/set-version.sh {{ version }}

# Print the release notes of the current version, as the release workflow will publish them
release-notes:
    @scripts/release-notes.sh "$(scripts/release-plan.sh 2>/dev/null | sed -n 's/^version=//p')"

# Remove all build output
clean:
    cargo clean
    rm -rf {{ build_dir }}

# ─── Quality ────────────────────────────────────────────────────────────────────

# Run every check CI would run: formatting, lints, types, tests
check: fmt-check lint check-types test

# Run all tests
test: test-rust test-ts

# Rust unit tests (parsers run against fixtures in crates/core/tests/fixtures)
test-rust:
    cargo test --workspace --quiet

# TypeScript unit tests for pure modules (Node test runner)
test-ts:
    cd {{ ext_src }} && npm test --silent

# Clippy (pedantic, warnings are errors), oxlint and the TypeScript type checker
lint:
    cargo clippy --workspace --all-targets --quiet -- -D warnings
    cd {{ ext_src }} && npx oxlint --deny-warnings src
    cd {{ ext_src }} && npx tsc -p tsconfig.json --noEmit

# Format Rust and TypeScript sources
fmt:
    cargo fmt --all
    cd {{ ext_src }} && npx oxfmt src

# Fail if any source is not formatted
fmt-check:
    cargo fmt --all --check
    cd {{ ext_src }} && npx oxfmt --check src

# Fail if the generated TypeScript types are out of date with crates/protocol
check-types:
    #!/usr/bin/env bash
    set -euo pipefail
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT
    TS_RS_EXPORT_DIR="$tmp" cargo test --quiet -p g-stats-protocol export_bindings > /dev/null
    if ! diff -r "$tmp" "{{ ext_src }}/src/generated"; then
        echo "Generated types are stale: run 'just gen-types' and commit the result." >&2
        exit 1
    fi

# ─── Run ────────────────────────────────────────────────────────────────────────

# Run the daemon in the terminal with pretty JSON output (Ctrl+D or Ctrl+C to stop)
run-daemon *args:
    cargo run --quiet -p g-stats-daemon -- --pretty {{ args }}

# Print one complete sample and exit
sample:
    cargo run --quiet --release -p g-stats-daemon -- --once

# Install or update g-stats for your user and turn it on (first install: log out and back in once)
install: preflight _setup-if-needed _install
    scripts/enable-extension.sh {{ uuid }}

# Reinstall and restart the extension in place: applies every change, no re-login
reload: _install
    gnome-extensions disable {{ uuid }}
    gnome-extensions enable {{ uuid }}
    @echo "Reloaded: the new build is running ('just logs' shows its id)."

[private]
_install: build
    scripts/install-extension.sh {{ stage_dir }} {{ build_dir }}/dev-loader.js {{ install_dir }}

# Remove g-stats (stops it, deletes the extension; keeps your ~/.config/g-stats configuration)
uninstall:
    scripts/uninstall-extension.sh {{ uuid }} {{ install_dir }}

# Remove g-stats and its configuration (~/.config/g-stats)
purge:
    scripts/uninstall-extension.sh {{ uuid }} {{ install_dir }} --purge

# Enable the installed extension in the current session
enable:
    gnome-extensions enable {{ uuid }}

# Disable the extension in the current session
disable:
    gnome-extensions disable {{ uuid }}

# Write the documented default config to ~/.config/g-stats/config.toml (never overwrites)
config-init:
    #!/usr/bin/env bash
    set -euo pipefail
    target="${XDG_CONFIG_HOME:-$HOME/.config}/g-stats/config.toml"
    if [[ -e "$target" ]]; then
        echo "$target already exists; not touching it."
        exit 0
    fi
    mkdir -p "$(dirname "$target")"
    cargo run --quiet --release -p g-stats-daemon -- --print-default-config > "$target"
    echo "Wrote $target"

# Start a throwaway nested GNOME Shell window with the extension enabled (needs mutter-dev-bin)
nested: build
    #!/usr/bin/env bash
    set -euo pipefail
    # Separate config/data/cache dirs: the nested shell gets its own dconf database, so
    # enabling the extension there does not touch your real session's settings.
    dev="{{ dev_dir }}"
    ext_dir="$dev/data/gnome-shell/extensions/{{ uuid }}"
    rm -rf "$ext_dir"
    mkdir -p "$ext_dir" "$dev/config" "$dev/cache"
    cp -r "{{ stage_dir }}/." "$ext_dir/"
    export XDG_CONFIG_HOME="$dev/config" XDG_DATA_HOME="$dev/data" XDG_CACHE_HOME="$dev/cache"
    export G_MESSAGES_DEBUG="${G_MESSAGES_DEBUG:-}" SHELL_DEBUG="${SHELL_DEBUG:-backtrace-warnings}"
    echo "Nested shell sandbox: $dev  (g-stats config: $dev/config/g-stats/config.toml)"
    dbus-run-session -- bash -c '
        "{{ root }}/scripts/sandbox-settings.sh" "{{ uuid }}"
        exec gnome-shell --devkit --wayland --mode=ubuntu
    '

# Headless check of the battery widget and section against a fake UPower (all states)
battery-test: build
    scripts/battery-test.sh

# Headless check that Power Saver mode slows refreshing to power_saver_interval_ms and back
power-saver-test: build
    scripts/power-saver-test.sh

# Headless check of `just install`, `uninstall` and `purge`, run for real in a sandbox
install-test:
    scripts/install-test.sh

# Headless check that `just reload` applies a new build without a re-login
reload-test: build
    scripts/reload-test.sh

# Headless smoke test: load the extension in an invisible, isolated shell and check it runs
smoke screenshot="": build
    scripts/smoke-test.sh 7 {{ screenshot }}

# Smoke-test each config file and save screenshots: "tests" (default), "examples" or "all"
smoke-configs set="tests": build
    scripts/smoke-configs.sh {{ set }}

# Take the README screenshot, docs/screenshot.png: the default setup, private values replaced (about a minute)
readme-screenshot: build
    scripts/readme-screenshot.sh

# Measure the CPU time g-stats adds to gnome-shell (headless, several minutes)
measure runs="4" seconds="30": build
    scripts/measure-shell-cost.sh {{ runs }} {{ seconds }}

# Follow GNOME Shell's log, filtered to g-stats messages
logs:
    journalctl --user -f -o cat --since now _COMM=gnome-shell | grep --line-buffered -i 'g-stats'
