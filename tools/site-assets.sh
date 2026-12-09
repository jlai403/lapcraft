#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)/site"
MASTER="$ROOT/../tools/demo/master.mp4"
BEAT02="$ROOT/../tools/demo/beats/02.mkv"
BEAT04="$ROOT/../tools/demo/beats/04.mkv"
SYNC_TAKE="$ROOT/../tools/demo/beats/sync.mkv"

ASSETS="$ROOT/src/assets"
MEDIA="$ROOT/public/media"

mkdir -p "$ASSETS" "$MEDIA"

FORCE=0
CHECK=0
for arg in "$@"; do
  case "$arg" in
    --force) FORCE=1 ;;
    --check) CHECK=1 ;;
  esac
done

sz() { stat -c%s "$1" 2>/dev/null || stat -f%z "$1"; }

if [ "$CHECK" -eq 0 ]; then
  # scrub-portrait.mp4: 8s all-intra from the raw vertical take, 540x1212, no audio
  if [ "$FORCE" -eq 1 ] || [ ! -f "$MEDIA/scrub-portrait.mp4" ]; then
    echo "scrub-portrait.mp4"
    ffmpeg -y -hide_banner -loglevel error \
      -ss 1 -t 8 -i "$BEAT02" \
      -an -vf "fps=30,scale=540:-2" \
      -c:v libx264 -profile:v high -pix_fmt yuv420p \
      -g 1 -keyint_min 1 -sc_threshold 0 \
      -crf 26 -movflags +faststart \
      "$MEDIA/scrub-portrait.mp4"
    ffmpeg -y -hide_banner -loglevel error -ss 0 -i "$MEDIA/scrub-portrait.mp4" -frames:v 1 -q:v 3 "$MEDIA/scrub-portrait-poster.jpg"
  fi

  # demo.mp4: full 26s, 1280, CRF 24 (used by the Watch the full demo dialog)
  if [ "$FORCE" -eq 1 ] || [ ! -f "$MEDIA/demo.mp4" ]; then
    echo "demo.mp4"
    ffmpeg -y -hide_banner -loglevel error \
      -i "$MASTER" -an -vf "scale=1280:-2" \
      -c:v libx264 -crf 24 -preset slow -movflags +faststart -pix_fmt yuv420p \
      "$MEDIA/demo.mp4"
    ffmpeg -y -hide_banner -loglevel error -ss 2 -i "$MASTER" -frames:v 1 -q:v 3 "$MEDIA/demo-poster.jpg"
  fi

  STILLS="$ROOT/../tools/demo/stills"
  HOWTO="$ASSETS/how-to"
  mkdir -p "$HOWTO"

  # how-to stills: 864 wide, the same 0.8 scale as the hand-captured pages
  for name in sync-result; do
    out="$HOWTO/$name.png"
    if [ "$FORCE" -eq 1 ] || [ ! -f "$out" ] || [ "$STILLS/$name.png" -nt "$out" ]; then
      if [ -f "$STILLS/$name.png" ]; then
        echo "how-to/$name.png"
        # policy_control no longer hides the status bar on Android 17, so crop the top
        # bar out of the asset. 120 px matches the bar on a 1080x2424 capture.
        ffmpeg -y -hide_banner -loglevel error -i "$STILLS/$name.png" -frames:v 1 \
          -vf "crop=iw:ih-120:0:120,scale=864:-2" "$out"
      else
        echo "missing $STILLS/$name.png (run tools/demo/capture.sh --stills sync --lap '<time>')" >&2
      fi
    fi
  done

  # how-to sync animation: the last 6s hold the pill tap, the read and the landed
  # screen, so the cut does not depend on how long the reader took
  anim="$MEDIA/sync.gif"
  if [ -f "$SYNC_TAKE" ]; then
    if [ "$FORCE" -eq 1 ] || [ ! -f "$anim" ] || [ "$SYNC_TAKE" -nt "$anim" ]; then
      echo "media/sync.gif"
      # The last six seconds hold the tap, the read and the landed screen. Crop the
      # status bar, then keep the GIF under the 500 KB budget at 540 wide.
      ffmpeg -y -hide_banner -loglevel error -sseof -6 -i "$SYNC_TAKE" \
        -vf "crop=iw:ih-120:0:120,fps=8,scale=540:-2:flags=lanczos,split[a][b];[a]palettegen=max_colors=64[p];[b][p]paletteuse=dither=bayer:bayer_scale=4" \
        -loop 0 "$anim"
    fi
  else
    echo "missing $SYNC_TAKE (run tools/demo/capture.sh --stills sync --video --lap '<time>')" >&2
  fi

  # stills
  for name in lap-player charts; do
    out="$ASSETS/$name.png"
    if [ "$FORCE" -eq 1 ] || [ ! -f "$out" ]; then
      echo "$name.png"
      if [ -f "$STILLS/$name.png" ]; then
        ffmpeg -y -hide_banner -loglevel error -i "$STILLS/$name.png" -frames:v 1 -vf "scale=720:-2" "$out"
      else
        case "$name" in
          lap-player) ffmpeg -y -hide_banner -loglevel error -ss 3.5 -i "$BEAT02" -frames:v 1 -vf "scale=720:-2" "$out" ;;
          charts) ffmpeg -y -hide_banner -loglevel error -ss 8.0 -i "$BEAT02" -frames:v 1 -vf "scale=720:-2" "$out" ;;
        esac
      fi
    fi
  done

  # compare stills at 1440 wide
  for name in compare-video compare-telemetry; do
    out="$ASSETS/$name.png"
    if [ "$FORCE" -eq 1 ] || [ ! -f "$out" ]; then
      echo "$name.png"
      if [ -f "$STILLS/$name.png" ]; then
        ffmpeg -y -hide_banner -loglevel error -i "$STILLS/$name.png" -frames:v 1 -vf "scale=1440:-2" "$out"
      else
        ffmpeg -y -hide_banner -loglevel error -ss 2 -i "$BEAT04" -frames:v 1 -vf "scale=1440:-2" "$out"
      fi
    fi
  done

  # capture still from the Record screen
  if [ "$FORCE" -eq 1 ] || [ ! -f "$ASSETS/capture.png" ]; then
    echo "capture.png"
    if [ -f "$STILLS/capture.png" ]; then
      ffmpeg -y -hide_banner -loglevel error -i "$STILLS/capture.png" -frames:v 1 -vf "scale=540:-2" "$ASSETS/capture.png"
    else
      CAPTURE="$ROOT/../tools/demo/legacy/capture-01.mp4"
      if [ -f "$CAPTURE" ]; then
        ffmpeg -y -hide_banner -loglevel error -ss 2 -i "$CAPTURE" -frames:v 1 -vf "scale=540:-2" "$ASSETS/capture.png"
      fi
    fi
  fi

  # og.png: 1200x630 social card, dark canvas + app icon + caption
  OG="$ROOT/public/og.png"
  if [ "$FORCE" -eq 1 ] || [ ! -f "$OG" ]; then
    echo "og.png"
    ICON="$ROOT/../android/app/src/main/res/drawable-xxxhdpi/splash_icon.webp"
    FONT="$ROOT/../android/app/src/main/res/font/geist_medium.ttf"
    OGTEXT="$(mktemp)"
    printf 'Find the tenth.' > "$OGTEXT"
    ffmpeg -y -hide_banner -loglevel error \
      -f lavfi -i "color=c=0x0D1114:s=1200x630:r=1" \
      -i "$ICON" \
      -filter_complex "[1:v]scale=320:320[icon];[0:v][icon]overlay=(W-w)/2:(H-h)/2-60[withicon];[withicon]drawtext=fontfile=${FONT}:textfile=${OGTEXT}:fontsize=48:fontcolor=0x34D399:x=(w-text_w)/2:y=(h/2)+120[final]" \
      -map "[final]" -frames:v 1 "$OG"
    rm -f "$OGTEXT"
  fi

  # icon exports
  ICON="$ROOT/../docs/branding/ic_launcher_playstore.png"
  for spec in "512:icon-512.png" "128:icon-128.png" "180:apple-touch-icon.png" "32:favicon-32.png"; do
    IFS=: read -r size name <<< "$spec"
    out="$ROOT/public/$name"
    if [ "$FORCE" -eq 1 ] || [ ! -f "$out" ]; then
      echo "$name"
      ffmpeg -y -hide_banner -loglevel error -i "$ICON" -vf "scale=${size}:${size}" "$out"
    fi
  done
fi

# Check mode
if [ "$CHECK" -eq 1 ]; then
  echo "Checking asset budgets..."
  fail=0
  for f in scrub-portrait.mp4; do
    s=$(sz "$MEDIA/$f"); echo "  $f: $s bytes (max 3145728)"; [ "$s" -le 3145728 ] || fail=1
  done
  for f in "$ASSETS"/*.png; do
    s=$(sz "$f"); echo "  $(basename "$f"): $s bytes (max 800000)"; [ "$s" -le 800000 ] || fail=1
  done
  for f in "$ASSETS"/how-to/*.png; do
    [ -f "$f" ] || continue
    s=$(sz "$f"); echo "  how-to/$(basename "$f"): $s bytes (max 1200000)"; [ "$s" -le 1200000 ] || fail=1
  done
  if [ -f "$MEDIA/sync.gif" ]; then
    s=$(sz "$MEDIA/sync.gif"); echo "  sync.gif: $s bytes (max 512000)"; [ "$s" -le 512000 ] || fail=1
  fi
  if [ -f "$ROOT/public/og.png" ]; then
    dims=$(ffprobe -v error -select_streams v:0 -show_entries stream=width,height -of csv=p=0 "$ROOT/public/og.png")
    echo "  og.png: $dims (expect 1200,630)"
    [ "$dims" = "1200,630" ] || fail=1
  fi
  total=$(ffprobe -v error -count_frames -select_streams v:0 -show_entries stream=nb_read_frames -of csv=p=0 "$MEDIA/scrub-portrait.mp4")
  keys=$(ffprobe -v error -count_frames -select_streams v:0 -show_entries stream=nb_read_frames -of csv=p=0 -skip_frame nokey "$MEDIA/scrub-portrait.mp4")
  echo "  scrub-portrait frames: $total, keyframes: $keys"; [ "$total" = "$keys" ] || fail=1
  dur=$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$MEDIA/scrub-portrait.mp4")
  echo "  scrub-portrait duration: $dur"
  exit $fail
fi

echo "Done."