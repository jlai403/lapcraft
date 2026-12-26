#!/bin/sh
set -eu

if [ "$#" -ne 3 ]; then
  echo "usage: $0 <arch> <prefix> <work-dir>" >&2
  exit 2
fi

arch=$1
prefix=$2
work=$3
version=7.1.1
source_dir="$work/ffmpeg-$version"

case "$arch" in
  arm64)
    ffmpeg_arch=arm64
    cc_arch="-arch arm64"
    ;;
  x86_64)
    ffmpeg_arch=x86_64
    cc_arch="-arch x86_64"
    ;;
  *)
    echo "unsupported arch: $arch" >&2
    exit 2
    ;;
esac

if ls "$prefix"/lib/libavcodec*.dylib >/dev/null 2>&1; then
  echo "FFmpeg already built at $prefix"
  exit 0
fi

mkdir -p "$work" "$prefix"

if [ ! -d "$source_dir" ]; then
  archive="$work/ffmpeg-$version.tar.xz"
  curl -fsSL "https://ffmpeg.org/releases/ffmpeg-$version.tar.xz" -o "$archive"
  tar -xf "$archive" -C "$work"
fi

cd "$source_dir"
cross_flags=""
if [ "$arch" != "$(uname -m)" ]; then
  cross_flags="--enable-cross-compile --host-cc=clang"
fi
./configure \
  $cross_flags \
  --prefix="$prefix" \
  --arch="$ffmpeg_arch" \
  --target-os=darwin \
  --cc="clang $cc_arch" \
  --cxx="clang++ $cc_arch" \
  --ld="clang $cc_arch" \
  --extra-cflags="$cc_arch -mmacosx-version-min=13.0" \
  --extra-ldflags="$cc_arch -mmacosx-version-min=13.0" \
  --disable-everything \
  --disable-programs \
  --disable-doc \
  --disable-network \
  --disable-autodetect \
  --disable-avdevice \
  --disable-avfilter \
  --disable-postproc \
  --disable-x86asm \
  --enable-shared \
  --disable-static \
  --enable-videotoolbox \
  --enable-decoder=h264 \
  --enable-decoder=hevc \
  --enable-decoder=aac \
  --enable-encoder=h264_videotoolbox \
  --enable-encoder=hevc_videotoolbox \
  --enable-encoder=aac \
  --enable-demuxer=mov \
  --enable-demuxer=matroska \
  --enable-muxer=mp4 \
  --enable-muxer=mov \
  --enable-muxer=ipod \
  --enable-protocol=file \
  --enable-parser=h264 \
  --enable-parser=hevc \
  --enable-parser=aac \
  --enable-bsf=h264_mp4toannexb \
  --enable-bsf=hevc_mp4toannexb \
  --enable-bsf=aac_adtstoasc

make -j"$(sysctl -n hw.ncpu)"
make install
mkdir -p "$prefix/share/licenses"
if [ -f COPYING.LGPLv2.1 ]; then
  cp COPYING.LGPLv2.1 "$prefix/share/licenses/FFmpeg-COPYING.LGPLv2.1"
fi
