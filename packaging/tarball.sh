#!/bin/bash
# Builds the program and packs it with an installer: tarball.sh DIRECTORY
# Whoever unpacks it needs no compiler. It runs where glibc is as new as here, or newer.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
to=${1:?name a directory for the archive}
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
name=sung-next-$version-linux-$(uname -m)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cargo xtask install --prefix /usr --destdir "$work/stage"
mkdir -p -- "$to" "$work/$name"
mv -- "$work"/stage/usr/* "$work/$name/"
install -m755 packaging/install.sh "$work/$name/install.sh"
cp README.md "$work/$name/"
tar -C "$work" --owner=0 --group=0 --sort=name -czf "$to/$name.tar.gz" "$name"
echo "$to/$name.tar.gz"
