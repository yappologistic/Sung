#!/bin/bash
# Installs Sung from its disk image as a person does, and starts it, or uses it for pictures if there
# is a folder for them: mac.sh DISK_IMAGE VERSION [FOLDER_FOR_PICTURES]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
disk=$(mktemp -d)
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$disk" "$1"
[ "$(readlink "$disk/Applications")" = /Applications ]
cp -R "$disk/Sung.app" /Applications/
hdiutil detach -quiet "$disk"
inside=/Applications/Sung.app/Contents
codesign --verify --deep --strict /Applications/Sung.app
plutil -lint "$inside/Info.plist"
[ "$("$inside/MacOS/Sung" --version)" = "Sung $2" ]
# Everything that is to run on the oldest system it is meant for.
for program in "$inside/MacOS/Sung" "$inside"/Helpers/* "$inside/Resources/python/bin/python3"; do
  oldest=$(vtool -show-build "$program" | awk '/minos|^ *version/ { print $2; exit }')
  echo "$program: macOS $oldest"
  [ "${oldest%%.*}" -le 13 ]
  # Nothing that only the computer has on which it was built.
  if otool -L "$program" | tail -n +2 | grep -v -E '^\s+(/usr/lib/|/System/|@)'; then exit 1; fi
done
bash "$here/helpers.sh" "$inside/Helpers" "$inside/Resources/python/bin/python3"
du -sk /Applications/Sung.app
wc -c "$1" "$inside/MacOS/Sung"

if [ -n "${3-}" ]; then exec bash "$here/../screen/mac.sh" /Applications/Sung.app "$3"; fi
# It opens, and what its window needs is there.
open /Applications/Sung.app --stderr "$RUNNER_TEMP/stderr.txt"
sleep 8
pgrep -x Sung || { cat "$RUNNER_TEMP/stderr.txt"; ls ~/Library/Logs/DiagnosticReports; exit 1; }
[ -f ~/Library/Application\ Support/Sung/library.db ]
osascript -e 'quit app "Sung"'
sleep 3
! pgrep -x Sung
