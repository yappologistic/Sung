"""A stand-in for Cider, for tests: the parts of its interface that Sung uses, with the shapes of
its answers. Its player runs on a real clock, starts a song of its own when one ends unless
autoplay is off, and can be told to act on requests only after a while, as Apple's does.

usage: cider.py TOKEN. Prints its port. Every request is answered on /fixture/log as a list of
[method, path, body, token]. /fixture/set changes what is in the player as somebody at Cider's
own window would: {"song": id, "playing": bool, "lag": seconds, "refuse": bool,
"autoplay": bool}.
"""

import json
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler
from socketserver import ThreadingTCPServer
from urllib.parse import parse_qs, urlparse


def song(catalogue, name, seconds, own=None, artist="Elder", disc=1):
    play = {"id": own or catalogue, "kind": "song"}
    if own and catalogue:
        play["catalogId"] = catalogue
    return {
        "id": own or catalogue,
        "type": "library-songs" if own else "songs",
        "attributes": {
            "name": name, "artistName": artist, "albumName": "Light",
            "durationInMillis": int(seconds * 1000), "releaseDate": "2016-07-15",
            "artwork": {"url": "https://art.example/{w}x{h}bb.jpg"}, "playParams": play,
            "discNumber": disc,
        },
    }


SHORT = song("174", "Short", 3, "i.a")
SECOND = song("175", "Second", 3, "i.b")
LONG = song("176", "Long", 200, "i.c")
ONLY_OWN = song(None, "Demo", 60, "i.d", disc=2)
GONE = {"id": "i.e", "type": "library-songs", "attributes": {"name": "Gone", "artistName": "Elder"}}
PICK = song("999", "A pick of its own", 230, artist="Another")
ALBUM = [SHORT, SECOND, LONG, ONLY_OWN, GONE]
SONGS = {}
for one in [SHORT, SECOND, LONG, ONLY_OWN, PICK]:
    for name in ("id", "catalogId"):
        SONGS[one["attributes"]["playParams"].get(name)] = one


def group(identifier, name, artist="Elder"):
    return {"id": identifier, "attributes": {
        "name": name, "artistName": artist, "releaseDate": "2016-07-15",
        "artwork": {"url": "https://art.example/{w}x{h}bb.jpg"}}}


ALBUMS = [group(f"l.{number}", f"Album {number}") for number in range(230)]
PLAYLIST = [song(str(5000 + number), f"Song {number}", 100) for number in range(150)]


def part(rows, path, query):
    offset, limit = int(query.get("offset", ["0"])[0]), int(query.get("limit", ["25"])[0])
    answer = {"data": rows[offset:offset + limit]}
    if offset + limit < len(rows):
        answer["next"] = f"{path}?offset={offset + limit}&limit={limit}"
        if "term" in query:
            answer["next"] += f"&term={query['term'][0]}&types={query['types'][0]}"
    return answer


def apple(address):
    url = urlparse(address)
    query, path = parse_qs(url.query), url.path
    own, there = "/v1/me/library", "/v1/catalog/gb"
    lists = {
        f"{own}/albums": ALBUMS,
        f"{own}/artists": [{"id": "r.1", "attributes": {"name": "Elder"}}],
        f"{own}/playlists": [group("p.mix", "Mix")],
        f"{own}/albums/l.1": [group("l.1", "Light")],
        f"{own}/albums/l.1/tracks": ALBUM,
        f"{own}/playlists/p.mix": [group("p.mix", "Mix")],
        f"{own}/playlists/p.mix/tracks": PLAYLIST,
        f"{own}/artists/r.1": [{"id": "r.1", "attributes": {"name": "Elder"}}],
        f"{own}/artists/r.1/albums": ALBUMS[:3],
    }
    if path == "/v1/me/storefront":
        return {"data": [{"id": "gb"}]}
    if path in lists:
        return part(lists[path], path, query)
    if path == f"{there}/charts":
        return {"results": {"songs": [{"chart": "most-played", "data": [PICK, song("174", "Short", 3)]}]}}
    if path == f"{there}/search":
        term = query["term"][0].lower()
        pool = {
            "songs": [one for one in PLAYLIST if term in one["attributes"]["name"].lower()],
            "albums": [group("880", "Light")] if term == "light" else [],
            "artists": [{"id": "77", "attributes": {"name": "Elder"}}] if term == "elder" else [],
        }
        kinds = [kind for kind in query["types"][0].split(",") if pool.get(kind)]
        one = {**query, "types": kinds}
        return {"results": {kind: part(pool[kind], path, one) for kind in kinds}}
    return None


class Deck:
    def __init__(self):
        self.lock = threading.RLock()
        self.lag, self.refuse = 0.0, False
        self.song, self.playing, self.at, self.since = None, False, 0.0, 0.0
        self.autoplay, self.volume, self.log = True, 0.5, []

    def now(self):
        at = self.at + (time.monotonic() - self.since if self.playing else 0)
        if self.song and self.playing:
            length = self.song["attributes"]["durationInMillis"] / 1000
            if at >= length and self.autoplay:
                self.load(PICK)
                return 0.0
            if at >= length:
                self.at, self.playing = length, False
                return length
        return at

    def load(self, one):
        self.song, self.at, self.since, self.playing = one, 0.0, time.monotonic(), True

    def turn(self, playing):
        self.at, self.since = self.now(), time.monotonic()
        self.playing = playing and self.song is not None

    def seek(self, to):
        self.at, self.since = to, time.monotonic()

    def later(self, action):
        def act():
            with self.lock:
                action()
        threading.Timer(self.lag, act).start() if self.lag else act()


deck = Deck()


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def answer(self, status, body=None):
        data = b"" if body is None else json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def respond(self):
        raw = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        body = json.loads(raw) if raw else {}
        with deck.lock:
            self.answer(*self.found(body))

    do_GET = do_POST = respond

    def found(self, body):
        method, path, token = self.command, self.path, self.headers.get("apptoken")
        if path == "/fixture/log":
            return 200, deck.log
        if path == "/fixture/state":
            return 200, {"at": deck.now(), "playing": deck.playing, "autoplay": deck.autoplay,
                         "volume": deck.volume, "song": deck.song and deck.song["id"]}
        if path == "/fixture/set":
            deck.lag = body.get("lag", deck.lag)
            deck.refuse = body.get("refuse", deck.refuse)
            deck.autoplay = body.get("autoplay", deck.autoplay)
            if "song" in body:
                deck.load(SONGS[body["song"]])
            if "playing" in body:
                deck.turn(body["playing"])
            return 200, {}
        deck.log.append([method, path, body, token])
        if deck.refuse or (sys.argv[1] and token != sys.argv[1]):
            return 403, {"error": "Unauthorized"}
        deck.now()
        what = path.removeprefix("/api/v1/playback/")
        if path == "/api/v1/amapi/run-v3" and method == "POST":
            answer = apple(body["path"])
            return (404, {"error": "Not found"}) if answer is None else (200, {"data": answer})
        if method == "GET":
            if what == "active":
                return 204, None
            if what == "is-playing":
                return 200, {"status": "ok", "is_playing": deck.playing}
            if what == "autoplay":
                return 200, {"status": "ok", "value": deck.autoplay}
            if what == "now-playing" and deck.song:
                info = {**deck.song["attributes"], "currentPlaybackTime": deck.now()}
                return 200, {"status": "ok", "info": info}
            return 404, {"error": "Nothing"}
        if what in ("play-item", "play-item-href"):
            name = body.get("id") if what == "play-item" else body["href"].rsplit("/", 1)[-1]
            one = SONGS.get(name)
            if not one or (what == "play-item" and (body.get("type") != "songs" or "." in name)):
                return 404, {"error": "Not found"}
            deck.later(lambda: deck.load(one))
        elif what in ("play", "pause"):
            deck.later(lambda: deck.turn(what == "play"))
        elif what == "seek":
            deck.later(lambda: deck.seek(float(body["position"])))
        elif what == "volume":
            deck.volume = body["volume"]
        elif what == "toggle-autoplay":
            deck.autoplay = not deck.autoplay
        else:
            return 404, {"error": "Unknown"}
        return 200, {"status": "ok"}


# The one of `http.server` asks for the name of this computer first, which takes macOS half a minute.
server = ThreadingTCPServer(("127.0.0.1", 0), Handler)
server.daemon_threads = True
print(server.server_address[1], flush=True)
server.serve_forever()
