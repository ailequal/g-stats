#!/usr/bin/env bash
# Runs a Python helper of this folder with uv, in the environment that scripts/pyproject.toml
# and scripts/uv.lock pin (Python 3.14 or newer, dbus-fast). uv creates it in scripts/.venv
# on first use and only checks it afterwards; --locked stops if uv.lock is out of date.
# Python runs in isolated mode (-I): only that environment is importable, not the current
# folder, PYTHON* variables or user packages.
#
# The test and fixture scripts use it; installing and running g-stats never do.
#
# Usage: scripts/python.sh <script.py> [args...]
#        scripts/python.sh - [args...]   (the code comes from stdin)
#        scripts/python.sh --sync        (only prepare the environment, before a test
#                                         sandbox moves XDG_CACHE_HOME)
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
if ! command -v uv >/dev/null; then
    echo "uv is needed for the test helpers: https://docs.astral.sh/uv/getting-started/installation/" >&2
    exit 127
fi
if [[ "${1:-}" == "--sync" ]]; then
    exec uv sync --project "$here" --locked --quiet
fi
exec uv run --project "$here" --locked --quiet python -I "$@"
