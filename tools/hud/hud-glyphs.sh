#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SEED="$ROOT/android/app/src/main/assets/seed-laps.zip"
OUT="$ROOT/android/app/src/main/assets/hud-glyphs"
ATLAS="$ROOT/android/core/src/main/resources/hud/atlas.bin"
FRAMES="$ROOT/android/core/src/test/resources/hud"
BUILD=0
CHECK=0
E2E=0
EXPORT_ATLAS=0
EXPORT_FRAMES=0
EXPORT_CONFORMANCE=0
CACHE=""
LAP_INDEX=""

while [[ $# -gt 0 ]]; do
    case "$1" in
        --build) BUILD=1; shift ;;
        --check) CHECK=1; shift ;;
        --e2e) E2E=1; shift ;;
        --export-atlas) EXPORT_ATLAS=1; shift ;;
        --export-frames) EXPORT_FRAMES=1; shift ;;
        --export-conformance) EXPORT_CONFORMANCE=1; shift ;;
        --seed-laps) SEED="$2"; shift 2 ;;
        --out) OUT="$2"; shift 2 ;;
        --atlas) ATLAS="$2"; shift 2 ;;
        --frames) FRAMES="$2"; shift 2 ;;
        --cache-dir) CACHE="$2"; shift 2 ;;
        --lap-index) LAP_INDEX="$2"; shift 2 ;;
        --help|-h)
            cat <<EOF
Usage: $0 [--build] [--check] [--e2e] [--export-atlas] [--export-frames] [--export-conformance]
  --build               Harvest templates from lap 01 in the seed zip
  --check               Per-frame accuracy on held-out lap 02
  --e2e                 Start-recovery pass rate over random probe sets
  --export-atlas        Write hud/atlas.bin for :core
  --export-frames       Write the :core test frames from lap 02
  --export-conformance  Write conformance.json beside the :core test frames
  --seed-laps PATH      Seed zip (default: android/app/src/main/assets/seed-laps.zip)
  --out DIR             Template dir (default: android/app/src/main/assets/hud-glyphs)
  --atlas PATH          Atlas output (default: android/core/src/main/resources/hud/atlas.bin)
  --frames DIR          Frame output (default: android/core/src/test/resources/hud)
  --cache-dir DIR       Reuse extracted frames between runs
  --lap-index N         Which seed lap to check/e2e (default: 1, the held-out lap)
EOF
            exit 0 ;;
        *) echo "unexpected arg: $1" >&2; exit 2 ;;
    esac
done

if [[ $BUILD -eq 0 && $CHECK -eq 0 && $E2E -eq 0 && $EXPORT_ATLAS -eq 0 && $EXPORT_FRAMES -eq 0 && $EXPORT_CONFORMANCE -eq 0 ]]; then
    echo "specify --build, --check, --e2e, --export-atlas, --export-frames, or --export-conformance" >&2
    exit 2
fi

args=(python3 "$ROOT/tools/hud/hud.py" --seed-laps "$SEED" --out "$OUT")
[[ -n "$CACHE" ]] && args+=(--cache-dir "$CACHE")
[[ -n "$LAP_INDEX" ]] && args+=(--lap-index "$LAP_INDEX")
[[ $BUILD -eq 1 ]] && args+=(--build)
[[ $CHECK -eq 1 ]] && args+=(--check)
[[ $E2E -eq 1 ]] && args+=(--e2e)
[[ $EXPORT_ATLAS -eq 1 ]] && args+=(--export-atlas "$ATLAS" --templates "$OUT")
[[ $EXPORT_FRAMES -eq 1 ]] && args+=(--export-frames "$FRAMES")
[[ $EXPORT_CONFORMANCE -eq 1 ]] && args+=(--export-conformance "$FRAMES" --templates "$OUT")

exec "${args[@]}"
