#!/bin/bash
# Installs the bundle for Flatpak as a person does, and uses what is in it: flatpak.sh BUNDLE VERSION
# It needs flatpak and weston, a bus for the session and a folder in XDG_RUNTIME_DIR.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
id=io.github.yappologistic.sung-next
flatpak install --user -y --noninteractive "$1"
sung() { flatpak run "$id" "$@"; }
[ "$(sung --version)" = "Sung $2" ]
flatpak info --user --show-permissions "$id"
flatpak info --user --show-size "$id"

# The same as for the other systems, whose helpers stand together in one folder.
flatpak run --command=bash "$id" -c "mkdir /tmp/helpers
ln -s /usr/bin/ffmpeg /usr/bin/ffprobe /app/bin/qjs /tmp/helpers
set -- /tmp/helpers /usr/bin/python3
$(< "$here/helpers.sh")"

# It opens, answers over the bus through the sandbox, and ends when it is asked to.
weston --backend=headless --socket=wayland-9 --idle-time=0 > weston.txt 2>&1 &
trap 'kill %1' EXIT
for _ in {1..20}; do [ -S "$XDG_RUNTIME_DIR/wayland-9" ] || sleep 0.5; done
WAYLAND_DISPLAY=wayland-9 sung > stderr.txt 2>&1 &
sung=$!
said=
for _ in {1..30}; do
  sleep 1
  said=$(sung --status 2> /dev/null)
  [[ $said != *'"closed"'* ]] && break
done
echo "$said"
[[ $said == '{"status":"stopped"'* ]] || { cat weston.txt stderr.txt; exit 1; }
[ -f ~/.var/app/$id/data/sung-next/library.db ]
sung --quit
wait "$sung"
