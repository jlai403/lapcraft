#!/bin/sh
set -eu

if [ "$#" -lt 5 ] || [ "$#" -gt 7 ]; then
  echo "usage: $0 <binary> <version> <build> <output-dir> <icon> [preview|stable] [update-public-key-b64]" >&2
  exit 2
fi

binary=$1
version=$2
build=$3
output_dir=$4
icon_src=$5
channel=${6:-${LAPCRAFT_CHANNEL:-preview}}
public_key=${7:-${LAPCRAFT_UPDATE_PUBLIC_KEY:-}}
sign_identity=${MACOS_SIGNING_IDENTITY:--}

case "$version" in
  "" | *[!0-9A-Za-z.+_-]*)
    echo "invalid version: $version" >&2
    exit 2
    ;;
esac

case "$build" in
  "" | *[!0-9]*)
    echo "invalid build number: $build" >&2
    exit 2
    ;;
esac

case "$channel" in
  preview)
    app_name="LapCraft Preview"
    app_id="io.github.jlai403.lapcraft.preview"
    dmg_name="LapCraft-Preview-unsigned.dmg"
    feed_url="https://github.com/jlai403/lapcraft/releases/download/preview-latest/desktop-latest.json"
    ;;
  stable)
    app_name="LapCraft"
    app_id="io.github.jlai403.lapcraft"
    dmg_name="LapCraft.dmg"
    feed_url="https://github.com/jlai403/lapcraft/releases/latest/download/desktop-latest.json"
    ;;
  *)
    echo "invalid channel: $channel" >&2
    exit 2
    ;;
esac

decode_base64() {
  if printf 'QQ==' | base64 --decode >/dev/null 2>&1; then
    base64 --decode
  elif printf 'QQ==' | base64 -d >/dev/null 2>&1; then
    base64 -d
  else
    return 1
  fi
}

valid_public_key() {
  case "$1" in
    *[!A-Za-z0-9+/=]*) return 1 ;;
  esac
  if ! printf '%s' "$1" | decode_base64 >/dev/null 2>&1; then
    return 1
  fi
  count=$(printf '%s' "$1" | decode_base64 2>/dev/null | wc -c | tr -d ' ')
  [ "$count" -eq 32 ] || return 1
  encoded=$(printf '%s' "$1" | decode_base64 2>/dev/null | base64 | tr -d '\n')
  [ "$encoded" = "$1" ]
}

if [ -n "$public_key" ] && ! valid_public_key "$public_key"; then
  echo "invalid update public key" >&2
  exit 2
fi

if [ "$channel" = "stable" ] && [ -z "$public_key" ]; then
  echo "stable packages require a pinned update public key" >&2
  exit 2
fi

if [ -z "$public_key" ]; then
  echo "warning: no update public key supplied; in-app updates are unavailable" >&2
fi

for input in "$binary" "$icon_src"; do
  if [ ! -f "$input" ]; then
    echo "missing input: $input" >&2
    exit 1
  fi
done

read_build_info() {
  if info=$("$binary" --build-info 2>/dev/null); then
    printf '%s\n' "$info"
    return 0
  fi
  record=$(LC_ALL=C grep -a -o -m 1 'LAPCRAFT_BUILD_INFO channel=[^ ]* version=[^ ]* build=[^ ]* public_key=[^ ]* end' "$binary" 2>/dev/null || true)
  if [ -z "$record" ]; then
    return 1
  fi
  printf '%s\n' "$record" | sed 's/^LAPCRAFT_BUILD_INFO //; s/ end$//' | tr ' ' '\n'
}

build_info=$(read_build_info) || {
  echo "could not read compiled build info from $binary" >&2
  exit 2
}
for field in channel version build public_key; do
  if ! printf '%s\n' "$build_info" | grep -q "^$field="; then
    echo "binary build info is missing $field" >&2
    exit 2
  fi
done
compiled_channel=$(printf '%s\n' "$build_info" | sed -n 's/^channel=//p' | head -n 1)
compiled_version=$(printf '%s\n' "$build_info" | sed -n 's/^version=//p' | head -n 1)
compiled_build=$(printf '%s\n' "$build_info" | sed -n 's/^build=//p' | head -n 1)
compiled_public_key=$(printf '%s\n' "$build_info" | sed -n 's/^public_key=//p' | head -n 1)
if [ "$compiled_channel" != "$channel" ]; then
  echo "binary build channel $compiled_channel does not match $channel; rebuild with LAPCRAFT_CHANNEL=$channel" >&2
  exit 2
fi
if [ "$compiled_version" != "$version" ]; then
  echo "binary version $compiled_version does not match package version $version" >&2
  exit 2
fi
if [ "$compiled_build" != "$build" ]; then
  echo "binary build number $compiled_build does not match package build $build; rebuild with LAPCRAFT_BUILD_NUMBER=$build" >&2
  exit 2
fi
if [ "$compiled_public_key" != "$public_key" ]; then
  echo "binary update public key does not match package update public key; rebuild with the same LAPCRAFT_UPDATE_PUBLIC_KEY" >&2
  exit 2
fi

script_dir=$(cd "$(dirname "$0")" && pwd)
repo_root=$(cd "$script_dir/../.." && pwd)
mkdir -p "$output_dir"
output_dir=$(cd "$output_dir" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/lapcraft-package.XXXXXX")
trap 'rm -rf "$work"' EXIT

app="$output_dir/$app_name.app"
contents="$app/Contents"
resources="$contents/Resources"
macos_dir="$contents/MacOS"
iconset="$work/AppIcon.iconset"
stage="$work/dmg"

rm -rf "$app"
mkdir -p "$macos_dir" "$resources" "$iconset"

cp "$binary" "$macos_dir/lapcraft"
chmod 755 "$macos_dir/lapcraft"

resize_icon() {
  sips -s format png -z "$2" "$2" "$icon_src" --out "$iconset/$1" >/dev/null 2>&1
}

resize_icon icon_16x16.png 16
resize_icon icon_16x16@2x.png 32
resize_icon icon_32x32.png 32
resize_icon icon_32x32@2x.png 64
resize_icon icon_128x128.png 128
resize_icon icon_128x128@2x.png 256
resize_icon icon_256x256.png 256
resize_icon icon_256x256@2x.png 512
resize_icon icon_512x512.png 512
resize_icon icon_512x512@2x.png 1024
iconutil -c icns "$iconset" -o "$resources/AppIcon.icns"

cat > "$contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "https://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>$app_name</string>
  <key>CFBundleExecutable</key>
  <string>lapcraft</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleIdentifier</key>
  <string>$app_id</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>$app_name</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${version}</string>
  <key>CFBundleVersion</key>
  <string>${build}</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSLocalNetworkUsageDescription</key>
  <string>LapCraft listens for GT7 telemetry packets from your PS5 on the local network.</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSPrincipalClass</key>
  <string>NSApplication</string>
</dict>
</plist>
EOF

plutil -lint "$contents/Info.plist" >/dev/null

if [ -n "${FFMPEG_PREFIX:-}" ]; then
  frameworks="$contents/Frameworks"
  mkdir -p "$frameworks"
  copy_ffmpeg_family() {
    family=$1
    real=""
    for lib in "$FFMPEG_PREFIX"/lib/"$family"*.dylib; do
      [ -f "$lib" ] || continue
      if [ ! -L "$lib" ]; then
        real=$lib
        break
      fi
    done
    if [ -z "$real" ]; then
      for lib in "$FFMPEG_PREFIX"/lib/"$family"*.dylib; do
        if [ -f "$lib" ]; then
          real=$lib
          break
        fi
      done
    fi
    [ -n "$real" ] || return 0
    real_base=$(basename "$real")
    cp -L "$real" "$frameworks/$real_base"
    for lib in "$FFMPEG_PREFIX"/lib/"$family"*.dylib; do
      [ -f "$lib" ] || continue
      base=$(basename "$lib")
      [ "$base" = "$real_base" ] && continue
      ln -sf "$real_base" "$frameworks/$base"
    done
  }
  for family in libavcodec libavformat libavutil libswscale libswresample; do
    copy_ffmpeg_family "$family"
  done
  for dylib in "$frameworks"/*.dylib; do
    [ -e "$dylib" ] || continue
    [ -L "$dylib" ] && continue
    install_name_tool -id "@rpath/$(basename "$dylib")" "$dylib"
    otool -L "$dylib" | tail -n +2 | awk '{print $1}' | while read -r dep; do
      case "$dep" in
        /usr/lib/* | /System/*) ;;
        *libav* | *libsw*)
          install_name_tool -change "$dep" "@rpath/$(basename "$dep")" "$dylib"
          ;;
      esac
    done
  done
  for dylib in "$frameworks"/*.dylib; do
    [ -e "$dylib" ] || continue
    [ -L "$dylib" ] && continue
    codesign --force --sign "$sign_identity" "$dylib"
  done
  install_name_tool -add_rpath "@executable_path/../Frameworks" "$macos_dir/lapcraft" 2>/dev/null || true
  otool -L "$macos_dir/lapcraft" | tail -n +2 | awk '{print $1}' | while read -r dep; do
    case "$dep" in
      /usr/lib/* | /System/*) ;;
      *libav* | *libsw*)
        install_name_tool -change "$dep" "@rpath/$(basename "$dep")" "$macos_dir/lapcraft"
        ;;
    esac
  done
fi

for notice in THIRD_PARTY_NOTICES.md LICENSE; do
  if [ -f "$repo_root/$notice" ]; then
    cp "$repo_root/$notice" "$resources/$notice"
  fi
done
if [ -d "$repo_root/licenses" ]; then
  mkdir -p "$resources/licenses"
  for file in "$repo_root/licenses/"*; do
    [ -e "$file" ] || continue
    cp "$file" "$resources/licenses/"
  done
fi
if [ -n "${FFMPEG_PREFIX:-}" ] && [ -d "$FFMPEG_PREFIX/share/licenses" ]; then
  mkdir -p "$resources/licenses"
  for file in "$FFMPEG_PREFIX/share/licenses/"*; do
    [ -e "$file" ] || continue
    cp "$file" "$resources/licenses/"
  done
fi

if [ -n "$public_key" ]; then
  update_state="Pinned update public key configured"
  update_summary="Updates check the $channel channel with the pinned signing key."
else
  update_state="No update public key configured"
  update_summary="In-app updates are unavailable in this build."
fi
cat > "$resources/BUILD-INFO.txt" <<EOF
Channel: $channel
Version: $version
Build: $build
App ID: $app_id
Data folder: ~/Library/Application Support/$app_id
Update feed: $feed_url
Update key: $update_state
EOF

codesign --force --deep --sign "$sign_identity" "$app"
codesign --verify --deep --strict "$app"

mkdir -p "$stage"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"

if [ "$channel" = "stable" ]; then
  cat > "$stage/FIRST-RUN.txt" <<EOF
LapCraft is not notarized.

1. Open the DMG and drag LapCraft to Applications.
2. Open LapCraft once. macOS blocks the first launch.
3. Open System Settings, go to Privacy and Security, and choose Open Anyway for LapCraft.
4. Open LapCraft again.

LapCraft keeps laps, telemetry and replay clips on this device. No account is required.
Data folder: ~/Library/Application Support/$app_id
$update_summary
EOF
else
  cat > "$stage/FIRST-RUN.txt" <<EOF
$app_name is unsigned and not notarized.

1. Open the DMG and drag $app_name to Applications.
2. Open $app_name once. macOS blocks the first launch.
3. Open System Settings, go to Privacy & Security, and choose Open Anyway for $app_name.
4. Open $app_name again.

Do not disable Gatekeeper. Open Anyway allows only this app.

LapCraft keeps laps, telemetry and replay clips on this device. No account is required.
Data folder: ~/Library/Application Support/$app_id
$update_summary
EOF
fi

dmg="$output_dir/$dmg_name"
rm -f "$dmg"
hdiutil create -quiet -volname "$app_name" -srcfolder "$stage" -ov -format UDZO "$dmg"
hdiutil verify -quiet "$dmg"
printf 'APP_SIZE %s\n' "$(du -sh "$app" | awk '{print $1}')"
printf 'BINARY_SIZE %s\n' "$(du -h "$macos_dir/lapcraft" | awk '{print $1}')"
if [ -d "$contents/Frameworks" ]; then
  printf 'FRAMEWORKS_SIZE %s\n' "$(du -sh "$contents/Frameworks" | awk '{print $1}')"
  for library in "$contents/Frameworks"/*.dylib; do
    [ -L "$library" ] && continue
    [ -e "$library" ] || continue
    printf 'LIBRARY %s %s\n' "$(basename "$library")" "$(du -h "$library" | awk '{print $1}')"
  done
fi
printf 'RESOURCES_SIZE %s\n' "$(du -sh "$resources" | awk '{print $1}')"
printf 'DMG_SIZE %s\n' "$(du -h "$dmg" | awk '{print $1}')"
printf 'BUILD_IDENTITY %s %s %s %s\n' "$channel" "$app_id" "$version" "$build"
echo "$dmg"
