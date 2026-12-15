#!/usr/bin/env bash
# Put a `linkcraft` that has the `diff` command on PATH.
set -euo pipefail
DEST="${RUNNER_TEMP:-/tmp}/linkcraft-bin"
REPO="${LC_ACTION_REPO:-}"
[[ -n "$REPO" ]] || REPO="jayll1303/linkcraft"
mkdir -p "$DEST"

has_diff() { "$1" --help 2>/dev/null | grep -q "linkcraft diff"; }

if [[ "${LC_VERSION:-latest}" != "source" ]]; then
  if [[ "${LC_VERSION:-latest}" == "latest" ]]; then
    TAG="$(gh api "repos/$REPO/releases/latest" --jq .tag_name 2>/dev/null || true)"
  else
    TAG="v${LC_VERSION#v}"
  fi
  if [[ -n "$TAG" ]]; then
    URL="https://github.com/$REPO/releases/download/$TAG/linkcraft-${TAG#v}-linux-x86_64.tar.gz"
    if curl -fsSL "$URL" | tar -xz -C "$DEST" --strip-components=2 --wildcards '*/bin/linkcraft' 2>/dev/null \
      && has_diff "$DEST/linkcraft"; then
      echo "$DEST" >> "$GITHUB_PATH"
      echo "Using LinkCraft $TAG release binary"
      exit 0
    fi
    echo "::notice::LinkCraft $TAG has no usable 'diff' command; building from source"
  fi
fi

sudo apt-get update -qq
sudo apt-get install -y -qq libgtk-3-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libssl-dev fonts-dejavu-core
cargo install --locked --path "$LC_ACTION_PATH" --root "$DEST/src" --quiet
cp "$DEST/src/bin/linkcraft" "$DEST/linkcraft"
has_diff "$DEST/linkcraft"
echo "$DEST" >> "$GITHUB_PATH"
echo "Built LinkCraft from $LC_ACTION_PATH"
