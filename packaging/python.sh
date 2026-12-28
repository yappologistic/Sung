#!/bin/bash
# Puts together the Python that Sung starts, for systems that have none of their own:
# python.sh windows|macos x86_64|aarch64 DIRECTORY
#
# It runs on the kind of computer it is for. What Sung never imports is left out, and what is left is
# compiled, which starts faster and takes half the room.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)

# https://github.com/astral-sh/python-build-standalone, which is what uv installs.
version=3.15.3 build=20261215
case ${1:?windows or macos}-${2:?x86_64 or aarch64} in
  macos-aarch64) sum=84b278fa787bc1df60ca98b94e717170ac663718e63e0babaa5777d152578646 ;;
  macos-x86_64) sum=db6b7cd50c3ef04829f2d188d1ca78c4c3a5779f3dc9818229d83d08686ad198 ;;
  windows-aarch64) sum=a42d463c7183f29fcdcacae8ffec343afd54d2479e0e756e60dae9b54e223254 ;;
  windows-x86_64) sum=54093039080d089b12c3f769ce81cbe7f5b1508de1b228acd9f336d5d41d01ae ;;
  *) echo "Not $1 on $2" >&2; exit 1 ;;
esac
to=${3:?a directory for it}
[ "$1" = macos ] && triple=$2-apple-darwin || triple=$2-pc-windows-msvc
name=cpython-$version+$build-$triple-install_only_stripped.tar.gz
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
curl --fail --silent --show-error --location --retry 5 --output "$work/$name" \
  "https://github.com/astral-sh/python-build-standalone/releases/download/$build/$name"
(cd "$work" && echo "$sum  $name" | if type sha256sum > /dev/null 2>&1; then sha256sum --check; else shasum -a 256 --check; fi)
tar -xzf "$work/$name" -C "$work"
rm -rf -- "$to"
mkdir -p -- "$(dirname -- "$to")"
mv -- "$work/python" "$to"
cd -- "$to"
to=$PWD

# What it is made of, but for what is left out below.
git init --quiet "$work/about"
git -C "$work/about" fetch --quiet --depth 1 https://github.com/astral-sh/python-build-standalone \
  e71e6429170678ded6b7c5033cb9a71254df6260
mkdir licences
for part in cpython bzip2 expat libedit libffi liblzma libuuid mpdecimal ncurses openssl-3 zlib-ng zlib zstd; do
  git -C "$work/about" show "FETCH_HEAD:LICENSE.$part.txt" > "licences/python-$part"
done

if [ "$1" = macos ]; then
  python=bin/python3.15 library=lib/python3.15 native=lib/python3.15/lib-dynload
else
  python=python.exe library=Lib native=DLLs
fi
"./$python" -m pip install --quiet --disable-pip-version-check --no-compile --no-deps --only-binary :all: \
  --require-hashes --requirement "$(cygpath -m "$here/python.txt" 2> /dev/null || echo "$here/python.txt")"

# Windows of its own, its tests and tools for whoever writes in it, and a database.
(
  cd "$library"
  rm -rf ensurepip idlelib lib2to3 pydoc_data site-packages/pip site-packages/pip-*.dist-info sqlite3 \
    test tkinter turtledemo venv turtle.py config-*
  rm -rf site-packages/*.data
)
rm -rf include libs Scripts share tcl pythonw.exe \
  lib/libtcl* lib/libtk* lib/tcl* lib/tk* lib/thread* lib/itcl* lib/pkgconfig \
  "$native"/_ctypes_test* "$native"/_sqlite3* "$native"/_test* "$native"/_tkinter* "$native"/sqlite3* \
  "$native"/tcl* "$native"/tk* "$native"/xxlimited* "$native"/*.lib
if [ "$1" = macos ]; then
  # Only the program itself is started, and by this name.
  find bin -mindepth 1 ! -name python3.15 -exec rm -rf {} +
  mv bin/python3.15 bin/python3
  # The same once more, for programs that have Python inside.
  [[ $(otool -L bin/python3) == *libpython* ]] || rm -f lib/libpython*
  python=bin/python3
fi
"./$python" -m compileall -q -b -f -j 0 "$library"
find "$library" -name '*.py' -delete
find "$library" -name __pycache__ -prune -exec rm -rf {} +
"./$python" -I -B -c 'import yt_dlp.extractor.youtube, yt_dlp_ejs, ytmusicapi, ssl, socks, zipfile'
