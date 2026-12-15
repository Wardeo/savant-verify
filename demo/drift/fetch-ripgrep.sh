#!/usr/bin/env bash
# Fetch the public drift-demo input: ripgrep at a pinned commit.
# ripgrep is by Andrew Gallant, dual-licensed MIT / Unlicense:
# https://github.com/BurntSushi/ripgrep
set -euo pipefail
DEST="${1:?usage: fetch-ripgrep.sh DEST_DIR}"
COMMIT=4649aa9700619f94cf9c66876e9549d83420e16c   # tag 14.1.1
rm -rf "$DEST"
git clone -q --depth 1 --branch 14.1.1 https://github.com/BurntSushi/ripgrep "$DEST"
got="$(git -C "$DEST" rev-parse HEAD)"
if [ "$got" != "$COMMIT" ]; then
  echo "pinned commit mismatch: wanted $COMMIT, got $got" >&2
  exit 1
fi
echo "ripgrep $COMMIT ready in $DEST"
