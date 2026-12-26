#!/usr/bin/env bash
# Runs all tests, shows how much of src/ they reach, and fails below the minimum.
#
# Uses only what Rust ships: rustup component add llvm-tools
# Needs the variables from scripts/get-tools.sh.
set -euo pipefail
cd "$(dirname "$0")/.."

minimum=95 # percent of lines

tools="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin"
if [[ ! -x "$tools/llvm-cov" ]]; then
    echo "llvm-cov is missing. Run: rustup component add llvm-tools" >&2
    exit 1
fi

out="$PWD/target/coverage"
rm -rf "$out/raw"
mkdir -p "$out/raw"
export RUSTFLAGS="-C instrument-coverage" CARGO_TARGET_DIR="$out/build"
export LLVM_PROFILE_FILE="$out/raw/%p-%m.profraw"

cargo test --locked -- --include-ignored

# The test programs of this build, as cargo names them.
objects=(--object "$out/build/debug/install-crash-test")
while IFS= read -r program; do
    objects+=(--object "$program")
done < <(cargo test --locked --no-run --message-format=json 2>/dev/null |
    python3 -I -c '
import json, sys
for line in sys.stdin:
    program = json.loads(line).get("executable")
    if program:
        print(program)')

"$tools/llvm-profdata" merge --sparse "$out"/raw/*.profraw --output "$out/all.profdata"
options=(--instr-profile "$out/all.profdata" --ignore-filename-regex '(/tests/|/rustc/|\.cargo/)')
"$tools/llvm-cov" report "${options[@]}" "${objects[@]}"
"$tools/llvm-cov" show "${options[@]}" "${objects[@]}" --format html --output-dir "$out/html"
echo "Line by line: $out/html/index.html"

"$tools/llvm-cov" export --summary-only "${options[@]}" "${objects[@]}" |
    python3 -I -c '
import json, sys
minimum = float(sys.argv[1])
data = json.load(sys.stdin)["data"][0]
files, lines = data["files"], data["totals"]["lines"]
if len(files) < 9:
    sys.exit(f"Only {len(files)} source files were measured, so the number means nothing.")
percent = 100 * lines["covered"] / lines["count"]
print("{:.1f}% of {} lines in {} files; the minimum is {:g}%".format(
    percent, lines["count"], len(files), minimum))
if percent < minimum:
    sys.exit("Too low: test the new code, or say in the pull request why it cannot be tested.")
' "$minimum"
