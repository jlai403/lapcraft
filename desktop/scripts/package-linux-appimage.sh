#!/bin/sh
set -eu

if [ "$#" -ne 5 ] && [ "$#" -ne 7 ]; then
  echo "usage: $0 <binary> <version> <build> <output-dir> <icon-png> [channel] [update-public-key-b64]" >&2
  exit 2
fi

binary=$1
version=$2
build=$3
output_dir=$4
icon_src=$5
channel=${6:-${LAPCRAFT_CHANNEL:-preview}}
public_key=${7:-${LAPCRAFT_UPDATE_PUBLIC_KEY:-}}
package_manager=${LAPCRAFT_PACKAGE_MANAGER:-}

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

case "$package_manager" in
  "" ) ;;
  *[!A-Za-z0-9._-]*)
    echo "invalid package manager marker: $package_manager" >&2
    exit 2
    ;;
esac

case "$channel" in
  preview)
    app_name="LapCraft Preview"
    app_id="io.github.jlai403.lapcraft.preview"
    data_dir_name="lapcraft-preview"
    image_name="LapCraft-Preview-x86_64.AppImage"
    feed_url="https://github.com/jlai403/lapcraft/releases/download/preview-latest/desktop-latest-linux-x86_64.json"
    ;;
  stable)
    app_name="LapCraft"
    app_id="io.github.jlai403.lapcraft"
    data_dir_name="lapcraft"
    image_name="LapCraft-x86_64.AppImage"
    feed_url="https://github.com/jlai403/lapcraft/releases/download/desktop-stable/desktop-latest-linux-x86_64.json"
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

appimagetool=${APPIMAGETOOL:-appimagetool}
if ! command -v "$appimagetool" >/dev/null 2>&1; then
  echo "missing appimagetool: set APPIMAGETOOL or install appimagetool" >&2
  exit 1
fi

script_dir=$(cd "$(dirname "$0")" && pwd)
repo_root=$(cd "$script_dir/../.." && pwd)
mkdir -p "$output_dir"
output_dir=$(cd "$output_dir" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/lapcraft-appimage.XXXXXX")
trap 'rm -rf "$work"' EXIT

appdir="$work/LapCraft.AppDir"
doc_dir="$appdir/usr/share/doc/lapcraft"
icon_dir="$appdir/usr/share/icons/hicolor/512x512/apps"
lib_dir="$appdir/usr/lib"
mkdir -p "$appdir/usr/bin" "$doc_dir/licenses" "$icon_dir" "$lib_dir" "$appdir/usr/share/lapcraft" "$appdir/usr/share/applications"

cp "$binary" "$appdir/usr/bin/lapcraft"
chmod 755 "$appdir/usr/bin/lapcraft"
cp "$icon_src" "$icon_dir/$app_id.png"
cp "$icon_src" "$appdir/$app_id.png"

for notice in THIRD_PARTY_NOTICES.md LICENSE; do
  if [ -f "$repo_root/$notice" ]; then
    cp "$repo_root/$notice" "$doc_dir/$notice"
  fi
done
if [ -d "$repo_root/licenses" ]; then
  for file in "$repo_root/licenses/"*; do
    [ -e "$file" ] || continue
    cp "$file" "$doc_dir/licenses/"
  done
fi

ffmpeg_lib_dir=${FFMPEG_LIB_DIR:-}
if [ -z "$ffmpeg_lib_dir" ] && [ -n "${FFMPEG_PREFIX:-}" ]; then
  ffmpeg_lib_dir="$FFMPEG_PREFIX/lib"
fi
queue="$work/ldd-queue"
done_libs="$work/ldd-done"
ldd_log="$work/ldd-output"
: > "$queue"
: > "$done_libs"
if [ -n "$ffmpeg_lib_dir" ] && [ -d "$ffmpeg_lib_dir" ]; then
  for family in libavcodec libavformat libavutil libswscale libswresample; do
    for library in "$ffmpeg_lib_dir/$family".so*; do
      [ -e "$library" ] || continue
      cp -a "$library" "$lib_dir/"
      resolved=$(readlink -f "$library" 2>/dev/null || printf '%s' "$library")
      printf '%s\n' "$resolved" >> "$queue"
    done
  done
  while [ -s "$queue" ]; do
    current=$(head -n 1 "$queue")
    tail -n +2 "$queue" > "$work/ldd-queue-next"
    mv "$work/ldd-queue-next" "$queue"
    base=$(basename "$current")
    case "$base" in
      libc.so.* | libm.so.* | libdl.so.* | libpthread.so.* | librt.so.* | libresolv.so.* | libutil.so.* | libnsl.so.* | libanl.so.* | ld-linux*.so.* | ld-musl*.so.* | linux-vdso.so.*)
        continue
        ;;
    esac
    if grep -qxF "$base" "$done_libs"; then
      continue
    fi
    printf '%s\n' "$base" >> "$done_libs"
    if [ ! -e "$lib_dir/$base" ]; then
      cp -L "$current" "$lib_dir/$base"
    fi
    if ! ldd "$current" > "$ldd_log" 2>/dev/null; then
      echo "could not inspect dependencies of $current" >&2
      exit 1
    fi
    if grep -q 'not found' "$ldd_log"; then
      echo "missing dependency for $current" >&2
      grep 'not found' "$ldd_log" >&2
      exit 1
    fi
    awk '{ if ($2 == "=>" && $3 ~ /^\//) print $3; else if ($1 ~ /^\//) print $1 }' "$ldd_log" >> "$queue"
  done
else
  echo "warning: FFMPEG_LIB_DIR is unset; FFmpeg libraries are not bundled" >&2
fi
if [ -n "${FFMPEG_LICENSE_DIR:-}" ] && [ -d "$FFMPEG_LICENSE_DIR" ]; then
  for file in "$FFMPEG_LICENSE_DIR/"*; do
    [ -e "$file" ] || continue
    cp "$file" "$doc_dir/licenses/"
  done
elif [ -n "${FFMPEG_PREFIX:-}" ] && [ -d "$FFMPEG_PREFIX/share/licenses" ]; then
  for file in "$FFMPEG_PREFIX/share/licenses/"*; do
    [ -e "$file" ] || continue
    cp "$file" "$doc_dir/licenses/"
  done
fi

if [ -n "$public_key" ]; then
  update_state="Pinned update public key configured"
  update_summary="Updates check the $channel channel with the pinned signing key."
else
  update_state="No update public key configured"
  update_summary="In-app updates are unavailable in this build."
fi

if [ -n "$package_manager" ]; then
  package_mode="package-managed:$package_manager"
else
  package_mode="self-managed"
fi

cat > "$appdir/usr/share/lapcraft/BUILD-INFO.txt" <<EOF
Channel: $channel
Version: $version
Build: $build
App ID: $app_id
Data folder: ~/.local/share/$data_dir_name
Config folder: ~/.config/$data_dir_name
Cache folder: ~/.cache/$data_dir_name
Update feed: $feed_url
Update key: $update_state
Package mode: $package_mode
EOF

if [ -n "$package_manager" ]; then
  printf '%s\n' "$package_manager" > "$doc_dir/package-manager"
fi

{
  printf '%s\n' '#!/bin/sh' 'set -eu' 'here=$(dirname "$(readlink -f "$0")")' 'export LD_LIBRARY_PATH="$here/usr/lib:${LD_LIBRARY_PATH:-}"'
  if [ -n "$package_manager" ]; then
    printf 'export LAPCRAFT_PACKAGE_MANAGER=%s\n' "$package_manager"
  fi
  printf '%s\n' 'exec "$here/usr/bin/lapcraft" "$@"'
} > "$appdir/AppRun"
chmod 755 "$appdir/AppRun"

cat > "$appdir/$app_id.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=$app_name
Comment=GT7 telemetry lap review
Exec=lapcraft
Icon=$app_id
Terminal=false
Categories=Game;Utility;
StartupWMClass=$app_id
X-AppImage-Version=$version
EOF

cp "$appdir/$app_id.desktop" "$appdir/usr/share/applications/$app_id.desktop"

image="$output_dir/$image_name"
rm -f "$image"
ARCH=x86_64 "$appimagetool" --no-appstream "$appdir" "$image"
test -f "$image"
printf 'APPIMAGE_SIZE %s\n' "$(du -h "$image" | awk '{print $1}')"
printf 'BUNDLED_LIBRARIES %s\n' "$(find "$lib_dir" -maxdepth 1 -type f | wc -l | tr -d ' ')"
printf 'BUILD_IDENTITY %s %s %s %s %s\n' "$channel" "$app_id" "$version" "$build" "$package_mode"
printf 'NOTICES %s\n' "$update_summary"
echo "$image"
