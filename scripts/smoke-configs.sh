#!/usr/bin/env bash
# Runs the headless smoke test once per configuration file and saves screenshots, as a quick
# visual regression check of the top bar and dropdown under different settings.
#
# Usage: scripts/smoke-configs.sh [tests|examples|all]     (default: tests)
#   tests     config/tests/*.toml (edge cases)
#   examples  config/examples/*.toml
#   all       both
#
# Screenshots: .dev/configs/<set>-<name>.png (top bar), -dropdown.png (whole screen with the
# dropdown open) and -reload.png (after the smoke test's own hot-reload phase).
# Expects `just build` to have run. Takes about 25 seconds per file.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
which="${1:-tests}"
case "$which" in
    tests) sets=(tests) ;;
    examples) sets=(examples) ;;
    all) sets=(tests examples) ;;
    *) echo "usage: $0 [tests|examples|all]" >&2; exit 2 ;;
esac

out="$repo/.dev/configs"
mkdir -p "$out"
passed=0
failed=()
for set in "${sets[@]}"; do
    for file in "$repo/config/$set"/*.toml; do
        name="$set-$(basename "$file" .toml)"
        printf '%-36s ' "$name"
        if G_STATS_SMOKE_CONFIG="$file" "$repo/scripts/smoke-test.sh" 9 "$out/$name.png" \
            > "$out/$name.log" 2>&1; then
            echo "passed"
            passed=$((passed + 1))
        else
            echo "FAILED (see .dev/configs/$name.log)"
            failed+=("$name")
        fi
    done
done

echo
echo "$passed passed, ${#failed[@]} failed. Screenshots in .dev/configs/"
[[ ${#failed[@]} -eq 0 ]]
