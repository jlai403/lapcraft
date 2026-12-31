#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TOOLS="$ROOT/tools/demo"
WORK="$TOOLS/.build"
AVD="${LAPCRAFT_AVD:-lapcraft-demo}"
SYSTEM_IMAGE="system-images;android-36;google_apis;x86_64"
PKG="${APP_PKG:-io.github.jlai403.lapcraft.debug}"
ACTIVITY="io.github.jlai403.lapcraft.app.MainActivity"
APK="${LAPCRAFT_APK:-$ROOT/android/app/build/outputs/apk/debug/app-debug.apk}"
ANDROID_HOME="${ANDROID_HOME:-/opt/android-sdk}"
SERIAL_FILE="$WORK/emulator.serial"
ADB="${ADB:-}"
EMULATOR="${EMULATOR:-}"

log() { printf '%s\n' "$*" >&2; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

locate_tools() {
  if [[ -z "$ADB" ]]; then
    ADB="$(type -P adb 2>/dev/null || true)"
    [[ -z "$ADB" && -x "$ANDROID_HOME/platform-tools/adb" ]] && ADB="$ANDROID_HOME/platform-tools/adb"
  fi
  if [[ -z "$EMULATOR" ]]; then
    EMULATOR="$(type -P emulator 2>/dev/null || true)"
    [[ -z "$EMULATOR" && -x "$ANDROID_HOME/emulator/emulator" ]] && EMULATOR="$ANDROID_HOME/emulator/emulator"
  fi
  AVDMANAGER="$(type -P avdmanager 2>/dev/null || true)"
  [[ -z "$AVDMANAGER" && -x "$ANDROID_HOME/cmdline-tools/latest/bin/avdmanager" ]] && AVDMANAGER="$ANDROID_HOME/cmdline-tools/latest/bin/avdmanager"
  [[ -x "$ADB" ]] || die "adb is not on PATH or in ANDROID_HOME"
  [[ -x "$EMULATOR" ]] || die "emulator is not on PATH or in ANDROID_HOME"
}

current_serial() {
  local serial=""
  if [[ -f "$SERIAL_FILE" ]]; then
    serial="$(cat "$SERIAL_FILE")"
    if [[ -n "$serial" ]] && "$ADB" -s "$serial" get-state >/dev/null 2>&1; then
      printf '%s' "$serial"
      return 0
    fi
  fi
  serial="$("$ADB" devices 2>/dev/null | awk '/^emulator-[0-9]+[[:space:]]+(device|offline)/ {print $1; exit}')"
  if [[ -n "$serial" ]]; then
    printf '%s' "$serial" > "$SERIAL_FILE"
    printf '%s' "$serial"
    return 0
  fi
  return 1
}

set_config() {
  local file="$1" key="$2" value="$3"
  local tmp="$file.tmp"
  grep -v "^${key}[[:space:]]*=" "$file" > "$tmp" 2>/dev/null || true
  printf '%s=%s\n' "$key" "$value" >> "$tmp"
  mv "$tmp" "$file"
}

ensure_avd() {
  "$EMULATOR" -list-avds 2>/dev/null | grep -qx "$AVD" && return
  [[ -x "${AVDMANAGER:-}" ]] || die "AVD $AVD is missing and avdmanager is not available"
  [[ -d "$ANDROID_HOME/system-images/android-36/google_apis/x86_64" ]] || die "system image $SYSTEM_IMAGE is not installed"
  log "creating AVD $AVD"
  printf 'no\n' | "$AVDMANAGER" create avd --force --name "$AVD" --package "$SYSTEM_IMAGE" >/dev/null
  local config="$HOME/.android/avd/$AVD.avd/config.ini"
  [[ -f "$config" ]] || die "avdmanager did not write $config"
  set_config "$config" hw.lcd.width 1080
  set_config "$config" hw.lcd.height 2400
  set_config "$config" hw.lcd.density 420
  set_config "$config" hw.ramSize 2048M
  set_config "$config" hw.cpu.ncore 4
  set_config "$config" hw.keyboard yes
}

start_emulator() {
  local serial
  if serial="$(current_serial)"; then
    printf '%s' "$serial"
    return 0
  fi
  ensure_avd
  mkdir -p "$WORK"
  log "starting emulator $AVD"
  nohup "$EMULATOR" -avd "$AVD" -no-window -gpu swiftshader_indirect -no-audio -no-boot-anim -no-metrics \
    >"$WORK/emulator.log" 2>&1 &
  local pid=$!
  printf '%s' "$pid" > "$WORK/emulator.pid"
  local deadline=$((SECONDS + 900))
  while (( SECONDS < deadline )); do
    serial="$("$ADB" devices 2>/dev/null | awk '/^emulator-[0-9]+[[:space:]]+(device|offline)/ {print $1; exit}')"
    if [[ -n "$serial" ]] && [[ "$("$ADB" -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == "1" ]]; then
      printf '%s' "$serial" > "$SERIAL_FILE"
      log "emulator $serial is ready"
      printf '%s' "$serial"
      return 0
    fi
    if ! kill -0 "$pid" 2>/dev/null; then
      tail -20 "$WORK/emulator.log" >&2 || true
      die "emulator exited during boot"
    fi
    sleep 2
  done
  die "emulator did not finish booting in 900s"
}

build_apk() {
  if [[ -f "$APK" && "${LAPCRAFT_REBUILD:-0}" != "1" ]]; then return; fi
  log "building debug APK"
  (cd "$ROOT/android" && ANDROID_HOME="$ANDROID_HOME" ./gradlew :app:assembleDebug >&2)
  [[ -f "$APK" ]] || die "missing $APK after build"
}

write_settings() {
  local serial="$1"
  mkdir -p "$WORK"
  cat > "$WORK/settings.xml" <<'XML'
<?xml version='1.0' encoding='utf-8' standalone='yes' ?>
<map>
    <string name="ps5_ip">10.0.2.2</string>
    <boolean name="analytics_prompt_shown" value="true" />
    <boolean name="analytics_enabled" value="false" />
</map>
XML
  "$ADB" -s "$serial" shell "run-as $PKG sh -c 'mkdir -p shared_prefs && cat > shared_prefs/settings.xml'" < "$WORK/settings.xml" >/dev/null
}

prepare() {
  local serial apk_sha marker="$WORK/installed-debug-apk.sha"
  serial="$(start_emulator)"
  build_apk
  apk_sha="$(sha256sum "$APK" | awk '{print $1}')"
  if ! "$ADB" -s "$serial" shell pm path "$PKG" >/dev/null 2>&1 || [[ ! -f "$marker" ]] || [[ "$(cat "$marker")" != "$apk_sha" ]]; then
    "$ADB" -s "$serial" install -r "$APK" >/dev/null
    printf '%s' "$apk_sha" > "$marker"
  fi
  "$ADB" -s "$serial" shell am force-stop "$PKG" >/dev/null 2>&1 || true
  "$ADB" -s "$serial" shell pm clear "$PKG" >/dev/null
  write_settings "$serial"
  "$ADB" -s "$serial" shell pm grant "$PKG" android.permission.POST_NOTIFICATIONS >/dev/null 2>&1 || true
  "$ADB" -s "$serial" shell input keyevent 224 >/dev/null 2>&1 || true
  "$ADB" -s "$serial" shell wm dismiss-keyguard >/dev/null 2>&1 || true
  "$ADB" -s "$serial" shell settings put system accelerometer_rotation 0 >/dev/null
  "$ADB" -s "$serial" shell settings put system user_rotation 0 >/dev/null
  "$ADB" -s "$serial" shell settings put global window_animation_scale 0 >/dev/null
  "$ADB" -s "$serial" shell settings put global transition_animation_scale 0 >/dev/null
  "$ADB" -s "$serial" shell settings put global animator_duration_scale 0 >/dev/null
  "$ADB" -s "$serial" shell am start -n "$PKG/$ACTIVITY" >/dev/null
  ADB="$ADB" ADB_SERIAL="$serial" python3 "$TOOLS/demo.py" wait '^All$' --timeout 90 >&2
  ADB="$ADB" ADB_SERIAL="$serial" python3 "$TOOLS/demo.py" wait '^1:35\.842$' --timeout 90 >&2
  ADB="$ADB" ADB_SERIAL="$serial" python3 "$TOOLS/demo.py" wait '^1:36\.131$' --timeout 90 >&2
  printf '%s' "$serial"
}

stop_emulator() {
  local serial
  if ! serial="$(current_serial)"; then
    log "no emulator is running"
    rm -f "$SERIAL_FILE"
    return 0
  fi
  log "stopping emulator $serial"
  "$ADB" -s "$serial" emu kill >/dev/null 2>&1 || true
  rm -f "$SERIAL_FILE"
}

status_emulator() {
  local serial
  if serial="$(current_serial)"; then
    printf '%s\n' "$serial"
  else
    return 1
  fi
}

usage() {
  printf 'usage: emulator.sh start|prepare|stop|status\n' >&2
}

locate_tools
case "${1:-}" in
  start) start_emulator; printf '\n' ;;
  prepare) prepare; printf '\n' ;;
  stop) stop_emulator ;;
  status) status_emulator ;;
  -h|--help) usage ;;
  *) usage; exit 2 ;;
esac
