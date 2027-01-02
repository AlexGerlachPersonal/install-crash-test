#!/usr/bin/env bash
# Fetches the exact pip, npm, pnpm, and Bun that the README tables were made with, plus Node.js.
# One test also needs an old pip: 24.0, as in Ubuntu 24.04.
#
# Every file is checked against the SHA-256 below before it is unpacked. Nothing is installed and
# no install script runs. Everything ends up in one folder that you can delete.
#
# Usage: scripts/get-tools.sh [FOLDER]      default: target/tools
#        . FOLDER/env.sh                    sets PATH and the ICT_ variables for the tests
set -euo pipefail

if [[ "$(uname -sm)" != "Linux x86_64" ]]; then
    echo "These files are for Linux on x86-64. Elsewhere, install the tools and set the ICT_ variables." >&2
    exit 1
fi

folder=${1:-"$(dirname "$0")/../target/tools"}
mkdir -p "$folder/downloads"
folder=$(cd "$folder" && pwd)

# fetch SHA256 URL: downloads unless the file is already there, and checks it either way.
fetch() {
    local file="$folder/downloads/${2##*/}"
    if [[ ! -e "$file" ]]; then
        echo "Fetching $2"
        curl --proto '=https' --proto-redir '=https' --fail --silent --show-error --location \
            --retry 3 --output "$file.part" "$2"
        mv "$file.part" "$file"
    fi
    if ! echo "$1  $file" | sha256sum --check --quiet; then
        echo "Wrong checksum, not unpacked: $file" >&2
        exit 1
    fi
}

fetch 382e7f8a496c242fcfa2063d23d7904cb5b0629a6cb059e26548f047511e41ae \
    https://nodejs.org/dist/v26.15.1/node-v26.15.1-linux-x64.tar.xz
fetch fa0711dd513fa1386bbad3962a292cb813461cb57dedf07d6eb7efe76dffe897 \
    https://registry.npmjs.org/npm/-/npm-12.2.3.tgz
fetch 49bb526fbc273538be733746d044ac016f20b12c74bf57dd35f5296c433ca2c2 \
    https://github.com/pnpm/pnpm/releases/download/v12.30.1/pnpm-linux-x64.tar.gz
fetch a88270d43012c3dd0bf41f1977af753851c383b179c889ae1dba822c43533b8e \
    https://github.com/oven-sh/bun/releases/download/bun-v1.5.0/bun-linux-x64.zip
fetch 5a08f47025d7d2502ca1434017098ba9ad26ab253cbfde8065aa4accc0d22afb \
    https://files.pythonhosted.org/packages/81/58/267b69da183283de67d6f1567dca30b7725f556a5a96451a096e426097e4/pip-26.3.1-py3-none-any.whl
fetch ba0d021a166865d2265246961bec0152ff124de910c5cc39f1156ce3fa7c69dc \
    https://files.pythonhosted.org/packages/8a/6a/19e9fe04fca059ccf770861c7d5721ab4c2aebc539889e97c7977528a53b/pip-24.0-py3-none-any.whl

# Node.js brings npm 11 with it.
rm -rf "$folder/node" "$folder/npm12" "$folder/pnpm" "$folder/bun" \
    "$folder/pip26" "$folder/pip24"
mkdir "$folder/node" "$folder/npm12" "$folder/pnpm" "$folder/bun" "$folder/pip26" "$folder/pip24"
tar -xf "$folder/downloads/node-v26.15.1-linux-x64.tar.xz" -C "$folder/node" --strip-components=1
tar -xf "$folder/downloads/npm-12.2.3.tgz" -C "$folder/npm12" --strip-components=1
tar -xf "$folder/downloads/pnpm-linux-x64.tar.gz" -C "$folder/pnpm"
unzip -q "$folder/downloads/bun-linux-x64.zip" -d "$folder/bun"
# pip runs from where it was unpacked. The small script makes it a program like the others.
for pip in pip26:26.3.1 pip24:24.0; do
    home="$folder/${pip%%:*}"
    unzip -q "$folder/downloads/pip-${pip#*:}-py3-none-any.whl" -d "$home/lib"
    printf '#!/usr/bin/env bash\nexec python3 -I %q "$@"\n' "$home/lib/pip" > "$home/pip"
    chmod +x "$home/pip"
done

{
    # shellcheck disable=SC2016 # $PATH is for the reader of env.sh to fill in
    printf 'export PATH=%q:"$PATH"\n' "$folder/node/bin"
    printf 'export ICT_PIP=%q\n' "$folder/pip26/pip"
    printf 'export ICT_PIP24=%q\n' "$folder/pip24/pip"
    printf 'export ICT_NPM11=%q\n' "$folder/node/bin/npm"
    printf 'export ICT_NPM12=%q\n' "$folder/npm12/bin/npm-cli.js"
    printf 'export ICT_PNPM=%q\n' "$folder/pnpm/pnpm"
    printf 'export ICT_BUN=%q\n' "$folder/bun/bun-linux-x64/bun"
} > "$folder/env.sh"

# shellcheck source=/dev/null
. "$folder/env.sh"
for program in "$ICT_PIP" "$ICT_PIP24" "$ICT_NPM11" "$ICT_NPM12" "$ICT_PNPM" "$ICT_BUN"; do
    echo "$program $(cd "$folder" && "$program" --version)"
done
echo "Ready. Now run: . $folder/env.sh"
