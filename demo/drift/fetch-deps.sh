#!/usr/bin/env bash
# Fetch the exact dependency versions ripgrep 14.1.1 locks, from crates.io, and
# verify each archive's SHA-256 against ripgrep's own Cargo.lock before use.
# These hold the code that keeps many of ripgrep's documented promises
# (regex syntax, Unicode handling, literal optimizations, directory walking).
set -euo pipefail
RG="${1:?usage: fetch-deps.sh RIPGREP_DIR DEST_DIR}"
DEST="${2:?usage: fetch-deps.sh RIPGREP_DIR DEST_DIR}"
CRATES="regex@1.10.6 regex-automata@0.4.7 regex-syntax@0.8.4 aho-corasick@1.1.3 memchr@2.7.4 bstr@1.10.0 walkdir@2.5.0"
mkdir -p "$DEST"
for c in $CRATES; do
  name="${c%@*}"; ver="${c#*@}"
  want="$(awk -v n="$name" -v v="$ver" '
    $0=="name = \""n"\"" {hit=1; next}
    hit && $0=="version = \""v"\"" {ver=1; next}
    hit && ver && /^checksum = / {gsub(/"/,"",$3); print $3; exit}
    /^\[\[package\]\]/ {hit=0; ver=0}' "$RG/Cargo.lock")"
  [ -n "$want" ] || { echo "no checksum for $c in Cargo.lock" >&2; exit 1; }
  tmp="$DEST/$name-$ver.crate"
  curl -sSfL "https://static.crates.io/crates/$name/$name-$ver.crate" -o "$tmp"
  got="$(shasum -a 256 "$tmp" | cut -d' ' -f1)"
  if [ "$got" != "$want" ]; then
    echo "CHECKSUM MISMATCH for $c: lock=$want got=$got" >&2; rm -f "$tmp"; exit 1
  fi
  rm -rf "$DEST/$name"
  mkdir -p "$DEST/$name"
  tar -xzf "$tmp" -C "$DEST/$name" --strip-components=1
  rm -f "$tmp"
  echo "verified $c sha256=$got"
done
