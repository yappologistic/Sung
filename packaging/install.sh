#!/bin/bash
# Puts the program in place: ./install.sh [PREFIX], where PREFIX is ~/.local unless it is given.
# `./install.sh --remove [PREFIX]` takes the same files away again. Your library stays.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
remove=
if [ "${1:-}" = --remove ]; then
  remove=yes
  shift
fi
prefix=${1:-$HOME/.local}
case $prefix in
  /*) ;;
  *) echo "Name a full path, not $prefix" >&2; exit 1 ;;
esac
cd -- "$here"
# The desktop entry needs these quoted, which only the build from source does.
if [[ $prefix =~ [^A-Za-z0-9_./@:+-] ]]; then
  echo "The path may only have letters, digits and _ . / @ : + -" >&2
  exit 1
fi
find bin share -type f -print0 | while IFS= read -r -d '' file; do
  if [ -n "$remove" ]; then
    rm -f -- "$prefix/$file"
  else
    mode=644
    [ "$file" = bin/sung-next ] && mode=755
    install -D -m "$mode" -- "$file" "$prefix/$file"
  fi
done
entry=$prefix/share/applications/io.github.yappologistic.sung-next.desktop
if [ -n "$remove" ]; then
  rmdir -- "$prefix/share/licenses/sung-next" 2> /dev/null || true
  echo "Sung was removed from $prefix"
else
  # A desktop often starts programs without ~/.local/bin in its PATH.
  sed -i "s|^Exec=[^ ]*sung-next|Exec=$prefix/bin/sung-next|" "$entry"
  echo "Sung is at $prefix/bin/sung-next"
fi
if command -v update-desktop-database > /dev/null; then
  update-desktop-database "$prefix/share/applications" 2> /dev/null || true
fi
if command -v gtk-update-icon-cache > /dev/null; then
  gtk-update-icon-cache -f -t "$prefix/share/icons/hicolor" > /dev/null 2>&1 || true
fi
