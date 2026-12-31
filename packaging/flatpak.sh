#!/bin/bash
# Makes a bundle for Flatpak of a tarball that tarball.sh has made: flatpak.sh DIRECTORY TARBALL
# It needs flatpak-builder, and the runtime and the SDK that the manifest names; what is missing of
# those comes from Flathub. The tarball is for the kind of computer that this runs on.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
to=${1:?name a directory for the bundle}
tarball=${2:?name the tarball}
id=io.github.yappologistic.sung-next
name=$(basename -- "$tarball" .tar.gz)
[[ $name == *-linux-$(uname -m) ]] || { echo "$tarball is not for $(uname -m)" >&2; exit 1; }
# One commit for all systems.
commit=$(sed -n 's/^ *commit: //p' "$here/flatpak/$id.yml")
grep -q "quickjs $commit\$" "$here/helpers.sh" || { echo "helpers.sh has another QuickJS" >&2; exit 1; }

mkdir -p -- "$to"
to=$(cd -- "$to" && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir "$work/sung"
tar -xf "$tarball" -C "$work/sung" --strip-components 1
cp "$here"/flatpak/* "$here/python.txt" "$work/"
flathub=https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak remote-add --user --if-not-exists flathub "$flathub"
(
  cd "$work"
  flatpak-builder --user --install-deps-from=flathub --disable-rofiles-fuse --repo=repo app "$id.yml"
)
# With the address of Flathub in it, whoever installs it gets the runtime too.
flatpak build-bundle --runtime-repo="$flathub" "$work/repo" "$to/$name.flatpak" "$id" stable
echo "$to/$name.flatpak"
