#!/usr/bin/env bash
# Stage the browser app the way GitHub Pages serves it.
#
# Usage: tools/stage-web.sh [dir]
#
# dir defaults to web. Any other dir first receives a copy of web/, so
#   tools/stage-web.sh /tmp/preview
# gives a complete local preview (including web/pkg/ when it was built).
# For every demo mode this copies bundle.json, response.json, report.json and
# the saved repair rounds from demo/<mode>/ (bundle, response and repairs from
# run/) into <dir>/demo/<mode>/, and writes repairs.json: the manifest the page
# reads so it never probes for a file that is not there. It also copies
# demo/staged/expected.json to <dir>/demo/expected.json, the planted answer key
# the page scores the transcript and story demos against.
#
# Runs on macOS's bash 3.2 as well as bash 5: no mapfile, no associative
# arrays, no case conversion, and no expansion of an empty array under set -u.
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

# Checked before anything is touched: a missing answer key stops the staging.
expected="$root/demo/staged/expected.json"
if [ ! -f "$expected" ]; then
  echo "stage-web: missing $expected (the planted answer key is missing)" >&2
  exit 1
fi

if [ "$target" != "$web_abs" ]; then
  mkdir -p "$target"
  cp -R "$web/." "$target/"
fi

for mode in transcript story drift drift-max absence; do
  run="$root/demo/$mode/run"
  report="$root/demo/$mode/report.json"
  dest="$target/demo/$mode"

  # Check the whole mode before touching dest: a refused mode stages nothing.
  for required in bundle.json response.json; do
    if [ ! -f "$run/$required" ]; then
      echo "stage-web: missing $run/$required (the recorded run is incomplete)" >&2
      exit 1
    fi
  done
  if [ ! -f "$report" ]; then
    echo "stage-web: missing $report (the recorded report is missing)" >&2
    exit 1
  fi

  repairs=()
  repair_count=0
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
    repairs[$repair_count]="$name"
    repair_count=$((repair_count + 1))
  done

  # Numeric order: repair-10.json comes after repair-9.json. POSIX sort
  # options only, then read back line by line (no mapfile in bash 3.2).
  if [ "$repair_count" -gt 1 ]; then
    sorted="$(printf '%s\n' "${repairs[@]}" | sort -t- -k2,2n)"
    repairs=()
    new_count=0
    while IFS= read -r name; do
      [ -n "$name" ] || continue
      repairs[$new_count]="$name"
      new_count=$((new_count + 1))
    done <<EOF
$sorted
EOF
    repair_count="$new_count"
  fi

  mkdir -p "$dest"
  rm -f "$dest"/repair-*.json "$dest"/repairs.json "$dest"/report.json
  cp "$run/bundle.json" "$run/response.json" "$dest/"
  cp "$report" "$dest/report.json"
  i=0
  while [ "$i" -lt "$repair_count" ]; do
    cp "$run/${repairs[$i]}" "$dest/"
    i=$((i + 1))
  done

  json="["
  separator=""
  i=0
  while [ "$i" -lt "$repair_count" ]; do
    json+="$separator\"${repairs[$i]}\""
    separator=","
    i=$((i + 1))
  done
  json+="]"
  printf '%s\n' "$json" > "$dest/repairs.json"

  if [ "$repair_count" -eq 0 ]; then
    echo "$mode: no repair rounds"
  elif [ "$repair_count" -eq 1 ]; then
    echo "$mode: 1 repair round (${repairs[0]})"
  else
    list=""
    i=0
    while [ "$i" -lt "$repair_count" ]; do
      if [ -z "$list" ]; then
        list="${repairs[$i]}"
      else
        list="$list, ${repairs[$i]}"
      fi
      i=$((i + 1))
    done
    echo "$mode: $repair_count repair rounds ($list)"
  fi
done

# The planted answer key sits beside the demo folders. Remove a stale copy
# first, so a removed or renamed source never leaves an old key behind.
mkdir -p "$target/demo"
rm -f "$target/demo/expected.json"
cp "$expected" "$target/demo/expected.json"
