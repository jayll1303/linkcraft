#!/usr/bin/env bash
# Build one platform's MCP bundle: packaging/mcpb.sh <binary> <asset-suffix> <darwin|win32|linux> <version> <out-dir>
# e.g. packaging/mcpb.sh target/release/linkcraft linux-x86_64 linux 0.3.0 dist
set -euo pipefail
BIN="$1"; SUFFIX="$2"; PLATFORM="$3"; VERSION="$4"; OUT="$5"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
STAGE="$(mktemp -d)"
EXE="linkcraft"
[[ "$PLATFORM" == "win32" ]] && EXE="linkcraft.exe"

mkdir -p "$STAGE/server" "$OUT"
install -m 755 "$BIN" "$STAGE/server/$EXE"
cp "$ROOT/assets/icons/linkcraft-512.png" "$STAGE/icon.png"
cp "$ROOT/LICENSE-MIT" "$ROOT/LICENSE-APACHE" "$STAGE/"
jq --arg v "$VERSION" --arg p "$PLATFORM" --arg exe "server/$EXE" '
  .version = $v
  | .server.entry_point = $exe
  | .server.mcp_config.command = ("${__dirname}/" + $exe)
  | .compatibility.platforms = [$p]
' "$ROOT/mcpb/manifest.json" > "$STAGE/manifest.json"

npx --yes @anthropic-ai/mcpb@2 validate "$STAGE/manifest.json"
npx --yes @anthropic-ai/mcpb@2 pack "$STAGE" "$OUT/linkcraft-$SUFFIX.mcpb"
npx --yes @anthropic-ai/mcpb@2 info "$OUT/linkcraft-$SUFFIX.mcpb"
rm -rf "$STAGE"
