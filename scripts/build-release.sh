#!/usr/bin/env bash
# Builds the file for the release page: one program that runs on any x86-64 Linux.
#
# Needs: rustup target add x86_64-unknown-linux-musl
# Result: target/package/install-crash-test-x86_64-linux.tar.gz
set -euo pipefail
cd "$(dirname "$0")/.."

target=x86_64-unknown-linux-musl
name=install-crash-test-x86_64-linux
out=target/package
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)

refuse() {
    echo "Not packed: $*" >&2
    exit 1
}

# A file from an earlier build must not pass for this one.
rm -rf "$out"
cargo build --release --locked --target "$target"
program="target/$target/release/install-crash-test"

# A program that needs the system's libraries does not start on a system with older ones.
headers=$(readelf --program-headers --dynamic --wide "$program")
[[ "$headers" == *LOAD* ]] || refuse "readelf shows no program headers"
[[ "$headers" != *INTERP* && "$headers" != *NEEDED* ]] || refuse "the program needs system libraries"
# The folder names of the machine it was built on are nobody's business.
if grep --quiet --text --fixed-strings -- "$HOME" "$program"; then
    refuse "the program contains the path $HOME"
fi
said=$("$program" --version)
[[ "$said" == "install-crash-test $version" ]] || refuse "it says '$said', Cargo.toml says $version"

mkdir -p "$out/$name"
cp "$program" LICENSE "$out/$name/"
# The notices of Rust's standard library and of musl, because both are part of the program.
cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" scripts/musl-COPYRIGHT.txt "$out/$name/"

# No user names and no build time: everything carries the date of the commit, in UTC.
tar --create --directory "$out" --sort=name --owner=0 --group=0 --numeric-owner \
    --mode=u=rwX,go=rX --mtime="@$(git log -1 --format=%ct)" "$name" |
    gzip --no-name --best > "$out/$name.tar.gz"
TZ=UTC tar --list --verbose --file "$out/$name.tar.gz"
echo "Ready: $out/$name.tar.gz"
