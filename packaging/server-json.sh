#!/usr/bin/env bash
# Fill server.json with this release's version, asset URLs and SHA-256 sums:
# packaging/server-json.sh <version> <dir-with-.mcpb-files> > server.json
set -euo pipefail
VERSION="$1"; DIR="$2"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BASE="https://github.com/jayll1303/linkcraft/releases/download/v${VERSION}"
PKGS='[]'
for f in "$DIR"/linkcraft-*.mcpb; do
  name="$(basename "$f")"
  sum="$( (sha256sum "$f" 2>/dev/null || shasum -a 256 "$f") | cut -d' ' -f1)"
  PKGS="$(jq --arg id "$BASE/$name" --arg v "$VERSION" --arg sha "$sum" \
    '. + [{registryType: "mcpb", identifier: $id, version: $v, fileSha256: $sha, transport: {type: "stdio"}}]' <<<"$PKGS")"
done
[[ "$PKGS" != '[]' ]] || { echo "no .mcpb files in $DIR" >&2; exit 1; }
jq --arg v "$VERSION" --argjson pkgs "$PKGS" '.version = $v | .packages = $pkgs' "$ROOT/server.json"
