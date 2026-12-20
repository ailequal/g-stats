#!/usr/bin/env bash
# Sets the project's version in every file that carries it (`just set-version X.Y.Z`):
#
# - Cargo.toml (the workspace version, which the daemon reports) and Cargo.lock;
# - extension/package.json and extension/package-lock.json (through npm);
# - extension/metadata.json (`version-name`, shown by the Extensions app);
# - scripts/pyproject.toml and scripts/uv.lock (through uv);
# - the `hello` example in docs/protocol.md.
#
# Then it runs the test that checks they all agree (crates/daemon/tests/versions.rs). The
# CHANGELOG.md entry is left to you: dating it is what makes the next push to main a release
# (docs/development.md, "Releasing").
#
# Usage: scripts/set-version.sh <X.Y.Z>
set -euo pipefail

version="${1:?usage: set-version.sh <X.Y.Z>}"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "set-version: '$version' is not X.Y.Z" >&2
    exit 2
fi
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

# Only the version line of [workspace.package]; dependency versions are left alone.
sed -i "/^\[workspace\.package\]/,/^\[/{s/^version = \"[^\"]*\"$/version = \"$version\"/}" Cargo.toml
cargo update --workspace --offline --quiet
(cd extension && npm version "$version" --no-git-tag-version --allow-same-version >/dev/null)
sed -i "s/\"version-name\": \"[^\"]*\"/\"version-name\": \"$version\"/" extension/metadata.json
sed -i "0,/^version = \"[^\"]*\"$/s//version = \"$version\"/" scripts/pyproject.toml
uv lock --project scripts --offline --quiet 2>/dev/null || uv lock --project scripts --quiet
sed -i "s/{\"type\":\"hello\",\"protocol\":1,\"version\":\"[^\"]*\"}/{\"type\":\"hello\",\"protocol\":1,\"version\":\"$version\"}/" docs/protocol.md

cargo test --quiet -p g-stats-daemon --test versions >/dev/null \
    || { echo "set-version: the version files still disagree (cargo test --test versions)" >&2; exit 1; }
echo "Version set to $version in Cargo.toml, Cargo.lock, extension/package.json,"
echo "extension/package-lock.json, extension/metadata.json, scripts/pyproject.toml,"
echo "scripts/uv.lock and docs/protocol.md. Next: give it an entry in CHANGELOG.md,"
echo "'## [$version] - YYYY-MM-DD'."
