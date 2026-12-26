#!/bin/sh
set -eu

if [ "$#" -ne 5 ]; then
  echo "usage: $0 <binary> <version> <build> <output-dir> <icon>" >&2
  exit 2
fi

binary=$1
version=$2
build=$3
output_dir=$4
icon_src=$5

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

app_name="LapCraft Preview"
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
  <string>LapCraft Preview</string>
  <key>CFBundleExecutable</key>
  <string>lapcraft</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleIdentifier</key>
  <string>io.github.jlai403.lapcraft.preview</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>LapCraft Preview</string>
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
    codesign --force --sign - "$dylib"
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

codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"

mkdir -p "$stage"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"

cat > "$stage/FIRST-RUN.txt" <<'EOF'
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

Data lives in ~/Library/Application Support/io.github.jlai403.lapcraft.preview.
EOF

dmg="$output_dir/LapCraft-Preview-unsigned.dmg"
rm -f "$dmg"
hdiutil create -quiet -volname "LapCraft Preview" -srcfolder "$stage" -ov -format UDZO "$dmg"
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
echo "$dmg"
