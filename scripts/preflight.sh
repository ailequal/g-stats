#!/usr/bin/env bash
# Checks that this machine can build and run g-stats, before `just install` starts.
#
# g-stats is developed and tested only on Ubuntu 26.04 LTS (GNOME Shell 50, Wayland, x86_64).
# Hard requirements stop the install with a clear message: GNOME Shell 50 (the only version
# the extension declares), and the build tools in their minimum versions. Anything else that
# differs from the tested platform (another distribution or release, an X11 session, another
# architecture) only prints a warning: it will probably work, but nobody has checked.
#
# Usage: scripts/preflight.sh       (exit status 1 if a hard requirement is missing)
set -uo pipefail

errors=0
warnings=0
ok() { printf '  ok    %s\n' "$*"; }
warn() { printf '  warn  %s\n' "$*"; warnings=$((warnings + 1)); }
fail() { printf '  FAIL  %s\n' "$*"; errors=$((errors + 1)); }

# version_at_least <have> <want>: compares dotted version numbers.
version_at_least() {
    [[ "$(printf '%s\n%s\n' "$2" "$1" | sort -V | head -n1)" == "$2" ]]
}

echo "Checking the platform (g-stats is tested only on Ubuntu 26.04 LTS):"

# Distribution.
if [[ -r /etc/os-release ]]; then
    # shellcheck source=/dev/null
    . /etc/os-release
    if [[ "${ID:-}" == "ubuntu" && "${VERSION_ID:-}" == "26.04" ]]; then
        ok "${PRETTY_NAME:-Ubuntu 26.04}"
    else
        warn "${PRETTY_NAME:-unknown distribution}: untested, only Ubuntu 26.04 LTS is (continuing)"
    fi
else
    warn "unknown distribution (no /etc/os-release): untested (continuing)"
fi

# GNOME Shell: the extension declares version 50 only, so anything else cannot load it.
if command -v gnome-shell >/dev/null; then
    shell_version="$(gnome-shell --version 2>/dev/null | grep -oE '[0-9]+(\.[0-9]+)*' | head -n1)"
    if [[ "${shell_version%%.*}" == "50" ]]; then
        ok "GNOME Shell $shell_version"
    else
        fail "GNOME Shell ${shell_version:-unknown}: g-stats needs GNOME Shell 50"
    fi
else
    fail "GNOME Shell not found: g-stats is a GNOME Shell extension"
fi

# Session type and architecture: warnings only.
case "${XDG_SESSION_TYPE:-}" in
    wayland) ok "Wayland session" ;;
    "") warn "session type unknown (not run from a desktop session?); Wayland is the tested one" ;;
    *) warn "$XDG_SESSION_TYPE session: untested, Wayland is the tested one (continuing)" ;;
esac
arch="$(uname -m)"
[[ "$arch" == "x86_64" ]] && ok "x86_64" || warn "$arch: untested, x86_64 is the tested one (continuing)"

# Build tools.
# Rust: from rustup, Rust's official installer (https://rustup.rs); it needs a C linker.
rustup_hint="install Rust with rustup, Rust's official installer: https://rustup.rs (docs/installation.md)"
# Node.js: the current LTS release from nvm (.nvmrc says lts/*); Ubuntu's own nodejs is older.
node_min=26
nvm_hint="install the current Node.js LTS with nvm: run 'nvm install' in the g-stats folder (docs/installation.md)"
if command -v rustc >/dev/null && command -v cargo >/dev/null; then
    rust_version="$(rustc --version | awk '{print $2}')"
    if version_at_least "$rust_version" 1.85; then
        ok "Rust $rust_version"
    else
        fail "Rust $rust_version is too old (1.85 or newer needed); update it with: rustup update"
    fi
else
    fail "Rust (rustc, cargo) not found: $rustup_hint"
fi
if command -v cc >/dev/null; then
    ok "C linker (cc)"
else
    fail "C linker (cc) not found, which Rust needs: sudo apt install build-essential"
fi
if command -v node >/dev/null && command -v npm >/dev/null; then
    node_version="$(node --version | sed 's/^v//')"
    if version_at_least "$node_version" "$node_min"; then
        ok "Node.js $node_version"
    else
        fail "Node.js $node_version is too old ($node_min or newer needed); $nvm_hint"
    fi
else
    fail "Node.js (node, npm) not found; $nvm_hint"
fi

# User extensions switched off globally: g-stats would install but never show.
if command -v gsettings >/dev/null &&
    [[ "$(gsettings get org.gnome.shell disable-user-extensions 2>/dev/null)" == "true" ]]; then
    warn "user extensions are switched off; turn them on in the Extensions app, or with:" \
        "gsettings set org.gnome.shell disable-user-extensions false"
fi

if ((errors > 0)); then
    echo "Cannot install: $errors problem(s) above."
    exit 1
fi
((warnings > 0)) && echo "Ready, with $warnings warning(s) above." || echo "Ready."
