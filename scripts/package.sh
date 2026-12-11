#!/usr/bin/env bash
# Builds the Windows release zip: scripts/package.sh /path/to/PresentMon-2.6.1-x64.exe
set -euo pipefail
if [ $# -ne 1 ] || [ ! -f "$1" ]; then
  echo "usage: scripts/package.sh <path to PresentMon-2.6.1-x64.exe>" >&2
  exit 2
fi
PM="$1"
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo xwin build --release --target x86_64-pc-windows-msvc -p who-lagged
scripts/third-party.sh
NAME="WhoLagged-$VERSION-win64"
STAGE="dist/$NAME"
rm -rf "$STAGE" "dist/$NAME.zip"
mkdir -p "$STAGE"
cp target/x86_64-pc-windows-msvc/release/who-lagged.exe "$STAGE/"
cp "$PM" "$STAGE/PresentMon.exe"
cp LICENSE licenses/PresentMon-LICENSE.txt THIRD_PARTY_LICENSES.md README.md README.pt-BR.md "$STAGE/"
(cd dist && zip -qr "$NAME.zip" "$NAME")
echo "dist/$NAME.zip"
