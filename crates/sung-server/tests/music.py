"""A stand-in for a music server that speaks what Subsonic or Jellyfin speak, and minds what they
mind: who asks, what they may change, and how long an address is.

    python3 music.py subsonic|jellyfin [old]

An `old` one knows nothing that came later: no forms and no words with times for Subsonic, no
sharing and no changing of playlists for Jellyfin. It prints its port. Under /test/ a test reads
and changes it: /test/state, /test/set?away=1.
"""

import hashlib
import io
import json
import math
import random
import re
import struct
import sys
import threading
import wave
import zlib
from http.server import BaseHTTPRequestHandler
from socketserver import ThreadingTCPServer
from urllib.parse import parse_qsl, unquote, urlsplit

KIND, OLD = sys.argv[1], "old" in sys.argv
USER, PASSWORD, PERSON, TOKEN = "ann", "sësame & 1=1", "person-1", "key-of-ann"
# An address longer than this is cut off by the servers in front of most of these.
LONGEST = 8000

LOCK = threading.RLock()
FOLDERS = {"f1": "Music", "f2": "Spoken"}
GENRES = {"g1": "Nu Jazz & Soul/2", "g2": "Talk"}
SONGS = {}
ALBUMS = {}
for album in range(130):
    name = f"al{album}"
    ALBUMS[name] = {
        "title": f"Album {album}",
        "artist": f"ar{album % 10}",
        "folder": "f2" if album % 65 == 64 else "f1",
        "songs": [f"s{album}-{n}" for n in range(3)],
    }
    for n in range(3):
        SONGS[f"s{album}-{n}"] = {
            "title": f"Song {album}-{n}",
            "album": name,
            "genre": "g2" if album % 65 == 64 else "g1",
            "n": n,
            # The first album is two discs, and does not say so of its first song.
            "disc": 2 if (album, n) == (0, 2) else 1 if (album, n) == (0, 1) else None,
        }
LISTS = {
    "p1": {"title": "Mine", "owner": USER, "songs": ["s0-0", "s0-1", "s0-0"], "shared": False},
    "p2": {"title": "Theirs", "owner": "bob", "songs": ["s1-0"], "shared": False},
    "p3": {"title": "Ours", "owner": "bob", "songs": ["s1-0"], "shared": True},
}
LIKED, RATED, QUEUE, LOG, REPORTS, SALTS = ["s0-1"], {}, {}, [], [], set()
FAULTS = {"away": False, "refuse": False, "slow": 0.0, "words": False}
# A row without its name in every playlist, numbers at their ends, and so many songs in "Mine".
FAULTS |= {"hole": False, "ends": False, "long": 0}
# The number that chance begins with when answers are damaged.
FAULTS |= {"odd": 0}
END = 2**63 - 1
NEXT = [100]


def tone():
    """Three seconds of sound."""
    out = io.BytesIO()
    with wave.open(out, "wb") as file:
        file.setparams((2, 2, 48000, 0, "NONE", ""))
        one = lambda n: int(9000 * math.sin(n * 0.06)) or 1
        file.writeframes(b"".join(struct.pack("<hh", one(n), one(n)) for n in range(3 * 48000)))
    return out.getvalue()


def picture(size):
    """A red square."""
    rows = (b"\0" + b"\xd0\x20\x30" * size) * size
    piece = lambda kind, data: (
        struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    )
    head = struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + piece(b"IHDR", head)
        + piece(b"IDAT", zlib.compress(rows))
        + piece(b"IEND", b"")
    )


SOUND = tone()


def artist_name(name):
    return "Artist " + name[2:]


class Failed(Exception):
    """What was asked for is refused, with the number for it."""


def the(things, name):
    if name not in things:
        raise Failed(404)
    return things[name]


def playlist(name, change=False):
    found = the(LISTS, name)
    if change and found["owner"] != USER and not found["shared"]:
        raise Failed(403)
    return found


def make(title, songs):
    NEXT[0] += 1
    name = f"p{NEXT[0]}"
    songs = [the(SONGS, song) and song for song in songs]
    LISTS[name] = {"title": title, "owner": USER, "songs": songs, "shared": False}
    return name


def in_folder(folder):
    return [song for song in SONGS if folder in (None, "", album_of(song)["folder"])]


def album_of(song):
    return ALBUMS[SONGS[song]["album"]]


ODD = [None, True, -1, 0, 7, END, 2**64, -1.5e300, "", " ", "x", "é" * 300, "\0/../?&", [], [[]], {}]


def odd(said, rate=0.06):
    """The same answer with a few values replaced, left out or repeated."""
    if random.random() < rate:
        return random.choice(ODD)
    if isinstance(said, dict):
        return {name: odd(value) for name, value in said.items() if random.random() > 0.03}
    if isinstance(said, list):
        return [odd(row) for row in said for _ in range(random.choice([1] * 18 + [0, 2]))]
    return said


def written(said, inner=None):
    """An answer as it is sent. What is `inner` in it says whether it worked, and stays."""
    if FAULTS["odd"]:
        random.seed(FAULTS["odd"] + len(LOG))
        said = {inner: {**odd(said[inner], 0), "status": "ok"}} if inner else odd(said)
        return json.dumps(said).encode()[: None if random.random() > 0.03 else random.randrange(99)]
    return json.dumps(said).encode()


class Subsonic:
    """https://opensubsonic.netlify.app/docs/"""

    CODES = {404: 70, 403: 50, 401: 40}

    def allowed(self, params, is_file):
        salt, token = params.get("s", ""), params.get("t", "")
        wanted = hashlib.md5((PASSWORD + salt).encode()).hexdigest()
        # A salt that is used twice protects nobody. Only a file is asked for in several parts.
        again = salt in SALTS and not is_file
        SALTS.add(salt)
        return params.get("u") == USER and token == wanted and len(salt) >= 6 and not again

    def song(self, name):
        song, album = SONGS[name], album_of(name)
        row = {
            "id": name,
            "parent": song["album"],
            "isDir": False,
            "title": song["title"],
            "album": album["title"],
            "albumId": song["album"],
            "artist": artist_name(album["artist"]),
            "artistId": album["artist"],
            "coverArt": "c-" + song["album"],
            "duration": 3,
            "track": song["n"] + 1,
        }
        if name in RATED:
            row["userRating"] = RATED[name]
        if song["disc"]:
            row["discNumber"] = song["disc"]
        return row

    def album(self, name):
        album = ALBUMS[name]
        return {
            "id": name,
            "name": album["title"],
            "artist": artist_name(album["artist"]),
            "artistId": album["artist"],
            "coverArt": "c-" + name,
            "songCount": 3,
            "year": 2001,
        }

    def artist(self, name):
        count = sum(album["artist"] == name for album in ALBUMS.values())
        return {"id": name, "name": artist_name(name), "albumCount": count}

    def list(self, name):
        found = LISTS[name]
        about = {"id": name, "name": found["title"], "owner": found["owner"]}
        # This one shares nothing for changing.
        return {**about, "songCount": len(found["songs"])}

    def own(self, name):
        if the(LISTS, name)["owner"] != USER:
            raise Failed(403)
        return LISTS[name]

    def answer(self, what, one, many):
        number = lambda name, other: int(one.get(name, other))
        part = lambda rows, count, offset: rows[offset : offset + count]
        folder = one.get("musicFolderId")
        songs = in_folder(folder)
        albums = [name for name in ALBUMS if folder in (None, ALBUMS[name]["folder"])]
        match what:
            case "ping":
                return {}
            case "getOpenSubsonicExtensions" if not OLD:
                names = ("songLyrics", "formPost", "transcodeOffset")
                return {"openSubsonicExtensions": [{"name": n, "versions": [1]} for n in names]}
            case "getMusicFolders":
                # As numbers, which some servers send.
                rows = [{"id": id, "name": name} for id, name in FOLDERS.items()]
                return {"musicFolders": {"musicFolder": rows}}
            case "getAlbumList2" if one.get("type") == "newest":
                rows = part(albums[::-1], number("size", 10), number("offset", 0))
                return {"albumList2": {"album": [self.album(name) for name in rows]}}
            case "getArtists":
                letter = {"name": "A", "artist": [self.artist(f"ar{n}") for n in range(10)]}
                return {"artists": {"index": [letter]}}
            case "getArtist":
                name = one["id"]
                own = [self.album(id) for id in ALBUMS if ALBUMS[id]["artist"] == name]
                if not own:
                    raise Failed(404)
                return {"artist": {**self.artist(name), "album": own}}
            case "getAlbum":
                the(ALBUMS, one["id"])
                rows = [self.song(song) for song in ALBUMS[one["id"]]["songs"]]
                return {"album": {**self.album(one["id"]), "song": rows}}
            case "getSong":
                the(SONGS, one["id"])
                return {"song": self.song(one["id"])}
            case "getRandomSongs":
                return {"randomSongs": {"song": [self.song(s) for s in songs[: number("size", 10)]]}}
            case "getGenres":
                count = lambda id: sum(song["genre"] == id for song in SONGS.values())
                rows = [{"value": name, "songCount": count(id)} for id, name in GENRES.items()]
                return {"genres": {"genre": rows}}
            case "getSongsByGenre":
                rows = [s for s in songs if GENRES[SONGS[s]["genre"]] == one["genre"]]
                rows = part(rows, number("count", 10), number("offset", 0))
                return {"songsByGenre": {"song": [self.song(name) for name in rows]}}
            case "getStarred2":
                return {"starred2": {"song": [self.song(s) for s in LIKED if s in songs]}}
            case "search3":
                word = one["query"].lower()
                hits = lambda names, title: [n for n in names if word in title(n).lower()]
                rows = {
                    "song": (hits(songs, lambda n: SONGS[n]["title"]), self.song),
                    "album": (hits(albums, lambda n: ALBUMS[n]["title"]), self.album),
                    "artist": (hits([f"ar{n}" for n in range(10)], artist_name), self.artist),
                }
                found = {}
                for kind, (names, row) in rows.items():
                    names = part(names, number(kind + "Count", 20), number(kind + "Offset", 0))
                    found[kind] = [row(name) for name in names]
                return {"searchResult3": {kind: rows for kind, rows in found.items() if rows}}
            case "getPlaylists":
                return {"playlists": {"playlist": [self.list(name) for name in LISTS]}}
            case "getPlaylist":
                found = the(LISTS, one["id"])
                rows = [self.song(song) for song in found["songs"]]
                if FAULTS["hole"]:
                    rows.insert(0, {"title": "No name"})
                return {"playlist": {**self.list(one["id"]), "entry": rows}}
            case "createPlaylist":
                if "playlistId" in one:
                    self.own(one["playlistId"])["songs"] = many("songId")
                else:
                    make(one["name"], many("songId"))
                return {}
            case "updatePlaylist":
                found = self.own(one["playlistId"])
                found["title"] = one.get("name", found["title"])
                found["songs"] += [the(SONGS, song) and song for song in many("songIdToAdd")]
                # One after the other, as Subsonic itself does.
                for at in many("songIndexToRemove"):
                    del found["songs"][int(at)]
                return {}
            case "deletePlaylist":
                self.own(one["id"])
                del LISTS[one["id"]]
                return {}
            case "star" | "unstar":
                the(SONGS, one["id"])
                LIKED[:] = [name for name in LIKED if name != one["id"]]
                if what == "star":
                    LIKED.append(one["id"])
                return {}
            case "setRating":
                the(SONGS, one["id"])
                RATED[one["id"]] = number("rating", 0)
                return {}
            case "scrobble":
                time = one.get("time")
                REPORTS.append([one["submission"], one["id"], time and int(time)])
                return {}
            case "savePlayQueue":
                QUEUE.clear()
                QUEUE.update(songs=many("id"), current=one.get("current"))
                QUEUE.update(position=number("position", 0))
                return {}
            case "getPlayQueue":
                if not QUEUE:
                    return {}
                rows = [self.song(song) for song in QUEUE["songs"]]
                about = {"current": QUEUE["current"], "position": QUEUE["position"]}
                if FAULTS["ends"]:
                    about["position"] = 2 * END
                return {"playQueue": {**about, "entry": rows}}
            case "getLyricsBySongId" if not OLD:
                if one["id"] != "s0-0":
                    return {"lyricsList": {}}
                lines = [{"start": 1500, "value": "one"}, {"start": 61250, "value": "two"}]
                plain = {"lang": "eng", "synced": False, "line": [{"value": "one"}]}
                timed = {"lang": "eng", "synced": True, "offset": 500, "line": lines}
                if FAULTS["ends"]:
                    timed |= {"offset": -END, "line": [{"start": END, "value": "one"}]}
                return {"lyricsList": {"structuredLyrics": [plain, timed]}}
            case "getLyrics":
                is_it = (one["artist"], one["title"]) == ("Artist 0", "Song 0-1")
                return {"lyrics": {"value": "plain\nwords"} if is_it else {}}
        raise Failed(0)

    def handle(self, handler, path, params, body):
        found = re.fullmatch(r"/rest/(\w+)\.view", path)
        if not found:
            return handler.send(404, b"nothing here", "text/plain")
        if handler.command == "POST":
            if OLD:
                return handler.send(405, b"", "text/plain")
            params = parse_qsl(body.decode(), keep_blank_values=True)
        one = dict(params)
        many = lambda name: [value for key, value in params if key == name]
        head = {"status": "ok", "version": "1.16.1", "type": "navidrome"}
        head["serverVersion"] = "0.58.0 (a1b2c3)"
        try:
            what = found[1]
            is_file = what in ("stream", "getCoverArt")
            if FAULTS["refuse"] or not self.allowed(one, is_file):
                raise Failed(401)
            if is_file:
                if what == "stream":
                    the(SONGS, one["id"])
                    return handler.file(SOUND, "audio/x-wav")
                return handler.file(picture(int(one["size"])), "image/png")
            answer = {**head, **self.answer(what, one, many)}
        except Failed as error:
            code = self.CODES.get(error.args[0], 0)
            answer = {**head, "status": "failed", "error": {"code": code, "message": "no"}}
        return handler.send(200, written({"subsonic-response": answer}, "subsonic-response"))


class Jellyfin:
    """https://api.jellyfin.org/"""

    def song(self, name):
        song, album = SONGS[name], album_of(name)
        artist = {"Name": artist_name(album["artist"]), "Id": album["artist"]}
        return {
            "Name": song["title"],
            "Id": name,
            "RunTimeTicks": 30_500_000,
            "Album": album["title"],
            "AlbumId": song["album"],
            "AlbumPrimaryImageTag": "tag",
            "ImageTags": {},
            "Artists": [artist["Name"]],
            "ArtistItems": [artist],
            "Type": "Audio",
            "ParentIndexNumber": song["disc"],
        }

    def album(self, name):
        album = ALBUMS[name]
        artist = {"Name": artist_name(album["artist"]), "Id": album["artist"]}
        about = {"Name": album["title"], "Id": name, "ProductionYear": 2001, "ChildCount": 3}
        return {
            **about,
            "AlbumArtist": artist["Name"],
            "AlbumArtists": [artist],
            "ImageTags": {"Primary": "tag"},
            "Type": "MusicAlbum",
        }

    def artist(self, name):
        return {"Name": artist_name(name), "Id": name, "ImageTags": {}, "Type": "MusicArtist"}

    def list(self, name):
        found = LISTS[name]
        about = {"Name": found["title"], "Id": name, "ChildCount": len(found["songs"])}
        return {**about, "CanDelete": found["owner"] == USER, "ImageTags": {}}

    def entries(self, name):
        rows = enumerate(LISTS[name]["songs"])
        return [{**self.song(song), "PlaylistItemId": f"{name}:{at}"} for at, song in rows]

    def items(self, one):
        kind, folder = one.get("IncludeItemTypes"), one.get("ParentId")
        word = one.get("SearchTerm", "").lower()
        if kind == "Audio":
            if folder in ALBUMS:
                names = ALBUMS[folder]["songs"]
            else:
                names = in_folder(folder)
            if one.get("Filters") == "IsFavorite":
                names = [name for name in names if name in LIKED]
            if "Genres" in one:
                wanted = one["Genres"].split("|")
                names = [name for name in names if GENRES[SONGS[name]["genre"]] in wanted]
            rows = [self.song(name) for name in names]
        elif kind == "MusicAlbum":
            names = [name for name in ALBUMS if folder in (None, ALBUMS[name]["folder"])]
            if "ArtistIds" in one:
                names = [name for name in names if ALBUMS[name]["artist"] == one["ArtistIds"]]
            if one.get("SortOrder") == "Descending":
                names = names[::-1]
            rows = [self.album(name) for name in names]
        elif kind == "Playlist":
            rows = [self.list(name) for name in LISTS]
        else:
            raise Failed(400)
        return [row for row in rows if word in row["Name"].lower()]

    def answer(self, method, path, one, body):
        parts = [unquote(part) for part in path.strip("/").split("/")]
        match method, parts:
            case "GET", ["System", "Info", "Public"]:
                return {"ServerName": "Home", "Version": "10.10.3", "Id": "server-1"}
            case "POST", ["Users", "AuthenticateByName"]:
                if (body["Username"], body["Pw"]) != (USER, PASSWORD):
                    raise Failed(401)
                return {"User": {"Id": PERSON, "Name": USER}, "AccessToken": TOKEN}
        if parts[0] not in ("Users", "Items", "Artists", "MusicGenres", "Playlists", "Sessions", "Audio"):
            raise Failed(404)
        if self.token != TOKEN or FAULTS["refuse"]:
            raise Failed(401)
        match method, parts:
            case "GET", ["Users", "Me"]:
                return {"Id": PERSON, "Name": USER}
            case "GET", ["Users", "person-1", "Views"]:
                rows = [
                    {"Id": id, "Name": name, "CollectionType": "music"}
                    for id, name in FOLDERS.items()
                ]
                return {"Items": [*rows, {"Id": "f9", "Name": "Films", "CollectionType": "movies"}]}
            case "GET", ["Users", "person-1", "Items", name]:
                for things, row in (
                    (ALBUMS, self.album),
                    (LISTS, self.list),
                    (SONGS, self.song),
                    ({f"ar{n}": 0 for n in range(10)}, self.artist),
                ):
                    if name in things:
                        return row(name)
                raise Failed(404)
            case "GET", ["Items"]:
                return self.items(one)
            case "GET", ["Artists"]:
                word = one.get("SearchTerm", "").lower()
                rows = [self.artist(f"ar{n}") for n in range(10)]
                return [row for row in rows if word in row["Name"].lower()]
            case "GET", ["MusicGenres"]:
                return [{"Id": id, "Name": name} for id, name in GENRES.items()]
            case "GET", ["Playlists", name, "Items"]:
                the(LISTS, name)
                return self.entries(name)
            case "GET", ["Playlists", name, "Users", "person-1"] if not OLD:
                if not playlist(name)["shared"]:
                    raise Failed(404)
                return {"UserId": PERSON, "CanEdit": True}
            case "POST", ["Playlists"]:
                if body["IsPublic"] is not False or body["UserId"] != PERSON:
                    raise Failed(400)
                return {"Id": make(body["Name"], body["Ids"])}
            case "POST", ["Playlists", name] if not OLD:
                found = playlist(name, change=True)
                found["title"] = body.get("Name", found["title"])
                found["songs"] = body.get("Ids", found["songs"])
                return None
            case "POST", ["Playlists", name, "Items"]:
                ids = one["Ids"].split(",")
                songs = [the(SONGS, song) and song for song in ids]
                playlist(name, change=True)["songs"] += songs
                return None
            case "DELETE", ["Playlists", name, "Items"]:
                found = playlist(name, change=True)
                gone = one["EntryIds"].split(",")
                rows = [row for row in self.entries(name) if row["PlaylistItemId"] not in gone]
                found["songs"] = [row["Id"] for row in rows]
                return None
            case "DELETE", ["Items", name]:
                if the(LISTS, name)["owner"] != USER:
                    raise Failed(403)
                del LISTS[name]
                return None
            case ("POST" | "DELETE"), ["Users", "person-1", "FavoriteItems", name]:
                the(SONGS, name)
                LIKED[:] = [other for other in LIKED if other != name]
                if method == "POST":
                    LIKED.append(name)
                return {"IsFavorite": method == "POST"}
            case "POST", ["Sessions", *what]:
                REPORTS.append([what[-1], body])
                return None
            case "GET", ["Audio", "s0-0", "Lyrics"]:
                lines = [{"Text": "one", "Start": 15_000_000}, {"Text": "two", "Start": 612_500_000}]
                if FAULTS["ends"]:
                    late = {"Text": "one", "Start": END}
                    return {"Metadata": {"Offset": -END}, "Lyrics": [late]}
                return {"Metadata": {"Offset": 5_000_000}, "Lyrics": lines}
        raise Failed(404)

    def handle(self, handler, path, params, body):
        head = handler.headers.get("Authorization", "")
        said = dict(re.findall(r'(\w+)="([^"]*)"', head))
        self.token = said.get("Token")
        one = dict(params)
        try:
            if not head.startswith("MediaBrowser ") or not said.get("DeviceId"):
                raise Failed(400)
            sound = re.fullmatch(r"/Audio/([^/]+)/stream(\.mp3)?", path)
            image = re.fullmatch(r"/Items/([^/]+)/Images/Primary", path)
            if sound or image:
                if self.token != TOKEN:
                    raise Failed(401)
                if sound:
                    the(SONGS, sound[1])
                    return handler.file(SOUND, "audio/wav")
                return handler.file(picture(int(one["maxWidth"])), "image/png")
            found = self.answer(handler.command, path, one, json.loads(body or b"null"))
        except Failed as error:
            return handler.send(error.args[0], b"", "text/plain")
        if found is None:
            return handler.send(204, b"", None)
        if isinstance(found, list):
            start, count = int(one.get("StartIndex", 0)), int(one.get("Limit", 100_000))
            rows = found[start : start + count]
            found = {"Items": rows, "TotalRecordCount": len(found), "StartIndex": start}
        return handler.send(200, written(found))


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    disable_nagle_algorithm = True

    def log_message(self, *words):
        pass

    def send(self, code, body, kind="application/json", more=()):
        self.send_response(code)
        if kind:
            self.send_header("Content-Type", kind)
        for name, value in more:
            self.send_header(name, value)
        if code != 204:
            self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def file(self, body, kind):
        asked = re.fullmatch(r"bytes=(\d+)-(\d*)", self.headers.get("Range", ""))
        if not asked:
            return self.send(200, body, kind)
        first = int(asked[1])
        last = min(int(asked[2] or len(body)), len(body) - 1)
        place = f"bytes {first}-{last}/{len(body)}"
        return self.send(206, body[first : last + 1], kind, [("Content-Range", place)])

    def any(self):
        size = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(size)
        address = urlsplit(self.path)
        params = parse_qsl(address.query, keep_blank_values=True)
        if address.path.startswith("/test/"):
            with LOCK:
                for name, value in params:
                    FAULTS[name] = float(value)
                if FAULTS["long"]:
                    LISTS["p1"]["songs"] = ["s0-0", "s0-1"] * int(FAULTS["long"] / 2)
                state = {"lists": LISTS, "liked": LIKED, "rated": RATED, "queue": QUEUE}
                state |= {"reports": REPORTS, "log": LOG}
                return self.send(200, json.dumps(state).encode())
        if FAULTS["away"]:
            self.close_connection = True
            return None
        if FAULTS["slow"]:
            threading.Event().wait(FAULTS["slow"])
        if FAULTS["words"]:
            return self.send(200, b"<html>Welcome to the router</html>", "text/html")
        if len(self.path) > LONGEST:
            return self.send(414, b"", "text/plain")
        with LOCK:
            LOG.append([self.command, self.path])
            book = {"subsonic": Subsonic, "jellyfin": Jellyfin}[KIND]()
            return book.handle(self, address.path, params, body)

    do_GET = do_POST = do_DELETE = any


# The one of `http.server` asks for the name of this computer first, which takes macOS half a minute.
SERVER = ThreadingTCPServer(("127.0.0.1", 0), Handler)
SERVER.daemon_threads = True
print(SERVER.server_address[1], flush=True)
SERVER.serve_forever()
