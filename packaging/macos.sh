#!/bin/bash
# Builds Sung for the Mac it runs on and packs it as a disk image: macos.sh HELPERS DIRECTORY
# HELPERS is what helpers.sh and python.sh made, the second in `python` in it.
set -euo pipefail
helpers=$(cd -- "${1:?the directory of the helpers}" && pwd)
mkdir -p -- "${2:?a directory for the package}"
to=$(cd -- "$2" && pwd)
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
machine=$(rustc -vV | sed -n 's/^host: \([^-]*\)-.*/\1/p')
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

MACOSX_DEPLOYMENT_TARGET=13.0 cargo build --release --locked -p sung-app
# https://developer.apple.com/documentation/bundleresources/placing-content-in-a-bundle
inside=$work/image/Sung.app/Contents
mkdir -p "$inside/MacOS" "$inside/Helpers" "$inside/Resources"
cp target/release/sung-rs "$inside/MacOS/Sung"
cp "$helpers"/{ffmpeg,ffprobe,qjs} "$inside/Helpers"
cp -R "$helpers/python" "$inside/Resources/python"
sed "s/VERSION/$version/" packaging/Info.plist > "$inside/Info.plist"
cp packaging/sung.icns LICENSE "$inside/Resources"
rm -rf "$inside/Resources/python/licences"
cargo xtask licences "$inside/Resources/LICENSES.txt" "$helpers/licences" "$helpers/python/licences"

# Signed by nobody, which Apple's processors want at least. From the inside out: a signature covers
# those within.
find "$inside/Helpers" "$inside/Resources/python" -type f \
  \( -name '*.so' -o -name '*.dylib' -o -perm -u+x \) -exec codesign --force --sign - {} +
codesign --force --sign - "$work/image/Sung.app"
codesign --verify --deep --strict "$work/image/Sung.app"

ln -s /Applications "$work/image/Applications"
# The system may be looking at the new files itself. Then this fails with "Resource busy", and works
# a moment later.
tries=0
until hdiutil create -ov -volname Sung -srcfolder "$work/image" -fs HFS+ -format ULMO \
  "$to/sung-next-$version-macos-$machine.dmg"; do
  tries=$((tries + 1))
  [ "$tries" -lt 5 ] || exit 1
  sleep 10
done
ls -l "$to"
