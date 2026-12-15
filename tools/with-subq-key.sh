#!/usr/bin/env bash
# Run a command with ONLY SUBQ_API_KEY loaded from the local secrets file.
# The value is never printed. Other secrets in that file are not loaded.
set -euo pipefail
SECRETS="${MISTWIRE_SECRETS:-$HOME/Projects/mistwire/deploy/.env.secrets}"
line="$(grep -m1 '^export SUBQ_API_KEY=' "$SECRETS" || true)"
if [ -z "$line" ]; then
  echo "No SUBQ_API_KEY in the secrets file. Store it with /insert-api SUBQ_API_KEY." >&2
  exit 3
fi
eval "$line"
unset line
exec "$@"
