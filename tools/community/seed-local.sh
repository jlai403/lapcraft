#!/usr/bin/env bash
# Publishes the bundled seed laps into a local community so the Community tab has
# rows with replays. Local only: it adds two accounts and sessions to local D1.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
API="http://192.168.20.104:8787"
YES=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        --api) API="$2"; shift 2 ;;
        --yes) YES=1; shift ;;
        --help|-h)
            cat <<EOF
Usage: $0 [--api URL] [--yes]

Publishes the two bundled seed laps to a local API as two different accounts, each
with its replay. The accounts and their sessions are written into local D1, because
local sign-in codes go through Resend and nothing can read them.

Run the API first:

    cd api && bun run dev

Then run this script, sign in with any account in the app, and open Community.
Reseeding needs a fresh local database; a lap that was unpublished leaves a
tombstone under the same id.
EOF
            exit 0 ;;
        *) echo "unexpected arg: $1" >&2; exit 2 ;;
    esac
done

if ! curl -fsS -o /dev/null "$API/v1/health"; then
    echo "no API at $API. Start it with: cd api && bun run dev" >&2
    exit 2
fi

D1="$(find "$ROOT/api/.wrangler/state/v3/d1" -name '*.sqlite' ! -name 'metadata.sqlite' \
    -printf '%s %p\n' 2>/dev/null | sort -nr | head -1 | cut -d' ' -f2-)"
if [[ -z "$D1" ]]; then
    echo "no local D1 database under api/.wrangler. Run the API once, or: cd api && bun run db:migrate" >&2
    exit 2
fi

if [[ $YES -eq 0 ]]; then
    echo "This publishes two laps to $API and adds two local accounts. Press Enter to continue."
    read -r _
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
unzip -q "$ROOT/android/app/src/main/assets/seed-laps.zip" -d "$TMP"

cd "$ROOT"
bun tools/community/seed-local.ts "$TMP/library" "$API" "$D1"
