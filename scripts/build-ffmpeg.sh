#!/usr/bin/env bash
set -euo pipefail
toolchain="$(realpath "$1")"
source_dir="$(realpath "$2")"
export PATH="$toolchain/bin:$PATH"
mkdir -p "$3"
cd "$3"
"$source_dir/configure" \
  --target-os=mingw32 --arch=x86_64 --enable-cross-compile \
  --cross-prefix=x86_64-w64-mingw32- --cc=x86_64-w64-mingw32-clang \
  --disable-everything --disable-autodetect --disable-network --disable-doc \
  --disable-debug "${SREZ_X86ASM:---disable-x86asm}" --disable-ffplay --disable-ffprobe \
  --enable-ffmpeg --enable-avdevice --enable-avfilter --enable-swscale --enable-swresample \
  --enable-d3d11va --enable-mediafoundation \
  --enable-indev=gdigrab,lavfi \
  --enable-protocol=file,pipe \
  --enable-demuxer=mov,wav,lavfi \
  --enable-muxer=mp4,gif,image2pipe,rawvideo,null,wav \
  --enable-decoder=h264,aac,pcm_s16le,pcm_f32le,mpeg4,rawvideo,bmp,wrapped_avframe \
  --enable-parser=h264,aac \
  --enable-encoder=h264_mf,aac,gif,rawvideo,mpeg4,wrapped_avframe \
  --enable-filter=ddagrab,scale_d3d11,hwdownload,format,scale,pad,fps,palettegen,paletteuse,split,trim,setpts,amix,apad,aresample,aformat,anull,null,atrim,asetpts,transpose,hflip,vflip \
  --enable-bsf=extract_extradata,mov2textsub,h264_mp4toannexb
make -j"${SREZ_BUILD_JOBS:-8}" ffmpeg.exe
