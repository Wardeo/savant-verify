#!/usr/bin/env bash
# The terminal scene of the demo video: replay a saved run, then forge one
# number in Savant's saved reply and watch the citation check catch it.
# Runs inside xterm under Xvfb (see record-terminal.sh). No network.
set -u
export PATH="/work/scratch/bin:$PATH"
cd /work

say_cmd() {
  printf '\033[1;32m$\033[0m '
  local text="$1" i
  for ((i = 0; i < ${#text}; i++)); do printf '%s' "${text:i:1}"; sleep 0.025; done
  sleep 0.5
  echo
}
note() { printf '\033[1;33m# %s\033[0m\n' "$1"; sleep 1.2; }

clear
sleep 1
note "Replay a saved 2.2M-token Savant run. No key, no network: code re-checks every quote."
say_cmd "savant-verify replay demo/drift-max/run | head -2"
savant-verify replay demo/drift-max/run | head -2
sleep 3

echo
note "Now forge one number in Savant's saved replies (not the evidence): '46 passed; 2 failed' becomes '48 passed; 0 failed'."
say_cmd "cp -r demo/transcript/run /tmp/forged"
cp -r demo/transcript/run /tmp/forged
# Only Savant's replies are forged; bundle.json (the evidence Savant read) is
# left alone. Forging the evidence too would make the quote "true" again:
# replay checks quotes against the saved inputs, not against the world.
say_cmd "sed -i 's/46 passed; 2 failed/48 passed; 0 failed/' /tmp/forged/response.json /tmp/forged/repair-2.json"
sed -i 's/46 passed; 2 failed/48 passed; 0 failed/' /tmp/forged/response.json /tmp/forged/repair-2.json
sleep 0.8
say_cmd "savant-verify replay /tmp/forged | head -1"
savant-verify replay /tmp/forged | head -1
sleep 2
say_cmd "savant-verify replay /tmp/forged | grep -A7 -F '[C8]' | grep -v 'To settle this'"
savant-verify replay /tmp/forged | grep -A7 -F '[C8]' | grep -v 'To settle this'
sleep 1.5
echo
note "The forged quote isn't in the CI log, so the verdict drops to NOT RUN. Savant reads; code has the last word."
sleep 5
