#!/usr/bin/env bash
# Builds the tachoparser `dddparser` binary as a Tauri sidecar for the given Rust target triple.
# Usage: scripts/build-dddparser.sh [target-triple]   (default: host triple)
set -euo pipefail
TACHOPARSER_COMMIT=55dbeb051f24ca6147f1033e001f63cc771a8ec1
TRIPLE="${1:-$(rustc -vV | sed -n 's/^host: //p')}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="$ROOT/target/tachoparser"

if [ ! -d "$WORK/.git" ]; then
  git clone https://github.com/traconiq/tachoparser.git "$WORK"
fi
git -C "$WORK" fetch --depth 1 origin "$TACHOPARSER_COMMIT"
git -C "$WORK" checkout -q "$TACHOPARSER_COMMIT"
# The parser embeds ERCA public keys; without them it still decodes, only signatures stay unverified.
touch "$WORK/internal/pkg/certificates/pks1/placeholder.bin" "$WORK/internal/pkg/certificates/pks2/placeholder.bin"

case "$TRIPLE" in
  x86_64-pc-windows-msvc) GOOS=windows GOARCH=amd64 EXT=.exe ;;
  aarch64-pc-windows-msvc) GOOS=windows GOARCH=arm64 EXT=.exe ;;
  x86_64-apple-darwin) GOOS=darwin GOARCH=amd64 EXT= ;;
  aarch64-apple-darwin) GOOS=darwin GOARCH=arm64 EXT= ;;
  x86_64-unknown-linux-gnu) GOOS=linux GOARCH=amd64 EXT= ;;
  *) echo "unsupported target $TRIPLE" >&2; exit 1 ;;
esac

mkdir -p "$ROOT/src-tauri/binaries"
(cd "$WORK/cmd/dddparser" && CGO_ENABLED=0 GOOS=$GOOS GOARCH=$GOARCH go build -o "$ROOT/src-tauri/binaries/dddparser-$TRIPLE$EXT" .)
echo "built src-tauri/binaries/dddparser-$TRIPLE$EXT"
