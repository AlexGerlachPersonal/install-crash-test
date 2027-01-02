#!/usr/bin/env bash
# Unpacks the release file and fails unless that program gives exactly the README tables.
#
# Needs the variables from scripts/get-tools.sh, and scripts/build-release.sh first.
set -euo pipefail
cd "$(dirname "$0")/.."

name=install-crash-test-x86_64-linux
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tar --extract --file "target/package/$name.tar.gz" --directory "$work"
program="$work/$name/install-crash-test"

# All at once, because each run has its own registry and folders.
choices=(cargo uv "pip=$ICT_PIP" "npm=$ICT_NPM11" "npm=$ICT_NPM12" "pnpm=$ICT_PNPM" "bun=$ICT_BUN")
runs=()
for i in "${!choices[@]}"; do
    options=(--tool "${choices[$i]%%=*}" --format markdown --jobs 2)
    if [[ "${choices[$i]}" == *=* ]]; then
        options+=(--program "${choices[$i]}")
    fi
    "$program" run "${options[@]}" > "$work/$i.md" 2> "$work/$i.err" &
    runs+=($!)
done
failed=0
for i in "${!choices[@]}"; do
    if ! wait "${runs[$i]}"; then
        echo "The run for ${choices[$i]} failed:" >&2
        cat "$work/$i.md" "$work/$i.err" >&2
        failed=1
    fi
done
[[ "$failed" == 0 ]] || exit 1

python3 -I - "$work" "${#choices[@]}" << 'PYTHON'
import pathlib, sys

work, count = pathlib.Path(sys.argv[1]), int(sys.argv[2])
readme = pathlib.Path("README.md").read_text()
wrong = 0
for i in range(count):
    # The title and the table. The README leaves out the notes below them.
    lines = (work / f"{i}.md").read_text().splitlines()
    rows = [n for n, line in enumerate(lines) if line.startswith("|")]
    if not rows or len(rows) < 10 or not lines[0].startswith("**"):
        sys.exit(f"Run {i} printed no full table, so there is nothing to compare.")
    table = "\n".join(lines[: rows[-1] + 1]) + "\n"
    same = table in readme
    print("ok     " if same else "DIFFERS", lines[0])
    if not same:
        print(table)
        wrong += 1
sys.exit(1 if wrong else 0)
PYTHON
