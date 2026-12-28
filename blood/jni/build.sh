#!/bin/sh
set -eu

MODE=${1:?usage: build.sh host|android OUT_DIR}
OUT=${2:?usage: build.sh host|android OUT_DIR}
DIR=$(CDPATH= cd -- "$(dirname "$0")" && pwd)
BLOOD_ROOT=$(CDPATH= cd -- "$DIR/.." && pwd)
PATH="$HOME/.blood/bin:$PATH"
export PATH BLOOD_TOOLCHAIN_AUTO=1

OUT_BLOOD="$OUT/liblapcraft_blood.so"
OUT_HUD="$OUT/liblapcraft_hud.so"
if [ "$MODE" = host ]; then
    TARGET=linux-x64
    NDK_CLANG=""
else
    TARGET=android-arm64
    NDK=${ANDROID_NDK_HOME:-${ANDROID_HOME:-/opt/android-sdk}/ndk/28.2.13676358}
    NDK_CLANG="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android29-clang"
    NDK_SYSROOT="$NDK/toolchains/llvm/prebuilt/linux-x86_64/sysroot"
fi

mkdir -p "$OUT"
(cd "$BLOOD_ROOT/telemetry" && blood build lapcraft.telemetry.lc_tel_abi_version --target "$TARGET" --emit cdylib -o "$OUT_BLOOD")
(cd "$BLOOD_ROOT/hud" && blood build lapcraft.hud.lc_hud_abi_version --target "$TARGET" --emit cdylib -o "$OUT_HUD")

if [ "$MODE" = host ]; then
    JAVA_HOME=${JAVA_HOME:-$(dirname "$(dirname "$(readlink -f "$(command -v javac)")")")}
    clang -shared -fPIC -O2 -I"$JAVA_HOME/include" -I"$JAVA_HOME/include/linux" \
        "$DIR/jni_shim.c" -L"$OUT" -llapcraft_blood -llapcraft_hud -Wl,-rpath,'$ORIGIN' \
        -o "$OUT/liblapcraft_blood_jni.so"
else
    "$NDK_CLANG" -shared -fPIC -O2 -I"$NDK_SYSROOT/usr/include" \
        "$DIR/jni_shim.c" -L"$OUT" -llapcraft_blood -llapcraft_hud -Wl,-rpath,'$ORIGIN' \
        -o "$OUT/liblapcraft_blood_jni.so"
fi
