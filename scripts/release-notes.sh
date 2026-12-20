#!/usr/bin/env bash
# Writes the GitHub release notes for a version to stdout: its CHANGELOG.md entry (without
# the heading), then how to install, update and verify the download.
#
# Usage: scripts/release-notes.sh <version> [owner/repo]
#   e.g. scripts/release-notes.sh 1.0.0      (`just release-notes` previews the current one)
set -euo pipefail

version="${1:?usage: release-notes.sh <version> [owner/repo]}"
repo_name="${2:-${GITHUB_REPOSITORY:-ailequal/g-stats}}"
root="$(cd "$(dirname "$0")/.." && pwd)"
uuid="g-stats@ailequal.github.io"

# The version's section of CHANGELOG.md, without its heading and without leading or
# trailing blank lines; it ends at the next entry or at the link definitions.
notes="$(awk -v v="$version" '
    index($0, "## [" v "]") == 1 { on = 1; next }
    on && (/^## \[/ || /^\[[^]]+\]: /) { exit }
    on && /^[[:space:]]*$/ { if (seen) blank++; next }
    on { while (blank > 0) { print ""; blank-- } print; seen = 1 }
' "$root/CHANGELOG.md")"
if ! grep -q '[^[:space:]]' <<<"$notes"; then
    echo "release-notes: CHANGELOG.md has no entry, or an empty one, for $version" >&2
    exit 1
fi

cat <<EOF
$notes

### Install

For **Ubuntu 26.04 LTS with GNOME Shell 50.1** (Wayland, x86_64), the only supported setup.
Nothing else is needed: no build tools, no root.

\`\`\`sh
wget -O g-stats.zip https://github.com/$repo_name/releases/download/v$version/g-stats.zip
gnome-extensions install --force g-stats.zip
\`\`\`

Log out and back in once, then turn it on with \`gnome-extensions enable $uuid\` (or the
Extensions app). To update, install the new \`g-stats.zip\` the same way and log out and back in;
to remove it, \`gnome-extensions uninstall $uuid\`.
[Every step, and building from source instead](https://github.com/$repo_name/blob/v$version/docs/installation.md).

### Verify the download

\`\`\`sh
wget -O SHA256SUMS https://github.com/$repo_name/releases/download/v$version/SHA256SUMS
sha256sum -c SHA256SUMS                               # g-stats.zip: OK
gh attestation verify g-stats.zip --repo $repo_name    # needs the GitHub CLI, logged in
\`\`\`

The checksum shows the file arrived intact; the attestation, that it was built from this
repository by its release workflow.
EOF
