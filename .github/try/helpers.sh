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
END

# And as Sung does it for whoever wants a newer yt-dlp than the one that came with it.
alone "$python" -I - << 'END'
import hashlib, importlib.metadata, sys, zipfile
import requests
about = requests.get("https://pypi.org/pypi/yt-dlp/json", timeout=30).json()
wheel = next(file for file in about["urls"] if file["packagetype"] == "bdist_wheel")
packed = requests.get(wheel["url"], timeout=60).content
assert hashlib.sha256(packed).hexdigest() == wheel["digests"]["sha256"]
with open("yt_dlp.whl", "wb") as file:
    file.write(packed)
with zipfile.ZipFile("yt_dlp.whl") as package:
    package.extractall("newer")
sys.path.insert(0, "newer")
import yt_dlp.extractor.youtube
assert "newer" in yt_dlp.__file__
print("fetched", [one.version for one in importlib.metadata.distributions(name="yt-dlp", path=["newer"])])
END
du -sk "$helpers"/* "$(dirname "$python")"
