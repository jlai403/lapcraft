#!/bin/sh
set -eu

if [ "$#" -lt 5 ] || [ "$#" -gt 6 ]; then
  echo "usage: $0 <binary> <version> <build> <output-dir> <icon> [preview|stable]" >&2
  exit 2
fi

binary=$1
version=$2
build=$3
output_dir=$4
icon_src=$5
channel=${6:-preview}

case "$channel" in
  preview | stable) ;;
  *)
    echo "invalid channel: $channel" >&2
    exit 2
    ;;
esac

if [ "$channel" = "stable" ]; then
  app_name="LapCraft"
  bundle_id="io.github.jlai403.lapcraft"
  display_name="LapCraft"
  dmg_name="LapCraft.dmg"
  volume_name="LapCraft"
else
  app_name="LapCraft Preview"
  bundle_id="io.github.jlai403.lapcraft.preview"
  display_name="LapCraft Preview"
  dmg_name="LapCraft-Preview-unsigned.dmg"
  volume_name="LapCraft Preview"
fi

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

for input in "$binary" "$icon_src"; do
  if [ ! -f "$input" ]; then
    echo "missing input: $input" >&2
    exit 1
  fi
done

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
  <string>${display_name}</string>
  <key>CFBundleExecutable</key>
  <string>lapcraft</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleIdentifier</key>
  <string>${bundle_id}</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>${display_name}</string>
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
  for lib in "$FFMPEG_PREFIX"/lib/libavcodec*.dylib \
             "$FFMPEG_PREFIX"/lib/libavformat*.dylib \
             "$FFMPEG_PREFIX"/lib/libavutil*.dylib \
             "$FFMPEG_PREFIX"/lib/libswscale*.dylib \
             "$FFMPEG_PREFIX"/lib/libswresample*.dylib; do
    [ -f "$lib" ] || continue
    cp -L "$lib" "$frameworks/"
  done
  for dylib in "$frameworks"/*.dylib; do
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

if [ -f THIRD_PARTY_NOTICES.md ]; then
  cp THIRD_PARTY_NOTICES.md "$resources/THIRD_PARTY_NOTICES.md"
fi
if [ -n "${FFMPEG_PREFIX:-}" ] && [ -d "$FFMPEG_PREFIX/share/licenses" ]; then
  mkdir -p "$resources/licenses"
  cp "$FFMPEG_PREFIX/share/licenses/"* "$resources/licenses/"
fi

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
3. Open System Settings, go to Privacy & Security, and choose Open Anyway for LapCraft.
4. Open LapCraft again.

Data lives in ~/Library/Application Support/$bundle_id.
EOF
else
  cat > "$stage/FIRST-RUN.txt" <<EOF
LapCraft Preview is unsigned and not notarized.

1. Open the DMG and drag LapCraft Preview to Applications.
2. Open LapCraft Preview once. macOS blocks the first launch.
3. Open System Settings, go to Privacy & Security, and choose Open Anyway for LapCraft Preview.
4. Open LapCraft Preview again.

What works in this build
- Capture GT7 telemetry over UDP from a PS5 on the same network. Set the PS5 address in Settings first.
- Browse the Library, open a lap and review speed, pedals, RPM, tyre temperatures and the track map with keyboard or mouse.
- Import a library backup exported from LapCraft on Android.
- Add, replace, resume and remove a replay clip from Player, import a PS5 replay, auto-sync the HUD timer with manual fallback, review frames, choose replay quality and save the trimmed clip.

Not in this build
- Replay clip playback, comparison and open-with.
- Community, accounts, settings sync and automatic updates.

Data lives in ~/Library/Application Support/$bundle_id.
EOF
fi

dmg="$output_dir/$dmg_name"
rm -f "$dmg"
hdiutil create -quiet -volname "$volume_name" -srcfolder "$stage" -ov -format UDZO "$dmg"
hdiutil verify -quiet "$dmg"
echo "$dmg"
