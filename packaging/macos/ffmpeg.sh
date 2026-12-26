#!/bin/bash
# Faqat audio uchun kichik ffmpeg (LGPL): Apple Silicon + Intel, bitta fayl.  ./ffmpeg.sh <chiqish fayli>
set -euo pipefail
VER=8.0
OUT=$1
W=$(mktemp -d)
curl -fsSL --retry 3 "https://ffmpeg.org/releases/ffmpeg-$VER.tar.xz" | tar xJ -C "$W"
for A in arm64 x86_64; do
  mkdir -p "$W/$A" && cd "$W/$A"
  X=""; [ $A = x86_64 ] && X="--disable-x86asm"
  "$W/ffmpeg-$VER/configure" --enable-cross-compile --target-os=darwin --arch=$A \
    --cc="clang -arch $A -mmacosx-version-min=11.0" --host-cc=clang $X \
    --disable-autodetect --disable-doc --disable-debug --disable-ffplay --disable-ffprobe --disable-avdevice \
    --disable-encoders --enable-encoder=flac,aac,pcm_s16le,pcm_f32le \
    --disable-filters --enable-filter=aresample,aformat,anull,atrim,volume >configure.log || { tail -20 configure.log ffbuild/config.log; exit 1; }
  make -j"$(sysctl -n hw.ncpu)" ffmpeg >make.log 2>&1 || { tail -40 make.log; exit 1; }
done
lipo -create -output "$OUT" "$W/arm64/ffmpeg" "$W/x86_64/ffmpeg"
strip "$OUT"
cp "$W/ffmpeg-$VER/COPYING.LGPLv2.1" "$(dirname "$OUT")/ffmpeg-LICENSE.txt"
