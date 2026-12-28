#!/bin/bash
# Prints the words in a folder, and its pictures and film small and in base64, for whoever can read
# the log of a run and not what it kept. print.sh FOLDER
set -uo pipefail
cd "$1" || exit 1
small=$(mktemp -d)
for words in *.txt; do echo "== $words"; head -c 20000 "$words"; echo; done
for picture in *.png; do
  ffmpeg -loglevel error -y -i "$picture" -vf "scale='min(1280,iw)':-2" -q:v 5 "$small/${picture%.png}.jpg" </dev/null
done
for film in film.*; do
  ffmpeg -loglevel error -y -i "$film" -vf "fps=1/2,scale=480:-2,tile=6x9" -frames:v 1 -q:v 5 "$small/film.jpg" </dev/null
done
for picture in "$small"/*.jpg; do
  echo "== picture $(basename "$picture")"
  base64 <"$picture" | tr -d '\r\n' | fold -w 4000
  echo
  echo "== end"
done
