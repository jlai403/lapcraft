#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BIN="$ROOT/tools/demo/.build/gt7-telemetry-emulator"
BLOOD="${BLOOD:-}"

if [[ -z "$BLOOD" ]]; then
  BLOOD="$(type -P blood 2>/dev/null || true)"
  [[ -z "$BLOOD" && -x "$HOME/.blood/bin/blood" ]] && BLOOD="$HOME/.blood/bin/blood"
fi
[[ -n "$BLOOD" && -x "$BLOOD" ]] || { printf 'error: blood is not on PATH or at ~/.blood/bin/blood\n' >&2; exit 1; }

build() {
  mkdir -p "$(dirname "$BIN")"
  (cd "$ROOT/blood" && BLOOD_TOOLCHAIN_AUTO=1 "$BLOOD" build lapcraft.emulator.main -o "$BIN")
}

needs_build() {
  [[ -x "$BIN" ]] || return 0
  [[ -n "$(find "$ROOT/blood/telemetry" "$ROOT/blood/telemetry-emulator" "$ROOT/blood/workspace.blood" -newer "$BIN" -print -quit 2>/dev/null)" ]]
}

if [[ "${1:-}" == "build" ]]; then
  build
  exit 0
fi

if needs_build; then
  build >&2
fi

exec "$BIN" "$@"
