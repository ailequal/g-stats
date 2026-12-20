#!/usr/bin/env bash
# Decides whether the checked-out commit is a release, for .github/workflows/release.yml.
#
# The version is the workspace version in Cargo.toml (a test keeps every other version file
# equal to it). The commit is a release when CHANGELOG.md has a dated entry for that version,
# `## [X.Y.Z] - YYYY-MM-DD`: dating the entry is what asks for the release. An entry still
# marked `Unreleased`, or none at all, means "not yet". Whether the tag already exists (the
# version was released before) is checked by the workflow, which can ask GitHub.
#
# Prints `key=value` lines, ready for $GITHUB_OUTPUT:
#   version=1.0.0  tag=v1.0.0  date=2026-12-20 (empty when not dated)  release=true|false
#
# Usage: scripts/release-plan.sh   (from anywhere in the repository)
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"

version="$(sed -n '/^\[workspace\.package\]/,/^\[/{s/^version = "\([^"]*\)"$/\1/p}' "$repo/Cargo.toml")"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "release-plan: no X.Y.Z workspace version in Cargo.toml (found '$version')" >&2
    exit 1
fi

heading="$(grep -m1 -F "## [$version]" "$repo/CHANGELOG.md" || true)"
date=""
if [[ "$heading" =~ ^##\ \[$version\]\ -\ ([0-9]{4}-[0-9]{2}-[0-9]{2})$ ]]; then
    date="${BASH_REMATCH[1]}"
fi

echo "version=$version"
echo "tag=v$version"
echo "date=$date"
if [[ -n "$date" ]]; then
    echo "release=true"
else
    echo "release=false"
    echo "release-plan: CHANGELOG.md has no dated entry for $version (found: '${heading:-nothing}'): not a release" >&2
fi
