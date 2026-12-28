#!/bin/bash
# Uses Sung on the screen of a Mac as somebody would who starts it for the first time, and keeps
# pictures and a film of it. mac.sh THE.app FOLDER_FOR_PICTURES
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
app=$1 out=$2
mkdir -p "$out"
work=$(mktemp -d)
songs="$HOME/Music/Test"
failed=0
bash "$here/songs.sh" "$songs"
swiftc -O -o "$work/hand" "$here/hand.swift" 2>"$out/swiftc.txt" || { cat "$out/swiftc.txt"; exit 1; }

hand() { "$work/hand" "$@" || { echo "FAILED: $*"; failed=1; }; }
see() { sleep "${2:-1.5}"; screencapture -x "$out/$1.png"; }
# One that does not answer is ended.
sung() { perl -e 'alarm 20; exec @ARGV' "$app/Contents/MacOS/Sung" "$@"; }
# The memory as the Activity Monitor counts it, and what it is used for.
weigh() {
  footprint "$(pgrep -x Sung)" | head -40 >"$out/$1.txt"
  ps -o rss,%cpu,command -p "$(pgrep -x Sung)" | cat - "$out/$1.txt"
}
# What plays, as whoever asks on the command line is told it.
expect() {
  local told
  for _ in $(seq 20); do
    told=$(sung --status)
    if [[ $told == *"$2"* ]]; then echo "ok: $1"; return; fi
    sleep 0.5
  done
  echo "FAILED: $1: no $2 in $told"
  failed=1
}

system_profiler SPDisplaysDataType SPAudioDataType >"$out/machine.txt" 2>&1
sw_vers >>"$out/machine.txt"
screencapture -v -V 100 -x "$out/film.mov" >/dev/null 2>&1 &
open -a "$app" --stderr "$out/stderr.txt"
see 01-first-start 6
"$work/hand" tree >/dev/null
sleep 1
"$work/hand" tree >"$out/tree.txt"

hand press "Add music folders"
hand press "Add folder"
sleep 2
hand key cmd+shift+g
sleep 1
hand type "$songs"
see 02-folder-dialog
hand key enter
sleep 1
hand key enter
see 03-folder-added 4
hand press Done
sleep 1
hand press Next
see 04-looks
hand press Next
sleep 1
"$work/hand" press Done
see 05-home 3
hand key cmd+3
see 06-library
hand press "This computer"
sleep 1
hand press Songs
sleep 1
hand press "First Light"
expect "a song plays" '"First Light"'
see 07-plays 3
# What the system itself says, as the menu bar shows it. It tells only its own programs.
osascript -l JavaScript -e '
  $.NSBundle.bundleWithPath("/System/Library/PrivateFrameworks/MediaRemote.framework").load
  const request = $.NSClassFromString("MRNowPlayingRequest")
  ObjC.unwrap(request.localNowPlayingItem.nowPlayingInfo.description)' >"$out/controls.txt" 2>&1
cat "$out/controls.txt"
hand key cmd+right
expect "the next one plays" '"Headlights"'
hand key cmd+j
see 08-now-playing 3
hand key cmd+j
hand key cmd+l
see 09-queue
hand key cmd+shift+m
see 10-mini 3
hand key cmd+shift+m
sleep 2
hand key cmd+,
see 11-settings 2
osascript -e 'tell application "System Events" to tell process "Sung" to click menu item "About Sung" of menu 1 of menu bar item "Sung" of menu bar 1' >/dev/null || failed=1
see 11-about
hand key cmd+w
sung --play-pause
expect "it pauses from outside" '"paused"'
sung --play-pause
hand key cmd+w
see 12-closed 3
expect "it plays on without a window" '"playing"'
weigh closed
open -a "$app"
see 13-back 3
weigh open
hand key cmd+w
sleep 2
sung --quit
if pgrep -x Sung; then echo "FAILED: it does not end without a window"; failed=1; fi
open -a "$app"
sleep 5
hand key cmd+q
sleep 3
if pgrep -x Sung; then echo "FAILED: it does not quit"; failed=1; fi
open -a "$app"
see 14-again 5
expect "the queue is kept" '"Headlights"'
osascript -e 'quit app "Sung"'
sleep 2
wait
# Who asked for the largest pieces of its memory. Keeping note of that takes memory, too, so this
# comes after it was weighed.
open -a "$app" --env MallocStackLogging=1
sleep 15
sudo malloc_history "$(pgrep -x Sung)" -allBySize 2>&1 | grep bytes | head -12 | cut -c1-3000 >"$out/pieces.txt"
osascript -e 'quit app "Sung"'
sleep 2
ls -la ~/Library/Logs/DiagnosticReports 2>/dev/null | grep -i sung && failed=1
exit $failed
