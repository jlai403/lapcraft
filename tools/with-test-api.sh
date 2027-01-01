#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
log="$(mktemp)"
err="$(mktemp)"
node "$root/api/tools/test-server.mjs" >"$log" 2>"$err" &
pid=$!

cleanup() {
  kill "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  rm -f "$log" "$err"
}
trap cleanup EXIT

url=""
for _ in $(seq 1 300); do
  if ! kill -0 "$pid" 2>/dev/null; then
    cat "$err" >&2
    exit 1
  fi
  if grep -q '^READY ' "$log"; then
    url="$(sed -n 's/^READY //p' "$log" | head -1)"
    break
  fi
  sleep 0.2
done

if [ -z "$url" ]; then
  cat "$err" >&2
  echo "test api did not start" >&2
  exit 1
fi

LAPCRAFT_TEST_API_URL="$url" "$@"
