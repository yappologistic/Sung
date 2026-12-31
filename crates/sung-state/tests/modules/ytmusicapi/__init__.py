"""An invented catalogue. A song's id says how it behaves; see `yt_dlp` beside this."""

import contextlib
import os
import time
from types import SimpleNamespace

CALLS = {}


class YTMusicServerError(Exception):
    pass


def song(name):
    return {
        "videoId": name,
        "title": name.title(),
        "artists": [{"name": "Tester", "id": "UCtester"}],
        "album": {"name": "Album", "id": "MPREb_" + name},
        "duration_seconds": 30 if name.startswith("long") else 3,
        "thumbnails": [{"url": "https://pictures.test/" + name}],
    }


def album(name):
    artists = [{"name": "Tester", "id": "UCtester"}]
    return {"title": name, "type": "Album", "artists": artists, "browseId": name, "year": "2001"}


class YTMusic:
    def __init__(self, requests_session):
        pass

    def search(self, query, filter=None, limit=20):
        if query.startswith("slow"):
            time.sleep(20)
        if query.startswith("late"):
            time.sleep(0.6)
        if filter is None:
            return []
        if query == "many":
            # The song at the seam comes twice, as when the site moves one in between.
            names = [f"many-{number - number // 60}" for number in range(90)]
            return [song(name) for name in names[:limit]] if filter == "songs" else []
        return [song(name) for name in query.split()] if filter == "songs" else []

    def get_home(self, limit):
        CALLS["home"] = CALLS.get("home", 0) + 1
        with open(os.path.join(os.environ["PYTHONPATH"], "homes"), "a") as file:
            file.write("!")
        # A test that wants to see what there is before the answer keeps this file there.
        while os.path.exists(os.path.join(os.environ["PYTHONPATH"], "hold-home")):
            time.sleep(0.01)
        title = f"Home {CALLS['home']}"
        with contextlib.suppress(FileNotFoundError):
            with open(os.path.join(os.environ["PYTHONPATH"], "name-home")) as file:
                title = file.read()
            if not title:
                return []
        # One shelf for each line.
        return [{"title": line, "contents": [album("MPREb_1")]} for line in title.split("\n")]

    def get_explore(self):
        place = os.environ["PYTHONPATH"]
        CALLS["explore"] = CALLS.get("explore", 0) + 1
        with open(os.path.join(place, "explored"), "a") as file:
            file.write("!")
        while os.path.exists(os.path.join(place, "hold-explore")):
            time.sleep(0.01)
        moods = [{"title": f"Mood {CALLS['explore']}", "params": "quiet"}]
        return {"new_releases": [album("MPREb_1")], "moods_and_genres": moods}

    def get_charts(self, country):
        while os.path.exists(os.path.join(os.environ["PYTHONPATH"], "hold-explore")):
            time.sleep(0.01)
        return {"videos": [{"title": country, "playlistId": "PLtop"}], "artists": []}

    def get_album(self, name):
        CALLS[name] = CALLS.get(name, 0) + 1
        if name == "MPREb_second" and CALLS[name] == 1:
            raise YTMusicServerError("Service unavailable")
        return {**album(name), "tracks": [song(f"{name[6:]}-{number}") for number in range(8)]}

    def get_playlist(self, name, limit):
        songs = [song(f"tone-l{number}") for number in range(250)][:limit]
        time.sleep(1 if limit > 100 else 0)
        author = {"name": "Someone"}
        return {"title": "Long", "author": author, "tracks": songs, "trackCount": 250}

    def get_podcast(self, name, limit):
        CALLS[name] = CALLS.get(name, 0) + 1
        with open(os.path.join(os.environ["PYTHONPATH"], "looked"), "a") as file:
            file.write(name + "\n")
        rows = [("tone-new", "5h ago"), ("tone-old", "Dec 12")]
        page = {"title": "Talk", "author": {"name": "Tester", "id": "UCtester"}}
        return {
            **page,
            "episodes": [
                {**song(name), "date": when, "duration": "30 min", "description": "Said"}
                for name, when in rows
            ],
        }

    def get_watch_playlist(self, videoId=None, playlistId=None, radio=False, limit=25):
        if videoId and videoId.startswith("gone"):
            raise YTMusicServerError("No content returned by the server.")
        if not radio:
            return {"tracks": [song(videoId)], "lyrics": videoId}
        if videoId.startswith("lonely"):
            raise YTMusicServerError("No content returned by the server.")
        if videoId.startswith("slow"):
            time.sleep(0.5)
            with open(os.path.join(os.environ["PYTHONPATH"], "told-" + videoId), "w"):
                pass
        return {"tracks": [song(videoId), song("like-1"), song("like-2")]}

    def get_song(self, name):
        with open(os.path.join(os.environ["PYTHONPATH"], "asked-" + name), "w"):
            pass
        # 3 dB below -7 LUFS, whatever is measured.
        offers = [{"loudnessDb": -3.0}] if name.startswith("said") else []
        return {"streamingData": {"adaptiveFormats": offers}}

    def get_lyrics(self, name, timestamps):
        if name.startswith("sung"):
            return {"lyrics": "from the catalogue\nwithout times"}
        if name.startswith("timed"):
            line = SimpleNamespace(text="One, two", start_time=1000, end_time=2500)
            return {"lyrics": [line], "hasTimestamps": True}
        return None
