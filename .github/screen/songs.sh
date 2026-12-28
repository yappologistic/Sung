#!/bin/bash
# Makes a small music library in the folder that is named: three albums with covers, in the
# formats people have.
set -euo pipefail
to=$1
make() {
  local album=$1 artist=$2 colours=$3 kind=$4 tone=$5; shift 5
  mkdir -p "$to/$artist/$album"
  ffmpeg -nostdin -loglevel error -y -f lavfi -i "gradients=s=600x600:$colours:n=2:d=1:speed=0.01" \
    -frames:v 1 "$to/$artist/$album/cover.jpg"
  local number=0
  for title in "$@"; do
    number=$((number + 1))
    ffmpeg -nostdin -loglevel error -y \
      -f lavfi -i "sine=f=$((tone + 40 * number)):d=60,volume=0.5" \
      -metadata title="$title" -metadata artist="$artist" -metadata album="$album" \
      -metadata track="$number" -metadata date=2024 -ac 2 "$to/$artist/$album/0$number $title.$kind"
  done
}
make "Morning Glass" "The Test Tones" "c0=0xff8a65:c1=0x5e35b1" flac 220 "First Light" "Slow Window" "Clear"
make "Night Drive" "Sine & Friends" "c0=0x00acc1:c1=0x1a237e" mp3 330 "Headlights" "Überholspur" "Home Late"
make "夜のうた" "静かな波" "c0=0x66bb6a:c1=0xfdd835" m4a 440 "海辺" "Little Boat"
