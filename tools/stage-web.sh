#!/usr/bin/env bash
# Stage the browser app the way GitHub Pages serves it.
#
# Usage: tools/stage-web.sh [dir]
#
# dir defaults to web. Any other dir first receives a copy of web/, so
#   tools/stage-web.sh /tmp/preview
# gives a complete local preview (including web/pkg/ when it was built).
# For every demo mode this copies bundle.json, response.json and the saved
# repair rounds from demo/<mode>/run/ into <dir>/demo/<mode>/, and writes
# repairs.json: the manifest the page reads so it never probes for a file
# that is not there.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
dir="${1:-web}"

# Absolute form of dir, whether or not it exists yet.
if [ -d "$dir" ]; then
  target="$(cd "$dir" && pwd)"
else
  case "$dir" in
    /*) target="$dir" ;;
    *) target="$PWD/$dir" ;;
  esac
fi

web="$root/web"
web_abs="$(cd "$web" && pwd)"

if [ "$target" != "$web_abs" ]; then
  mkdir -p "$target"
  cp -R "$web/." "$target/"
fi

for mode in transcript story drift drift-max absence; do
  run="$root/demo/$mode/run"
  dest="$target/demo/$mode"

  # Check the whole mode before touching dest: a refused mode stages nothing.
  for required in bundle.json response.json; do
    if [ ! -f "$run/$required" ]; then
      echo "stage-web: missing $run/$required (the recorded run is incomplete)" >&2
      exit 1
    fi
  done

  repairs=()
  for file in "$run"/repair-*.json; do
    [ -e "$file" ] || continue
    name="$(basename "$file")"
    round="${name#repair-}"
    round="${round%.json}"
    case "$round" in
      ''|*[!0-9]*)
        echo "stage-web: $run/$name is not named repair-<digits>.json; rename it to repair-<round>.json (round 2 or later)" >&2
        exit 1
        ;;
    esac
    normalized="$round"
    while [ "${#normalized}" -gt 1 ] && [ "${normalized#0}" != "$normalized" ]; do
      normalized="${normalized#0}"
    done
    if [ "$normalized" != "$round" ]; then
      echo "stage-web: $run/$name has a leading zero; rename it to repair-$normalized.json (round 2 or later)" >&2
      exit 1
    fi
    if [ "${#normalized}" -eq 1 ] && [ "$normalized" -lt 2 ]; then
      echo "stage-web: $run/$name names round $normalized, but round 1 is the original audit (response.json); repairs start at round 2, so rename it to repair-2.json or later" >&2
      exit 1
    fi
    repairs+=("$name")
  done

  # Numeric order: repair-10.json comes after repair-9.json.
  if [ "${#repairs[@]}" -gt 1 ]; then
    mapfile -t repairs < <(printf '%s\n' "${repairs[@]}" | sort -t- -k2,2n)
  fi

  mkdir -p "$dest"
  rm -f "$dest"/repair-*.json "$dest"/repairs.json
  cp "$run/bundle.json" "$run/response.json" "$dest/"
  for name in "${repairs[@]}"; do
    cp "$run/$name" "$dest/"
  done

  json="["
  separator=""
  for name in "${repairs[@]}"; do
    json+="$separator\"$name\""
    separator=","
  done
  json+="]"
  printf '%s\n' "$json" > "$dest/repairs.json"

  count="${#repairs[@]}"
  if [ "$count" -eq 0 ]; then
    echo "$mode: no repair rounds"
  elif [ "$count" -eq 1 ]; then
    echo "$mode: 1 repair round (${repairs[0]})"
  else
    list="$(printf '%s, ' "${repairs[@]}")"
    echo "$mode: $count repair rounds (${list%, })"
  fi
done
