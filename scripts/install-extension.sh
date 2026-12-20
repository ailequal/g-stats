#!/usr/bin/env bash
# Installs the staged extension in the reloadable layout used by `just install`:
#
#   <target>/extension.js        the development loader (build/dev-loader.js)
#   <target>/metadata.json       read by the shell to discover the extension
#   <target>/stylesheet.css      loaded by the shell on every enable
#   <target>/builds/<id>/        the complete staged extension (code, icons, daemon)
#   <target>/builds/current      the id of the newest build
#   <target>/bin, <target>/icons links to the newest build's folders, for a shell that still
#                                runs code from a zip install (see below)
#
# Each install adds a new build folder; on the next enable the loader imports it, so code
# changes apply with disable/enable instead of a new login (docs/development.md). The
# previous build is kept until the next install, since the running shell may still use it;
# older ones are deleted.
#
# Replacing a release install (g-stats.zip, the standard layout without the loader): the
# running shell keeps the zip's extension code until the next login, and that code looks for
# `bin/g-stats-daemon` and `icons/` at the top. The links keep it working (with the new
# daemon) until the user logs out.
#
# Usage: scripts/install-extension.sh <stage-dir> <dev-loader.js> <target-dir>
set -euo pipefail

stage="$1"
loader="$2"
target="$3"

[[ -f "$stage/metadata.json" && -f "$loader" ]] || {
    echo "Nothing staged: run 'just build' first." >&2
    exit 1
}

id="$(date +%Y%m%d-%H%M%S)-$$"
builds="$target/builds"
previous=""
[[ -f "$builds/current" ]] && previous="$(<"$builds/current")"

# Refuse anything that does not look like an extension directory (named after its UUID).
[[ "$(basename "$target")" == *@* ]] || {
    echo "Not an extension directory: $target" >&2
    exit 1
}
# A directory in the standard layout (a zip install): replace it entirely.
[[ -d "$builds" ]] || rm -rf "$target"
mkdir -p "$builds"

# Old builds, except the one the shell may be running.
shopt -s nullglob
for dir in "$builds"/*/; do
    name="$(basename "$dir")"
    [[ "$name" == "$previous" ]] || rm -rf "${builds:?}/$name"
done

cp -r "$stage" "$builds/$id"
cp "$stage/metadata.json" "$stage/stylesheet.css" "$target/"
cp "$loader" "$target/extension.js"
ln -sfn "builds/$id/bin" "$target/bin"
ln -sfn "builds/$id/icons" "$target/icons"
# Written last: the loader never sees a half-copied build.
printf '%s\n' "$id" >"$builds/current.tmp"
mv "$builds/current.tmp" "$builds/current"
echo "Installed build $id to $target"
