#!/usr/bin/env bash
# On Ubuntu 24.04 install build-essential, gcc-mingw-w64-x86-64-posix, nasm,
# pkg-config and git. Run this script from an empty directory to fetch sources,
# or from the extracted source archive to rebuild offline.
set -euo pipefail
ffmpeg=254f19d922331abe208bd4f0b7df0fb0d493fd4a # n8.0.4
x264=c24e06c2e184345ceb33eb20a15d1024d9fd3497
root=$PWD
jobs=$(nproc)

fetch() {
    git init -q "$1"
    git -C "$1" fetch --depth=1 "https://github.com/$2.git" "$3"
    git -C "$1" checkout -q --detach "$3"
}

if [[ ! -d FFmpeg ]]; then
    fetch FFmpeg FFmpeg/FFmpeg "$ffmpeg"
    fetch x264 mirror/x264 "$x264"
    cp "$0" "$(dirname "$0")/NOTICE.txt" .
    tar --exclude=.git -czf Redline-Encoder-Source.tar.gz FFmpeg x264 build-encoder.sh NOTICE.txt
fi

(
    cd x264
    ./configure --host=x86_64-w64-mingw32 --cross-prefix=x86_64-w64-mingw32- \
        --prefix="$root/prefix" --enable-static --disable-cli --disable-opencl \
        --bit-depth=8 --chroma-format=420
    make -j"$jobs" install
)
(
    cd FFmpeg
    export PKG_CONFIG_PATH="$root/prefix/lib/pkgconfig"
    ./configure --target-os=mingw32 --arch=x86_64 --enable-cross-compile \
        --cross-prefix=x86_64-w64-mingw32- --pkg-config=pkg-config --pkg-config-flags=--static \
        --disable-everything --disable-autodetect --enable-small --enable-static --disable-shared \
        --disable-debug --disable-doc --disable-ffprobe --disable-ffplay --disable-avdevice \
        --disable-network --enable-gpl --enable-libx264 --enable-encoder=libx264,aac \
        --enable-decoder=rawvideo,pcm_s16le,pcm_f32le,pcm_s32le,pcm_s24le \
        --enable-protocol=file,pipe --enable-demuxer=rawvideo,wav --enable-muxer=mp4 \
        --enable-filter=scale,format,aresample,aformat,fps,trim,atrim \
        --extra-cflags=-ffunction-sections --extra-ldflags="-static -Wl,--gc-sections"
    make -j"$jobs" ffmpeg.exe
)
mkdir -p bundle/assets/notices/ffmpeg
cp FFmpeg/ffmpeg.exe bundle/
cp NOTICE.txt FFmpeg/COPYING.GPLv2 FFmpeg/LICENSE.md x264/COPYING bundle/assets/notices/ffmpeg/
sha256sum bundle/ffmpeg.exe
