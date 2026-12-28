#!/bin/bash
# Builds the programs that Sung starts, for systems that have none of their own:
# helpers.sh windows|macos x86_64|aarch64 DIRECTORY
#
# ffmpeg and ffprobe can do what Sung asks of them and nothing else: read files and pipes, never the
# network. qjs runs the JavaScript that yt-dlp cannot do without. All are one file each, so they
# start fast. A commit names its whole content, so nothing else is needed to know the source is right.
set -euo pipefail

system=${1:?windows or macos}
machine=${2:?x86_64 or aarch64}
to=${3:?a directory for the programs}
mkdir -p -- "$to"
to=$(cd -- "$to" && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
prefix=$work/prefix
mkdir -p "$prefix/lib/pkgconfig" "$prefix/include"
jobs=$(getconf _NPROCESSORS_ONLN)

case $system in
  windows)
    # llvm-mingw or the mingw-w64 of a distribution, whichever is on the PATH.
    tool=$machine-w64-mingw32-
    cc=("${tool}gcc") ar=${tool}ar ranlib=${tool}ranlib strip=${tool}strip windres=${tool}windres
    ending=.exe target=mingw32 meson_system=windows
    linking=(-static "-Wl,--gc-sections")
    ;;
  macos)
    arch=$machine
    [ "$machine" = aarch64 ] && arch=arm64
    # The oldest macOS that Sung itself runs on.
    export MACOSX_DEPLOYMENT_TARGET=13.0
    cc=(clang -arch "$arch") ar=ar ranlib=ranlib strip=strip windres=false
    ending='' target=darwin meson_system=darwin
    linking=("-Wl,-dead_strip")
    ;;
  *) echo "Not $system" >&2; exit 1 ;;
esac

# Fetches one commit: source NAME ADDRESS COMMIT
source_of() {
  git init --quiet "$work/$1"
  git -C "$work/$1" fetch --quiet --depth 1 "$2" "$3"
  git -C "$work/$1" config sung.address "$2"
  git -C "$work/$1" -c advice.detachedHead=false checkout --quiet FETCH_HEAD
}

# Has the licence of a source go along with what is made of it: licence NAME FILE
licence() {
  mkdir -p "$to/licences"
  {
    echo "$(git -C "$work/$1" config sung.address) at $(git -C "$work/$1" rev-parse HEAD),"
    echo "built by packaging/helpers.sh in Sung's own source, https://github.com/yappologistic/sung."
    echo
    cat "$work/$1/$2"
  } > "$to/licences/$1"
}

# zlib 1.4, for PNG pictures. macOS has it.
if [ "$system" = windows ]; then
  source_of zlib https://github.com/madler/zlib 99623ef7097352da7993ba614161fd6a311e046e
  (
    cd "$work/zlib"
    "${cc[@]}" -O2 -ffunction-sections -c adler32.c crc32.c inffast.c inflate.c inftrees.c uncompr.c zutil.c
    "$ar" rcs "$prefix/lib/libz.a" ./*.o
    "$ranlib" "$prefix/lib/libz.a"
    cp zlib.h zconf.h "$prefix/include"
  )
  licence zlib LICENSE
fi

# dav1d 1.6.0, for covers and videos in AV1, which ffmpeg cannot decode by itself.
source_of dav1d https://github.com/videolan/dav1d fea5342874fecce9020b0580073962b1e4999b15
quoted=$(printf ", '%s'" "${cc[@]}")
cat > "$work/cross.txt" << END
[binaries]
c = [${quoted#, }]
ar = '$ar'
strip = '$strip'
windres = '$windres'
[host_machine]
system = '$meson_system'
cpu_family = '$machine'
cpu = '$machine'
endian = 'little'
END
meson setup "$work/dav1d/build" "$work/dav1d" --cross-file "$work/cross.txt" --prefix "$prefix" --libdir lib \
  --buildtype release --default-library static -Denable_tools=false -Denable_tests=false -Dlogging=false
meson install -C "$work/dav1d/build" --quiet
licence dav1d COPYING

# FFmpeg 9.1.
list() { tr -s ' \n' ',,' <<< "$*" | sed 's/^,//; s/,$//'; }
# Every way a file of music is kept: those that Sung takes for music, and what a music server may
# hand over as it is.
sound_files="aac ac3 aiff amr ape asf au caf dsf dts eac3 flac iff matroska mov mp3 mpc mpc8 mpegts ogg
  pcm_s16le shorten tak truehd tta w64 wav wv"
sound="aac aac_latm ac3 alac amrnb amrwb ape atrac3 atrac3p dca dsd_lsbf dsd_lsbf_planar dsd_msbf
  dsd_msbf_planar eac3 flac gsm gsm_ms mlp mp1float mp2float mp3float mpc7 mpc8 opus qcelp qdm2 ralf
  shorten speex tak truehd tta vorbis wavpack wmalossless wmapro wmav1 wmav2 wmavoice
  adpcm_ima_qt adpcm_ima_wav adpcm_ms pcm_alaw pcm_bluray pcm_dvd pcm_f16le pcm_f24le pcm_f32be pcm_f32le
  pcm_f64be pcm_f64le pcm_mulaw pcm_s16be pcm_s16be_planar pcm_s16le pcm_s16le_planar pcm_s24be pcm_s24le
  pcm_s24le_planar pcm_s32be pcm_s32le pcm_s32le_planar pcm_s64be pcm_s64le pcm_s8 pcm_s8_planar pcm_u8"
# Covers, also those that move and those inside of songs, and videos.
picture_files="gif webp_anim image2 image_bmp_pipe image_gif_pipe image_jpeg_pipe image_png_pipe image_tiff_pipe
  image_webp_pipe"
pictures="bmp gif h264 hevc libdav1d mjpeg mpeg4 png tiff vp8 vp9 webp webp_anim"
parsers="aac aac_latm ac3 av1 bmp dca flac gif h264 hevc mjpeg mlp mpeg4video mpegaudio opus png vorbis vp8 vp9
  webp"
# What Sung names, then what ffmpeg puts in by itself: for another format, for pictures that lie on
# their side, and for -ss and -t.
filters="aformat anullsrc aresample asetrate atempo crop ebur128 format fps premultiply scale xstack
  anull atrim hflip null rotate transpose trim vflip"

source_of ffmpeg https://github.com/FFmpeg/FFmpeg 74e4393595cf2b5857f0da925c4e0dd74ea306e5
options=(
  --prefix="$prefix" --cc="${cc[*]}" --ar="$ar" --ranlib="$ranlib" --strip="$strip" --windres="$windres"
  --enable-cross-compile --arch="$machine" --target-os="$target"
  --pkg-config=pkg-config --pkg-config-flags=--static
  --extra-cflags="-I$prefix/include -ffunction-sections -fdata-sections"
  --extra-ldflags="-L$prefix/lib ${linking[*]}"
  --disable-autodetect --disable-debug --disable-doc --disable-ffplay --disable-network
  --disable-everything --enable-zlib --enable-libdav1d
  --enable-protocol="file,pipe" --enable-indev=lavfi
  --enable-demuxer="$(list "$sound_files $picture_files")"
  --enable-decoder="$(list "$sound $pictures")"
  --enable-parser="$(list "$parsers")"
  --enable-filter="$(list "$filters")"
  --enable-encoder="mjpeg,pcm_f32le,pcm_s16le,rawvideo,wrapped_avframe"
  --enable-muxer="image2pipe,null,pcm_f32le,rawvideo"
  --enable-bsf="aac_adtstoasc,extract_extradata,h264_mp4toannexb,hevc_mp4toannexb,vp9_superframe_split"
)
(
  cd "$work/ffmpeg"
  export PKG_CONFIG_LIBDIR=$prefix/lib/pkgconfig
  ./configure "${options[@]}" || { tail -n 40 ffbuild/config.log; exit 1; }
  make -s -j "$jobs"
)
licence ffmpeg COPYING.LGPLv2.1
for program in ffmpeg ffprobe; do
  "$strip" -o "$to/$program$ending" "$work/ffmpeg/$program$ending"
done

# QuickJS-ng 0.19.0.
source_of quickjs https://github.com/quickjs-ng/quickjs 1be9d97be830a174ac53ff64fa3d819d264c62df
defines=(-D_GNU_SOURCE -DQUICKJS_NG_BUILD)
if [ "$system" = windows ]; then
  defines+=(-DWIN32_LEAN_AND_MEAN -D_WIN32_WINNT=0x0A00)
  # Its scripts go deeper than the usual stack.
  linking+=("-Wl,--stack,8388608" -lpthread)
fi
(
  cd "$work/quickjs"
  "${cc[@]}" -std=gnu11 -O2 -w -funsigned-char -ffunction-sections "${defines[@]}" -I. -o "$to/qjs$ending" \
    dtoa.c libregexp.c libunicode.c quickjs.c quickjs-libc.c qjs.c gen/repl.c gen/standalone.c -lm "${linking[@]}"
)
licence quickjs LICENSE
"$strip" "$to/qjs$ending"
ls -l "$to"
