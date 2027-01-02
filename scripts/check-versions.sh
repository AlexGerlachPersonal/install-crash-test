#!/usr/bin/env bash
# Fails unless the README tables name exactly the versions that are tested here.
# Needs the variables from scripts/get-tools.sh.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --quiet --locked
seen=0
for choice in cargo uv "pip=$ICT_PIP" "npm=$ICT_NPM11" "npm=$ICT_NPM12" "pnpm=$ICT_PNPM" "bun=$ICT_BUN"; do
    tool=${choice%%=*}
    options=(--tool "$tool" --case plain-install --setting default --format markdown)
    if [[ "$choice" == *=* ]]; then
        options+=(--program "$choice")
    fi
    title=$(target/debug/install-crash-test "${options[@]}" | head -n 1)
    if ! grep --quiet --line-regexp --fixed-strings -- "$title" README.md; then
        echo "The README has no table titled: $title" >&2
        exit 1
    fi
    echo "ok $title"
    seen=$((seen + 1))
done
tables=$(grep --count '^\*\*.*\*\*$' README.md)
if [[ "$seen" != "$tables" ]]; then
    echo "The README has $tables tables with a version, and $seen were checked." >&2
    exit 1
fi
