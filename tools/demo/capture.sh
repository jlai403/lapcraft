#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TOOLS="$ROOT/tools/demo"
BEATS="$TOOLS/beats"
STILLS="$TOOLS/stills"
PY="$TOOLS/demo.py"

BEAT=""
DRY_RUN=0
STILLS_ONLY=0
STILLS_KIND="all"
VIDEO=0
TOUCHES_REQUESTED=""
LAP="1:36.131"
LAP_SET=0
STATUS_POLICY=""
REFERENCE="1:34.208"
ADB_SERIAL=""
CONNECT=""

log() { printf '%s\n' "$*"; }
die() {
  # Leave a red icon on the phone for a moment so a failed run is visible there too.
  if (( ! DRY_RUN )) && [[ -n "${ADB:-}" && -x "${ADB:-}" ]]; then
    adb shell settings put global lapcraft_capture_phase failed >/dev/null 2>&1 || true
    sleep 1.5
    adb shell settings put global lapcraft_capture_phase off >/dev/null 2>&1 || true
  fi
  printf 'error: %s\n' "$*" >&2
  exit 1
}

adb() {
  local binary="${ADB:-adb}"
  if [[ -n "$ADB_SERIAL" ]]; then
    command "$binary" -s "$ADB_SERIAL" "$@"
  else
    command "$binary" "$@"
  fi
}

run() {
  if (( DRY_RUN )); then
    printf 'DRY'
    printf ' %q' "$@"
    printf '\n'
    return
  fi
  "$@"
}

ui() { run python3 "$PY" "$@"; }
pause() { log "wait ${1}s"; (( DRY_RUN )) || sleep "$1"; }
tap() { ui tap "$1" "${@:2}"; }
tap_row() { ui tap "$1" --row "${@:2}"; }

time_pattern() { printf '^%s$' "$(printf '%s' "$1" | sed 's/\./\\./g')"; }
wait_ui() { ui wait "$1" "${@:2}"; }
swipe() { ui swipe "$1" --dx "$2" --duration "$3"; }

chrome_visible() {
  # Focus is a 0.25 s dumpsys read; a dump is 2.4 s. Check the cheap one first.
  local pkg
  pkg="$(python3 "$PY" focus 2>/dev/null || true)"
  [[ "$pkg" == "${APP_PKG:-io.github.jlai403.lapcraft}" ]] || return 1
  python3 "$PY" wait "^Record$" --min-y 2000 --timeout 1 >/dev/null 2>&1 ||
    python3 "$PY" wait "^All$" --timeout 1 >/dev/null 2>&1
}

require_screen() {
  local pattern="$1"
  if (( DRY_RUN )); then
    printf 'DRY require %s on screen\n' "$pattern"
    return 0
  fi
  python3 "$PY" wait "$pattern" --timeout 3 >/dev/null 2>&1 ||
    die "expected $pattern on screen, refusing to tap blind"
}

ensure_chrome() {
  if (( DRY_RUN )); then
    printf 'DRY ensure app in foreground\n'
    return
  fi
  if chrome_visible; then return; fi
  local attempt
  for attempt in 1 2 3; do
    run adb shell input keyevent 4
    sleep 0.5
    if chrome_visible; then return; fi
  done
  run adb shell am start -n ${APP_PKG:-io.github.jlai403.lapcraft}/io.github.jlai403.lapcraft.app.MainActivity
  sleep 1.0
  if chrome_visible; then return; fi
  die "Lapcraft is not in the foreground"
}

set_touches() {
  local touch_value=0
  [[ "$TOUCHES" == on ]] && touch_value=1
  run adb shell settings put system show_touches "$touch_value"
}

snapshot_device() {
  # A dry run must not touch the phone, so skip the snapshot entirely.
  if (( DRY_RUN )); then
    DEVICE_SNAPSHOT_FILE=""
    return 0
  fi
  DEVICE_SNAPSHOT_FILE="${DEVICE_SNAPSHOT_FILE:-$(mktemp -t capture-device.XXXXXX)}"
  {
    printf 'show_touches=%s\n' "$(adb shell settings get system show_touches 2>/dev/null | tr -d '\r' | tr -d ' ' || true)"
    printf 'pointer_location=%s\n' "$(adb shell settings get system pointer_location 2>/dev/null | tr -d '\r' | tr -d ' ' || true)"
    printf 'stay_awake=%s\n' "$(adb shell settings get global stay_awake 2>/dev/null | tr -d '\r' | tr -d ' ' || true)"
    printf 'screen_off_timeout=%s\n' "$(adb shell settings get system screen_off_timeout 2>/dev/null | tr -d '\r' | tr -d ' ' || true)"
    printf 'accelerometer_rotation=%s\n' "$(adb shell settings get system accelerometer_rotation 2>/dev/null | tr -d '\r' | tr -d ' ' || true)"
    printf 'user_rotation=%s\n' "$(adb shell settings get system user_rotation 2>/dev/null | tr -d '\r' | tr -d ' ' || true)"
    printf 'zen_mode=%s\n' "$(adb shell settings get global zen_mode 2>/dev/null | tr -d '\r' | tr -d ' ' || true)"
    printf 'policy_control=%s\n' "$(adb shell settings get global policy_control 2>/dev/null | tr -d '\r' | tr -d ' ' || true)"
  } > "$DEVICE_SNAPSHOT_FILE"
  true
}

restore_device() {
  [[ -n "${DEVICE_SNAPSHOT_FILE:-}" && -f "$DEVICE_SNAPSHOT_FILE" ]] || return 0
  while IFS='=' read -r key value; do
    [[ -z "$key" ]] && continue
    case "$key" in
      show_touches) adb shell settings put system show_touches "${value:-0}" >/dev/null 2>&1 || true ;;
      pointer_location) adb shell settings put system pointer_location "${value:-0}" >/dev/null 2>&1 || true ;;
      stay_awake) adb shell settings put global stay_awake "${value:-0}" >/dev/null 2>&1 || true ;;
      screen_off_timeout) adb shell settings put system screen_off_timeout "${value:-30000}" >/dev/null 2>&1 || true ;;
      accelerometer_rotation) adb shell settings put system accelerometer_rotation "${value:-1}" >/dev/null 2>&1 || true ;;
      user_rotation) adb shell settings put system user_rotation "${value:-0}" >/dev/null 2>&1 || true ;;
      zen_mode) adb shell settings put global zen_mode "${value:-0}" >/dev/null 2>&1 || true ;;
      policy_control)
        if [[ -z "${value:-}" || "$value" == "null" ]]; then
          adb shell settings delete global policy_control >/dev/null 2>&1 || true
        else
          adb shell settings put global policy_control "$value" >/dev/null 2>&1 || true
        fi
        ;;
    esac
  done < "$DEVICE_SNAPSHOT_FILE"
  rm -f "$DEVICE_SNAPSHOT_FILE"
}

cleanup() {
  # A sync take is stopped by hand, so a failure can exit with scrcpy still running.
  if [[ -n "${CAPTURE_PID:-}" ]]; then
    kill -TERM "$CAPTURE_PID" 2>/dev/null || true
    wait "$CAPTURE_PID" 2>/dev/null || true
    CAPTURE_PID=""
  fi
  if [[ -n "${STATUS_POLICY:-}" ]]; then
    restore_status_bar "$STATUS_POLICY"
    STATUS_POLICY=""
  fi
  if (( ! DRY_RUN )) && [[ -n "${ADB:-}" && -x "${ADB:-}" ]]; then
    adb shell settings put global lapcraft_capture_phase off >/dev/null 2>&1 || true
  fi
  restore_device
}

preflight() {
  if [[ -z "${ADB:-}" ]]; then
    # type -P, not command -v: this script defines its own adb() wrapper, so command -v
    # reports that function even when no adb binary is installed.
    ADB="$(type -P adb || true)"
    [[ -z "$ADB" && -x /opt/android-sdk/platform-tools/adb ]] && ADB=/opt/android-sdk/platform-tools/adb
    [[ -n "$ADB" ]] && export ADB
  fi
  if (( ! DRY_RUN )) && [[ ! -x "${ADB:-}" ]]; then
    die "adb is not on PATH or in ADB"
  fi
  if [[ -n "${CONNECT:-}" ]]; then
    run adb connect "$CONNECT"
    [[ -z "${ADB_SERIAL:-}" ]] && export ADB_SERIAL="$CONNECT"
  fi
  if (( ! DRY_RUN )) && [[ -z "${ADB_SERIAL:-}" ]]; then
    # One phone answering mDNS is unambiguous; more than one needs --serial. The
    # instance name alone is not a serial; adb wants instance + service type.
    local mdns
    mdns="$(adb mdns services 2>/dev/null | awk '/_adb-tls-connect/ {printf "%s._adb-tls-connect._tcp\n", $1}')"
    if [[ -n "$mdns" ]] && [[ "$(printf '%s\n' "$mdns" | wc -l)" -eq 1 ]]; then
      ADB_SERIAL="$mdns"
      export ADB_SERIAL
      log "serial $ADB_SERIAL, the only phone in adb mdns services"
    fi
  fi
  export SDL_VIDEODRIVER=dummy
  snapshot_device
  trap cleanup EXIT
  run adb shell input keyevent 224
  run adb shell wm dismiss-keyguard
  run adb shell am start -n ${APP_PKG:-io.github.jlai403.lapcraft}/io.github.jlai403.lapcraft.app.MainActivity
  ensure_chrome
  run adb shell settings put system pointer_location 0
  run adb shell settings put global stay_awake 1
  run adb shell settings put system screen_off_timeout 600000
  run adb shell cmd notification set_dnd on || true
  run mkdir -p "$BEATS" "$STILLS"
}

beat_limit() {
  case "$1" in
    02|03|04) echo 14 ;;
    *) echo 12 ;;
  esac
}

record_start() {
  local file="$BEATS/$1.mkv" limit
  limit="$(beat_limit "$1")"
  log "recording $file for ${limit}s"
  if (( DRY_RUN )); then
    printf 'DRY scrcpy --no-window --record=%q --no-audio --max-fps=60 --video-bit-rate=80M --time-limit=%s\n' "$file" "$limit"
    pause 0.6
    return
  fi
  local logfile="$BEATS/scrcpy.log"
  if [[ -n "$ADB_SERIAL" ]]; then
    scrcpy --no-window --serial "$ADB_SERIAL" --record="$file" --no-audio --max-fps=60 --video-bit-rate=80M --time-limit="$limit" >"$logfile" 2>&1 &
  else
    scrcpy --no-window --record="$file" --no-audio --max-fps=60 --video-bit-rate=80M --time-limit="$limit" >"$logfile" 2>&1 &
  fi
  CAPTURE_PID=$!
  sleep 1.2
  if ! kill -0 "$CAPTURE_PID" 2>/dev/null; then
    cat "$logfile" >&2
    die "scrcpy exited during startup"
  fi
}

record_sync_start() {
  local file="$BEATS/sync.mkv" logfile="$BEATS/scrcpy-sync.log"
  log "recording $file"
  if (( DRY_RUN )); then
    printf 'DRY scrcpy --no-window --record=%q --no-audio --max-fps=30 --video-bit-rate=30M --time-limit=180\n' "$file"
    return
  fi
  local args=(--no-window --record="$file" --no-audio --max-fps=30 --video-bit-rate=30M --time-limit=180)
  [[ -n "$ADB_SERIAL" ]] && args+=(--serial "$ADB_SERIAL")
  scrcpy "${args[@]}" >"$logfile" 2>&1 &
  CAPTURE_PID=$!
  sleep 1.5
  if ! kill -0 "$CAPTURE_PID" 2>/dev/null; then
    cat "$logfile" >&2
    die "scrcpy exited during startup"
  fi
}

record_stop_now() {
  if (( DRY_RUN )); then
    log "stop recording"
    return
  fi
  kill -TERM "$CAPTURE_PID" 2>/dev/null || true
  wait "$CAPTURE_PID" 2>/dev/null || true
  CAPTURE_PID=""
  log "recording closed"
}

record_stop() {
  if (( DRY_RUN )); then
    log "stop recording"
    return
  fi
  local waited=0
  while kill -0 "$CAPTURE_PID" 2>/dev/null && (( waited < 20 )); do
    sleep 1
    waited=$((waited + 1))
  done
  if kill -0 "$CAPTURE_PID" 2>/dev/null; then
    kill -TERM "$CAPTURE_PID" 2>/dev/null || true
    sleep 1
    kill -KILL "$CAPTURE_PID" 2>/dev/null || true
  fi
  wait "$CAPTURE_PID" 2>/dev/null || true
  CAPTURE_PID=""
  log "recording closed"
}

default_touches() {
  case "$1" in
    04) echo on ;;
    *) echo off ;;
  esac
}

ensure_library() {
  if (( DRY_RUN )); then
    printf 'DRY ensure Library\n'
    return
  fi
  if python3 "$PY" wait "^All$" --timeout 1 >/dev/null 2>&1; then return; fi
  local attempt
  for attempt in 1 2 3 4; do
    run adb shell input keyevent 4
    sleep 0.4
    if python3 "$PY" wait "^All$" --timeout 1 >/dev/null 2>&1; then return; fi
  done
  die "could not reach Library"
}

scroll_to() {
  local pattern="$1" y1="${2:-1900}" y2="${3:-600}" attempt
  if (( DRY_RUN )); then
    printf 'DRY scroll to %s\n' "$pattern"
    return
  fi
  local size w h rotation
  size="$(adb shell wm size | sed 's/.*: //')"
  w="${size%x*}"
  h="${size#*x}"
  rotation="$(adb shell settings get system user_rotation | tr -dc '0-9')"
  rotation="${rotation:-0}"
  local cx
  if [[ "$rotation" == 1 || "$rotation" == 3 ]]; then
    y1=$(( h * 80 / 100 ))
    y2=$(( h * 25 / 100 ))
    cx=$(( h / 2 ))
  else
    cx=$(( w / 2 ))
  fi
  for attempt in 1 2 3 4 5 6; do
    if python3 "$PY" wait "$pattern" --timeout 1 >/dev/null 2>&1; then return; fi
    log "scroll $attempt for $pattern"
    run adb shell input swipe "$cx" "$y1" "$cx" "$y2" 500
    sleep 0.5
  done
  die "could not find $pattern after scrolling"
}

ensure_player() {
  if (( DRY_RUN )); then
    printf 'DRY ensure player on %s\n' "$LAP"
    return
  fi
  local pattern
  pattern="$(time_pattern "$LAP")"
  if python3 "$PY" wait "$pattern" --timeout 1 >/dev/null 2>&1 &&
     python3 "$PY" wait "Frame ruler" --timeout 1 >/dev/null 2>&1; then return; fi
  ensure_library
  scroll_to "$pattern"
  tap_row "$pattern"
  wait_ui "Frame ruler"
  log "primary lap $LAP is open"
}

tap_if_present() {
  local pattern="$1"
  if (( DRY_RUN )); then
    printf 'DRY tap if present %s\n' "$pattern"
    return 0
  fi
  if python3 "$PY" wait "$pattern" --timeout 1 >/dev/null 2>&1; then
    python3 "$PY" tap "$pattern"
    return 0
  fi
  return 1
}

control_xy() {
  if (( DRY_RUN )); then
    printf '540 2306'
    return
  fi
  python3 "$PY" coords "$1" "${@:2}"
}

tap_xy() {
  run adb shell input tap $1 $2
}

screen_hash() {
  adb exec-out screencap -p | md5sum | cut -d' ' -f1
}

# Playback is confirmed by the picture changing, not by the play/pause label:
# uiautomator dumps lag behind a tap and a stale label looks like a failed start,
# which is what made the script tap Play a second time and pause the replay.
screen_moving() {
  local first second
  first="$(screen_hash)"
  sleep 0.6
  second="$(screen_hash)"
  [[ "$first" != "$second" ]]
}

ensure_playing() {
  local attempt
  for attempt in 1 2 3; do
    if (( DRY_RUN )); then
      printf 'DRY ensure playing\n'
      return
    fi
    if screen_moving; then return; fi
    log "playback still, tapping play (attempt $attempt)"
    tap_if_present "^Play$" || log "no play control found"
    sleep 0.4
  done
  die "playback did not start"
}

restart_app() {
  if (( DRY_RUN )); then
    printf 'DRY restart app\n'
    return
  fi
  run adb shell am force-stop ${APP_PKG:-io.github.jlai403.lapcraft}
  sleep 0.6
  run adb shell am start -n ${APP_PKG:-io.github.jlai403.lapcraft}/io.github.jlai403.lapcraft.app.MainActivity
  sleep 2.0
  ensure_chrome
}

set_rotation() {
  local target="$1"
  if (( DRY_RUN )); then
    printf 'DRY rotate to %s\n' "$target"
    return
  fi
  run adb shell settings put system accelerometer_rotation 0
  run adb shell settings put system user_rotation "$target"
  sleep 1.5
}

set_speed() {
  local target="$1" attempt
  if (( DRY_RUN )); then
    printf 'DRY set speed %s\n' "$target"
    return
  fi
  for attempt in 1 2 3 4 5 6; do
    if python3 "$PY" wait "^$target$" --timeout 1 >/dev/null 2>&1; then return; fi
    tap "^\\+$"
    sleep 0.4
  done
  die "could not set playback speed to $target"
}

ensure_streaming() {
  if (( DRY_RUN )); then
    printf 'DRY ensure streaming\n'
    return
  fi
  if python3 "$PY" wait "^Streaming$" --timeout 1 >/dev/null 2>&1; then return; fi
  tap_if_present "^(Connect|Disconnect)$" || true
  if python3 "$PY" wait "^Streaming$" --timeout 8 >/dev/null 2>&1; then return; fi
  die "GT7 is not sending telemetry: start a race or time trial on the PS5, then rerun --beat 01"
}

beat_01() {
  if (( ! DRY_RUN )); then
    set_rotation 0
    tap "^Record$" --min-y 2000
    wait_ui "packets/s" --timeout 10
    ensure_streaming
  fi
  record_start 01
  pause 1.2
  tap "^Record$" --min-y 2000
  if (( ! DRY_RUN )); then wait_ui "^Streaming$" --timeout 20; fi
  pause 2.0
  tap "^Library$" --min-y 2000
  if (( ! DRY_RUN )); then wait_ui "^All$" --timeout 5; fi
  pause 2.0
  record_stop
}

beat_02() {
  restart_app
  set_rotation 0
  ensure_player
  set_speed "2×"
  require_screen "Frame ruler"
  local play_xy
  play_xy="$(control_xy "^Play$")"
  record_start 02
  tap_xy $play_xy
  ensure_playing
  pause 4.0
  tap_xy $play_xy
  pause 0.3
  swipe "Frame ruler" -900 700 --repeat 2 --gap 600
  pause 2.0
  record_stop
}

beat_03() {
  restart_app
  set_rotation 0
  ensure_player
  set_speed "1×"
  require_screen "Frame ruler"
  local play_xy
  play_xy="$(control_xy "^Play$")"
  tap_xy $play_xy
  ensure_playing
  pause 2.0
  tap_xy $play_xy
  pause 0.5
  local before after
  before="$(screen_hash)"
  record_start 03
  ui swipe "Frame ruler" --dx -900 --duration 700 --repeat 2 --gap 600
  after="$(screen_hash)"
  [[ "$before" != "$after" ]] || die "ruler did not move in beat 03"
  pause 2.0
  record_stop
}

beat_04() {
  restart_app
  ensure_player
  tap "^Compare$"
  wait_ui "Compare with"
  # Compare is landscape-only: on a portrait-locked display the screen is
  # letterboxed into a scaled window and every tap lands somewhere else.
  set_rotation 1
  tap_row "$(time_pattern "$REFERENCE")"
  log "reference lap $REFERENCE selected"
  wait_ui "^Video$"
  pause 2.0
  local play_xy brake_xy telemetry_xy video_xy
  play_xy="$(control_xy "^Play$")"
  brake_xy="$(control_xy "Next brake point")"
  telemetry_xy="$(control_xy "^Telemetry$")"
  video_xy="$(control_xy "^Video$")"
  # Lay out the map and charts once before the take: on a cold switch they take
  # about two seconds to compose, which would land on the wrong frame.
  tap_xy $telemetry_xy
  pause 2.0
  tap_xy $video_xy
  pause 1.0
  require_screen "^Video$"
  record_start 04
  tap_xy $brake_xy
  pause 0.5
  tap_xy $play_xy
  ensure_playing
  pause 2.5
  tap_xy $telemetry_xy
  pause 2.0
  record_stop
  set_rotation 0
}

take_health() {
  local file="$1"
  if (( DRY_RUN )); then return 0; fi
  [[ -f "$file" ]] || { log "take missing: $file"; return 1; }
  local frames maxgap
  frames=$(ffprobe -v error -select_streams v:0 -count_frames -show_entries stream=nb_read_frames -of csv=p=0 "$file" 2>/dev/null || echo 0)
  if (( frames < 30 )); then
    log "take unhealthy: only $frames frames in $file"
    return 1
  fi
  maxgap=$(ffprobe -v error -select_streams v:0 -show_entries frame=pts_time -of csv=p=0 "$file" 2>/dev/null | awk 'NR>1{g=$1-p; if(g>max) max=g} {p=$1} END{printf "%.3f", max+0}')
  if awk "BEGIN{exit !($maxgap > 0.5)}"; then
    log "take unhealthy: max frame gap ${maxgap}s in $file"
    return 1
  fi
  return 0
}

capture_stills_marketing() {
  # Capture the five marketing stills in a separate pass (no recording competing).
  mkdir -p "$STILLS"
  # 01: Record screen while streaming (best-effort)
  set_rotation 0
  tap "^Record$" --min-y 2000
  if wait_ui "packets/s" --timeout 10 2>/dev/null; then
    ensure_streaming 2>/dev/null || true
    pause 2.0
    run python3 "$PY" screenshot "$STILLS/capture.png" || true
  fi
  # 02: lap player + charts
  restart_app
  set_rotation 0
  ensure_player
  set_speed "2×"
  local play_xy
  play_xy="$(control_xy "^Play$")"
  tap_xy $play_xy
  ensure_playing
  pause 1.5
  run python3 "$PY" screenshot "$STILLS/lap-player.png"
  tap_xy $play_xy
  pause 0.3
  swipe "Frame ruler" -900 700 --repeat 2 --gap 600
  pause 2.0
  run python3 "$PY" screenshot "$STILLS/charts.png"
  # 04: compare video + telemetry
  restart_app
  ensure_player
  tap "^Compare$"
  wait_ui "Compare with"
  set_rotation 1
  tap_row "$(time_pattern "$REFERENCE")"
  wait_ui "^Video$"
  pause 2.0
  local brake_xy telemetry_xy video_xy
  brake_xy="$(control_xy "Next brake point")"
  telemetry_xy="$(control_xy "^Telemetry$")"
  video_xy="$(control_xy "^Video$")"
  tap_xy $brake_xy
  pause 0.5
  run python3 "$PY" screenshot "$STILLS/compare-video.png"
  tap_xy $telemetry_xy
  pause 2.0
  run python3 "$PY" screenshot "$STILLS/compare-telemetry.png"
  set_rotation 0
  log "marketing stills captured in $STILLS"
}

status_bar_policy() {
  if (( DRY_RUN )); then
    printf 'null'
    return
  fi
  adb shell settings get global policy_control 2>/dev/null | tr -d '\r' | tr -d ' '
}

hide_status_bar() {
  run adb shell settings put global policy_control immersive.status=*
  sleep 0.6
}

restore_status_bar() {
  local policy="$1"
  if [[ -z "$policy" || "$policy" == "null" ]]; then
    run adb shell settings delete global policy_control
  else
    run adb shell settings put global policy_control "$policy"
  fi
  sleep 0.4
}

raise_share_task() {
  # `am start` of the PS App launcher shows its home screen. Only the recents card
  # raises a backgrounded share task, and the switcher labels that card "PS App".
  if (( DRY_RUN )); then
    printf 'DRY raise the PS App share task from recents\n'
    return 0
  fi
  run adb shell input keyevent KEYCODE_APP_SWITCH
  sleep 1.2
  if python3 "$PY" wait "^PS App$" --timeout 3 >/dev/null 2>&1; then
    ui tap "^PS App$"
    sleep 1.5
    return 0
  fi
  run adb shell input keyevent KEYCODE_BACK
  return 1
}

CAPTURE_PHASE_KEY=lapcraft_capture_phase

phase() {
  # waiting:<seconds>, running, failed or off. The preview and debug builds render
  # this as a status notification with a countdown; other builds ignore the key.
  ( run adb shell settings put global "$CAPTURE_PHASE_KEY" "$1" ) || true
}

share_task_present() {
  # The share opens LapCraft in a task owned by the PS App, so a second task with the
  # same package can sit in the background while the app's own task has focus.
  local count
  count="$(adb shell "dumpsys activity activities | grep -c launchedFromPackage=com.scee.psxandroid" 2>/dev/null | tr -dc '0-9')"
  [[ "${count:-0}" -gt 0 ]]
}

wait_for_share() {
  # Raise a backgrounded share at most every 30 s, and say which package has focus
  # so the wait is not silent.
  if (( DRY_RUN )); then
    printf 'DRY wait for the shared clip\n'
    return 0
  fi
  local end=$((SECONDS + 240)) next_report=$((SECONDS + 30)) last_raise=-30 focus
  phase "waiting:240"
  while (( SECONDS < end )); do
    if python3 "$PY" wait "^Choose a lap$" --timeout 5 >/dev/null 2>&1; then
      return 0
    fi
    focus="$(python3 "$PY" focus 2>/dev/null || true)"
    if (( SECONDS >= next_report )); then
      log "waiting for the shared clip ($((end - SECONDS)) s left, focus ${focus:-unknown})"
      phase "waiting:$((end - SECONDS))"
      next_report=$((SECONDS + 30))
    fi
    if share_task_present && (( SECONDS - last_raise >= 30 )); then
      log "the share is in the background; raising it from recents"
      raise_share_task || true
      last_raise=$SECONDS
    fi
  done
  return 1
}

open_sync_screen() {
  # A pending import on this lap reopens through Edit lap -> Resume sync. Anything else
  # needs the clip shared from the PlayStation App: only the PS App still holds a clip
  # whose HUD timer matches the lap time, and the app's own copy is private.
  tap "^More$" || return 1
  wait_ui "^Edit lap$" --timeout 3 || return 1
  tap "^Edit lap$"
  sleep 1.0
  if wait_ui "^Resume sync$" --timeout 2; then
    tap "^Resume sync$"
    return 0
  fi
  tap_if_present "^Done$" || true
  sleep 0.6
  log "share the $LAP clip from the PlayStation App to LapCraft now (waiting 4 min)"
  wait_for_share || return 1
  return 0
}

capture_sync_stills() {
  if (( DRY_RUN )); then
    printf 'DRY open %s, More > Edit lap > Resume sync (or wait for the shared clip, raising the PS App task from recents when focus leaves)\n' "$LAP"
    if (( VIDEO )); then
      printf 'DRY scrcpy --no-window --record=%s/sync.mkv --no-audio --max-fps=30 --video-bit-rate=30M --time-limit=180\n' "$BEATS"
      printf 'DRY tap the row pill, wait for "frames scanned successfully", stop recording\n'
    fi
    printf 'DRY hide the status bar first, screenshot %s/sync-result.png, discard, back to Library\n' "$STILLS"
    return
  fi
  # The landed screen is the stable state worth a still: START, END, the scan line, the
  # trim strip, the compression line and Save. The status bar stays visible until the
  # take so the capture notification can show the wait; it goes before recording.
  phase running
  set_rotation 0
  if wait_ui "^Choose a lap$" --timeout 2; then
    log "the shared clip is already on screen"
  else
    restart_app
    set_rotation 0
    ensure_library
    scroll_to "$(time_pattern "$LAP")"
    tap_row "$(time_pattern "$LAP")"
    wait_ui "Frame ruler"
    open_sync_screen || die "could not open the sync screen for $LAP"
  fi

  # A pending import opens the sync screen directly; a share sits on Choose a lap.
  if ! wait_ui "^Sync clip$" --timeout 3; then
    STATUS_POLICY="$(status_bar_policy)"
    hide_status_bar
    if (( VIDEO )); then record_sync_start; fi
    if ! ui tap-row-pill "$LAP"; then
      if (( VIDEO )); then record_stop_now; fi
      die "could not tap the $LAP row"
    fi
    wait_ui "^Sync clip$" --timeout 40 || die "sync screen did not open"
  else
    STATUS_POLICY="$(status_bar_policy)"
    hide_status_bar
  fi

  if ! wait_ui "frames scanned successfully" --timeout 240; then
    if (( VIDEO )); then record_stop_now; fi
    log "auto-sync did not read the lap timer on $LAP"
    (( DRY_RUN )) || run python3 "$PY" screenshot "$STILLS/sync-failed.png" || true
    die "no landed sync screen on $LAP"
  fi
  if (( VIDEO )); then
    # Hold the landed screen for a beat so the take ends on it, not on the tap.
    pause 2.0
    record_stop_now
  fi
  pause 1.0
  run python3 "$PY" screenshot "$STILLS/sync-result.png"
  restore_status_bar "$STATUS_POLICY"
  STATUS_POLICY=""
  phase off
  # Leave the lap as it was: the copied clip is discarded and the attached replay stays.
  run adb shell input keyevent 4
  if wait_ui "^Discard this clip\\?$" --timeout 3; then
    tap "^Discard$"
  fi
  sleep 1.0
  ensure_library
  log "sync still captured in $STILLS"
}

usage() {
  log "usage: capture.sh --beat 01|02|03|04|all [--touches on|off] [--lap '1:36.131'] [--reference '1:34.208'] [--serial ip:port] [--connect host:port] [--dry-run]"
  log "       capture.sh --stills [marketing|sync|all] [--video] [--lap '1:58.519'] [--serial ip:port] [--connect host:port] [--dry-run]"
  log "beats: 01 Library and Record, 02 2x replay, 03 ruler scrubs, 04 compare playback then Telemetry tab"
  log "stills: marketing Record, player, charts and compare; sync the landed Sync clip screen."
  log "        --video also records the sync read to beats/sync.mkv, then takes the still."
}

while (( $# > 0 )); do
  case "$1" in
    --beat) BEAT="${2:-}"; shift 2 ;;
    --touches) TOUCHES_REQUESTED="${2:-}"; shift 2 ;;
    --lap) LAP="${2:-}"; LAP_SET=1; shift 2 ;;
    --reference) REFERENCE="${2:-}"; shift 2 ;;
    --serial) ADB_SERIAL="${2:-}"; shift 2 ;;
    --connect) CONNECT="${2:-}"; shift 2 ;;
    --stills)
      STILLS_ONLY=1
      case "${2:-}" in
        marketing|sync|all) STILLS_KIND="$2"; shift 2 ;;
        *) STILLS_KIND="all"; shift ;;
      esac
      ;;
    --dry-run) DRY_RUN=1; shift ;;
    --video) VIDEO=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown option $1" ;;
  esac
done

if (( ! STILLS_ONLY )) && [[ -z "$BEAT" ]]; then usage; die "missing --beat"; fi
if (( VIDEO )); then
  (( STILLS_ONLY )) || { usage; die "--video needs --stills"; }
  if [[ "$STILLS_KIND" == "marketing" ]]; then
    die "--video records the sync flow only, use --stills sync or all"
  fi
fi
if (( STILLS_ONLY )) && [[ "$STILLS_KIND" != "marketing" ]] && (( ! LAP_SET )); then
  die "--stills sync needs --lap '<time>', the lap time shown in the library"
fi
if [[ "$BEAT" == all ]]; then BEAT="01 02 04"; fi
export ADB_SERIAL

if (( ! DRY_RUN )); then
  if (( ! STILLS_ONLY )) || (( VIDEO )); then
    command -v scrcpy >/dev/null || die "scrcpy is not on PATH"
  fi
  [[ -f "$PY" ]] || die "missing $PY"
fi

if (( ! STILLS_ONLY )); then
  for beat in $BEAT; do
    [[ "$beat" == 01 || "$beat" == 02 || "$beat" == 03 || "$beat" == 04 ]] ||
      die "unknown beat $beat"
  done
fi

preflight

if (( STILLS_ONLY )); then
  case "$STILLS_KIND" in
    marketing) capture_stills_marketing ;;
    sync) capture_sync_stills ;;
    all)
      capture_stills_marketing
      capture_sync_stills
      ;;
  esac
  exit 0
fi

for beat in $BEAT; do
  for attempt in 1 2 3; do
    TOUCHES="${TOUCHES_REQUESTED:-$(default_touches "$beat")}"
    log "beat $beat (attempt $attempt), touches $TOUCHES"
    set_touches
    run adb shell input keyevent 224
    run adb shell wm dismiss-keyguard
    run adb shell am start -n ${APP_PKG:-io.github.jlai403.lapcraft}/io.github.jlai403.lapcraft.app.MainActivity
    ensure_chrome
    "beat_$beat"
    if take_health "$BEATS/$beat.mkv"; then break; fi
    log "retrying beat $beat after unhealthy take"
  done
done
