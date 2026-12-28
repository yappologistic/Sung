#!/bin/bash
# Builds Sung for the Windows it runs on, in Git's shell, and packs it as an installer and as a
# folder to be put anywhere: windows.sh HELPERS DIRECTORY
# HELPERS is what helpers.sh and python.sh made, the second in `python` in it.
set -euo pipefail
helpers=$(cd -- "${1:?the directory of the helpers}" && pwd)
mkdir -p -- "${2:?a directory for the packages}"
to=$(cd -- "$2" && pwd)
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
machine=$(rustc -vV | sed -n 's/^host: \([^-]*\)-.*/\1/p')
name=sung-next-$version-windows-$machine
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

cargo build --release --locked -p sung-app
mkdir "$work/Sung"
cp target/release/sung-rs.exe "$work/Sung/Sung.exe"
cp -R "$helpers" "$work/Sung/helpers"
cargo xtask licences "$(cygpath -m "$work/Sung/LICENSES.txt")" \
  "$(cygpath -m "$helpers/licences")" "$(cygpath -m "$helpers/python/licences")"
rm -rf "$work/Sung/helpers/licences" "$work/Sung/helpers/python/licences"
cp LICENSE "$work/Sung/LICENSE.txt"

(cd "$work" && 7z a -bso0 -mx=9 "$(cygpath -w "$to/$name.zip")" Sung)
kind=x64compatible
[ "$machine" = aarch64 ] && kind=arm64
MSYS2_ARG_CONV_EXCL='*' "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" /Qp "/DVersion=$version" "/DMachine=$kind" \
  "/DFolder=$(cygpath -w "$work/Sung")" "/DOut=$(cygpath -w "$to")" "/DName=$name-setup" 'packaging\sung.iss'
ls -l "$to"
