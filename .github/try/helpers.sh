#!/bin/bash
# Whether the programs that Sung brings along do their work where nothing else is installed:
# helpers.sh DIRECTORY PYTHON
set -euo pipefail
helpers=$1 python=$2
work=$(mktemp -d)
cd "$work"
# Nothing on the PATH, and nothing that a developer may have set.
alone() { env -i SYSTEMROOT="${SYSTEMROOT:-}" TEMP="$work" TMPDIR="$work" PATH=/nowhere "$@"; }

alone "$python" -I -B - << 'END'
import math, struct, wave
with wave.open("tone.wav", "wb") as file:
    file.setnchannels(1), file.setsampwidth(2), file.setframerate(48_000)
    file.writeframes(b"".join(struct.pack("<h", int(9000 * math.sin(n / 17))) for n in range(48_000)))
END
bytes=$(alone "$helpers/ffmpeg" -v error -i file:tone.wav -f f32le -ac 2 - | wc -c)
[ "$bytes" -eq 384000 ] || { echo "$bytes bytes of sound instead of 384000"; exit 1; }
alone "$helpers/ffprobe" -v error -show_format -of json file:tone.wav | grep '"duration": "1.0'

QJS=$helpers/qjs
[ -f "$QJS" ] || QJS=$QJS.exe
alone QJS="$QJS" "$python" -I -B - << 'END'
import os, sys
import yt_dlp, yt_dlp.extractor.youtube, yt_dlp_ejs, ytmusicapi
import certifi, requests, socks
from yt_dlp.utils._jsruntime import QuickJsRuntime
runtime = QuickJsRuntime(os.environ["QJS"]).info
print("Python", sys.version)
print("yt-dlp", yt_dlp.version.__version__, runtime)
assert runtime.supported
# That it can speak to servers in secret and knows whom to believe.
requests.get("https://pypi.org/pypi/yt-dlp-ejs/json", timeout=30).raise_for_status()
END
du -sk "$helpers" "$(dirname "$python")"
