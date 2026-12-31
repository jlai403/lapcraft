#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TOOLS="$ROOT/tools/demo"
WORK="$TOOLS/.build"
BEATS="$TOOLS/beats-desktop"
PROFILE="$WORK/desktop-profile"
BINARY="$ROOT/desktop/target/debug/lapcraft"
TELEMETRY="$TOOLS/telemetry.sh"
APP_TITLE="LapCraft Preview"
CHANNEL_DIR="lapcraft-preview"

BEAT="all"
DRY_RUN=0
FFMPEG="${FFMPEG:-}"
FFPROBE="${FFPROBE:-}"
DISPLAY_NUM=""
XVFB_PID=""
APP_PID=""
CAPTURE_PID=""
TELEMETRY_PID=""
WID=""
WIN_X=0
WIN_Y=0
WIN_W=0
WIN_H=0

log() { printf '%s\n' "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }
pause() { log "wait ${1}s"; (( DRY_RUN )) || sleep "$1"; }

find_ffmpeg() {
  local candidate
  for candidate in "$FFMPEG" /usr/bin/ffmpeg "$(type -P ffmpeg 2>/dev/null || true)"; do
    [[ -n "$candidate" && -x "$candidate" ]] || continue
    if "$candidate" -hide_banner -devices 2>/dev/null | grep -q x11grab; then
      printf '%s' "$candidate"
      return 0
    fi
  done
  return 1
}

cleanup() {
  if [[ -n "$CAPTURE_PID" ]]; then
    kill -INT "$CAPTURE_PID" 2>/dev/null || true
    wait "$CAPTURE_PID" 2>/dev/null || true
    CAPTURE_PID=""
  fi
  if [[ -n "$TELEMETRY_PID" ]]; then
    kill -TERM "$TELEMETRY_PID" 2>/dev/null || true
    wait "$TELEMETRY_PID" 2>/dev/null || true
    TELEMETRY_PID=""
  fi
  if [[ -n "$APP_PID" ]]; then
    kill -TERM "$APP_PID" 2>/dev/null || true
    wait "$APP_PID" 2>/dev/null || true
    APP_PID=""
  fi
  if [[ -n "$XVFB_PID" ]]; then
    kill -TERM "$XVFB_PID" 2>/dev/null || true
    wait "$XVFB_PID" 2>/dev/null || true
    XVFB_PID=""
  fi
}

write_settings() {
  mkdir -p "$PROFILE/config/$CHANNEL_DIR"
  cat > "$PROFILE/config/$CHANNEL_DIR/settings.json" <<'JSON'
{
  "version": 1,
  "ps5_ip": "127.0.0.1",
  "first_run_complete": true,
  "onboarding_complete": true,
  "analytics_prompt_shown": true,
  "seed_version": 1
}
JSON
}

start_xvfb() {
  if (( DRY_RUN )); then
    DISPLAY_NUM=99
    log "DRY start Xvfb :99"
    return
  fi
  local n
  for n in $(seq 90 120); do
    if [[ ! -e "/tmp/.X11-unix/X$n" ]]; then
      DISPLAY_NUM="$n"
      break
    fi
  done
  [[ -n "$DISPLAY_NUM" ]] || die "no free X display"
  Xvfb ":$DISPLAY_NUM" -screen 0 1600x1000x24 -nolisten tcp >"$WORK/xvfb.log" 2>&1 &
  XVFB_PID=$!
  sleep 0.6
  kill -0 "$XVFB_PID" 2>/dev/null || die "Xvfb failed to start"
}

launch_app() {
  if (( DRY_RUN )); then
    log "DRY launch desktop app on :$DISPLAY_NUM"
    return
  fi
  local icd="${VK_ICD_FILENAMES:-/usr/share/vulkan/icd.d/lvp_icd.json}"
  if [[ -f "$icd" ]]; then
    env DISPLAY=":$DISPLAY_NUM" \
      XDG_DATA_HOME="$PROFILE/data" \
      XDG_CONFIG_HOME="$PROFILE/config" \
      XDG_CACHE_HOME="$PROFILE/cache" \
      VK_ICD_FILENAMES="$icd" \
      "$BINARY" >"$WORK/desktop-app.log" 2>&1 &
  else
    env DISPLAY=":$DISPLAY_NUM" \
      XDG_DATA_HOME="$PROFILE/data" \
      XDG_CONFIG_HOME="$PROFILE/config" \
      XDG_CACHE_HOME="$PROFILE/cache" \
      "$BINARY" >"$WORK/desktop-app.log" 2>&1 &
  fi
  APP_PID=$!
}

wait_for_window() {
  if (( DRY_RUN )); then
    WID=1; WIN_X=162; WIN_Y=90; WIN_W=1280; WIN_H=820
    return
  fi
  local deadline=$((SECONDS + 60)) geometry
  while (( SECONDS < deadline )); do
    kill -0 "$APP_PID" 2>/dev/null || die "desktop app exited during startup"
    WID="$(DISPLAY=":$DISPLAY_NUM" xdotool search --onlyvisible --name "$APP_TITLE" 2>/dev/null | head -n1 || true)"
    if [[ -n "$WID" ]]; then
      geometry="$(DISPLAY=":$DISPLAY_NUM" xdotool getwindowgeometry --shell "$WID")"
      WIN_X="$(printf '%s\n' "$geometry" | awk -F= '/^X=/{print $2}')"
      WIN_Y="$(printf '%s\n' "$geometry" | awk -F= '/^Y=/{print $2}')"
      WIN_W="$(printf '%s\n' "$geometry" | awk -F= '/^WIDTH=/{print $2}')"
      WIN_H="$(printf '%s\n' "$geometry" | awk -F= '/^HEIGHT=/{print $2}')"
      sleep 1.0
      return
    fi
    sleep 0.5
  done
  die "desktop window did not appear"
}

stop_app() {
  if [[ -n "$APP_PID" ]]; then
    kill -TERM "$APP_PID" 2>/dev/null || true
    wait "$APP_PID" 2>/dev/null || true
    APP_PID=""
  fi
  WID=""
}

prepare_profile() {
  mkdir -p "$WORK" "$BEATS"
  if (( DRY_RUN )); then
    log "DRY prepare desktop profile"
    return
  fi
  if [[ ! -d "$PROFILE/data/$CHANNEL_DIR/laps" ]] || [[ -z "$(ls -A "$PROFILE/data/$CHANNEL_DIR/laps" 2>/dev/null)" ]]; then
    log "seeding desktop profile"
    rm -rf "$PROFILE"
    mkdir -p "$PROFILE/data" "$PROFILE/config" "$PROFILE/cache"
    launch_app
    local deadline=$((SECONDS + 90)) count=0
    while (( SECONDS < deadline )); do
      kill -0 "$APP_PID" 2>/dev/null || die "desktop app exited while seeding"
      if [[ -d "$PROFILE/data/$CHANNEL_DIR/laps" ]]; then
        count="$(find "$PROFILE/data/$CHANNEL_DIR/laps" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | wc -l)"
        if (( count >= 2 )) && [[ -f "$PROFILE/config/$CHANNEL_DIR/settings.json" ]]; then break; fi
      fi
      sleep 0.5
    done
    (( count >= 2 )) || die "desktop seed laps were not imported"
    stop_app
  fi
  write_settings
}

start_app() {
  write_settings
  launch_app
  wait_for_window
}

restart_app() {
  stop_app
  start_app
  pause 1.0
}

clear_emulator_redir() {
  local adb
  adb="$(type -P adb 2>/dev/null || true)"
  [[ -z "$adb" && -x /opt/android-sdk/platform-tools/adb ]] && adb=/opt/android-sdk/platform-tools/adb
  [[ -n "$adb" && -x "$adb" ]] || return 0
  local serial
  for serial in $("$adb" devices 2>/dev/null | awk '/^emulator-[0-9]+[[:space:]]+device/ {print $1}'); do
    "$adb" -s "$serial" emu redir del udp:33740 >/dev/null 2>&1 || true
  done
}

start_telemetry() {
  if (( DRY_RUN )); then
    log "DRY start GT7 telemetry emulator on 127.0.0.1"
    return
  fi
  "$TELEMETRY" build >/dev/null
  "$TELEMETRY" --host 127.0.0.1 >"$WORK/desktop-telemetry.log" 2>&1 &
  TELEMETRY_PID=$!
  sleep 0.4
  kill -0 "$TELEMETRY_PID" 2>/dev/null || die "GT7 telemetry emulator exited during startup"
}

click_rel() {
  local x="$1" y="$2"
  if (( DRY_RUN )); then
    printf 'DRY click window %s %s\n' "$x" "$y"
    return
  fi
  DISPLAY=":$DISPLAY_NUM" xdotool mousemove $((WIN_X + x)) $((WIN_Y + y)) click 1
}

key() {
  if (( DRY_RUN )); then
    printf 'DRY key %s\n' "$1"
    return
  fi
  DISPLAY=":$DISPLAY_NUM" xdotool key --clearmodifiers "$1"
}

drag_rel() {
  local x1="$1" y1="$2" x2="$3" y2="$4" steps=18 i x y
  if (( DRY_RUN )); then
    printf 'DRY drag window %s %s to %s %s\n' "$x1" "$y1" "$x2" "$y2"
    return
  fi
  DISPLAY=":$DISPLAY_NUM" xdotool mousemove $((WIN_X + x1)) $((WIN_Y + y1)) mousedown 1
  for ((i = 1; i <= steps; i++)); do
    x=$((x1 + (x2 - x1) * i / steps))
    y=$((y1 + (y2 - y1) * i / steps))
    DISPLAY=":$DISPLAY_NUM" xdotool mousemove $((WIN_X + x)) $((WIN_Y + y))
    sleep 0.03
  done
  DISPLAY=":$DISPLAY_NUM" xdotool mouseup 1
}

record_start() {
  local name="$1" file="$BEATS/$1.mkv"
  log "recording $file"
  if (( DRY_RUN )); then
    printf 'DRY %s -f x11grab -draw_mouse 0 -framerate 60 -video_size 1280x820 -i :%s+162,90 -c:v libx264 -preset veryfast -crf 16 -pix_fmt yuv420p -an %s\n' \
      "${FFMPEG:-ffmpeg}" "$DISPLAY_NUM" "$file"
    pause 0.6
    return
  fi
  "$FFMPEG" -y -loglevel error -f x11grab -draw_mouse 0 -framerate 60 \
    -video_size "${WIN_W}x${WIN_H}" -i ":$DISPLAY_NUM+${WIN_X},${WIN_Y}" \
    -c:v libx264 -preset veryfast -crf 16 -pix_fmt yuv420p -an "$file" \
    >"$WORK/ffmpeg-desktop-$name.log" 2>&1 &
  CAPTURE_PID=$!
  sleep 0.6
  kill -0 "$CAPTURE_PID" 2>/dev/null || { cat "$WORK/ffmpeg-desktop-$name.log" >&2; die "ffmpeg exited during startup"; }
}

record_stop() {
  if (( DRY_RUN )); then
    log "stop recording"
    return
  fi
  kill -INT "$CAPTURE_PID" 2>/dev/null || true
  wait "$CAPTURE_PID" 2>/dev/null || true
  CAPTURE_PID=""
  log "recording closed"
}

open_primary() {
  restart_app
  click_rel 438 260
  pause 2.5
}

beat_01() {
  restart_app
  click_rel 74 127
  pause 0.8
  click_rel 1063 138
  pause 2.0
  record_start 01
  pause 7.0
  record_stop
}

beat_02() {
  open_primary
  click_rel 1258 651
  click_rel 1258 651
  pause 0.5
  record_start 02
  click_rel 752 790
  pause 5.0
  record_stop
}

beat_03() {
  open_primary
  drag_rel 900 710 430 710
  pause 1.0
  record_start 03
  drag_rel 600 710 750 710
  pause 0.7
  drag_rel 450 710 600 710
  pause 4.0
  record_stop
}

beat_04() {
  open_primary
  click_rel 425 177
  pause 1.2
  click_rel 438 223
  pause 0.4
  click_rel 1077 55
  pause 3.0
  click_rel 381 790
  pause 0.5
  record_start 04
  click_rel 335 790
  pause 9.5
  record_stop
}

take_health() {
  local file="$1"
  if (( DRY_RUN )); then return 0; fi
  [[ -f "$file" ]] || { log "take missing: $file"; return 1; }
  local frames maxgap
  frames="$("$FFPROBE" -v error -select_streams v:0 -count_frames -show_entries stream=nb_read_frames -of csv=p=0 "$file" 2>/dev/null || echo 0)"
  if (( frames < 30 )); then
    log "take unhealthy: only $frames frames in $file"
    return 1
  fi
  maxgap="$("$FFPROBE" -v error -select_streams v:0 -show_entries frame=pts_time -of csv=p=0 "$file" 2>/dev/null | awk 'NR>1{g=$1-p; if(g>max) max=g} {p=$1} END{printf "%.3f", max+0}')"
  if awk "BEGIN{exit !($maxgap > 0.5)}"; then
    log "take unhealthy: max frame gap ${maxgap}s in $file"
    return 1
  fi
  return 0
}

usage() {
  log "usage: capture-desktop.sh [--beat 01|02|03|04|all] [--dry-run]"
}

while (( $# > 0 )); do
  case "$1" in
    --beat) BEAT="${2:-}"; shift 2 ;;
    --dry-run) DRY_RUN=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown option $1" ;;
  esac
done

if [[ "$BEAT" == all ]]; then BEAT="01 02 03 04"; fi
if (( ! DRY_RUN )); then
  FFMPEG="$(find_ffmpeg)" || die "need an ffmpeg with x11grab, for example the system package ffmpeg"
  FFMPEG="$(printf '%s' "$FFMPEG")"
  FFPROBE="$(dirname "$FFMPEG")/ffprobe"
  [[ -x "$FFPROBE" ]] || FFPROBE="$(type -P ffprobe || true)"
  [[ -n "$FFPROBE" && -x "$FFPROBE" ]] || die "ffprobe is not available"
  [[ -x "$BINARY" ]] || die "missing $BINARY, build with: cd desktop && cargo build -p lapcraft"
  command -v Xvfb >/dev/null || die "Xvfb is not on PATH"
  command -v xdotool >/dev/null || die "xdotool is not on PATH"
  [[ -x "$TELEMETRY" ]] || die "missing $TELEMETRY"
fi

trap cleanup EXIT
mkdir -p "$WORK" "$BEATS"
clear_emulator_redir
start_xvfb
prepare_profile
start_app
if [[ " $BEAT " == *" 01 "* ]]; then
  start_telemetry
fi

for beat in $BEAT; do
  [[ "$beat" == 01 || "$beat" == 02 || "$beat" == 03 || "$beat" == 04 ]] || die "unknown beat $beat"
  for attempt in 1 2 3; do
    log "beat $beat (attempt $attempt)"
    "beat_$beat"
    if take_health "$BEATS/$beat.mkv"; then break; fi
    log "retrying beat $beat after unhealthy take"
  done
done
