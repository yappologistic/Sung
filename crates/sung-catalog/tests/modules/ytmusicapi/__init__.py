"""A catalogue that is always the same. The shapes are those of ytmusicapi 1.12.3."""

import os
import time
from types import SimpleNamespace


class YTMusicUserError(Exception):
    pass


class YTMusicServerError(Exception):
    pass


class ConnectionError(OSError):
    """Named as the one in `requests`."""


def pictures(name):
    return [{"url": f"https://pictures.test/{name}-{size}"} for size in (60, 544)]


MILES = {"name": "Miles", "id": "UCmiles"}
SONG = {
    "resultType": "song",
    "videoId": "song0000001",
    "title": "So What",
    "artists": [MILES, {"name": "", "id": None}],
    "album": {"name": "Blue", "id": "MPREb_blue"},
    "duration": "9:23",
    "duration_seconds": 563,
    "isExplicit": False,
    "thumbnails": pictures("song"),
}
ALBUM = {
    "resultType": "album",
    "title": "Blue",
    "type": "Album",
    "artists": [MILES],
    "year": "1959",
    "browseId": "MPREb_blue",
    "thumbnails": pictures("blue"),
}
ARTIST = {"resultType": "artist", "artist": "Miles", "browseId": "UCmiles", "thumbnails": []}
PLAYLIST = {
    "resultType": "playlist",
    "title": "Best",
    "author": "Someone",
    "browseId": "VLPLbest",
    "thumbnails": pictures("best"),
}
PODCAST = {"resultType": "podcast", "title": "Talk", "browseId": "MPSPtalk"}


class YTMusic:
    def __init__(self, requests_session):
        self.count = 0

    def search(self, query, filter=None, limit=20):
        if query == "slow":
            time.sleep(30)
        if query == "offline":
            raise ConnectionError("no route to host")
        if query == "busy":
            raise YTMusicServerError("Server returned HTTP 503: Service Unavailable.\n")
        if query == "other shape":
            raise KeyError("Unable to find 'tabbedSearchResultsRenderer'")
        if query == "odd rows" and filter == "songs":
            wrong = [{**SONG, "artists": [None]}, {**SONG, "title": 7}, {**SONG, "duration_seconds": "x"}]
            return [*wrong, SONG]
        if query == "odd all" and filter == "songs":
            return [{**SONG, "artists": ["Miles"]}] * 3
        if query == "die":
            os._exit(3)
        if query == "die once":
            mark = os.path.join(os.environ["PYTHONPATH"], "died")
            if not os.path.exists(mark):
                open(mark, "w").close()
                os._exit(3)
        if query == "print":
            print("noise that is no answer")
        if filter is None:
            top = {"category": "Top result", "resultType": "artist", "artists": [MILES]}
            return [{**top, "thumbnails": pictures("miles")}, SONG]
        if query == "many":
            # As the site does it: twenty at a time, until there are enough.
            count = min(130, -(-limit // 20) * 20)
            return [{**SONG, "videoId": f"song{number:07}"} for number in range(count)]
        gone = {**SONG, "videoId": "song0000002", "isAvailable": False}
        return {
            "songs": [SONG, gone, {**SONG, "videoId": None}],
            "albums": [ALBUM],
            "artists": [ARTIST],
            "playlists": [PLAYLIST, PODCAST],
            "videos": [{**SONG, "videoId": "video000001", "resultType": "video", "album": None}],
            "podcasts": [PODCAST],
            "episodes": [
                {
                    "resultType": "episode",
                    "title": "Hour",
                    "videoId": "episode0001",
                    "podcast": {"name": "Talk", "id": "MPSPPLtalk"},
                }
            ],
        }[filter]

    def get_home(self, limit):
        shown = {"title": "Hits", "playlistId": "RDCLAKhits", "description": "A, B"}
        return [
            {"title": "Mixed", "contents": [ALBUM, {**shown, "thumbnails": []}, PODCAST]},
            {"title": "Songs only", "contents": [{**SONG, "resultType": None}]},
        ]

    def get_explore(self):
        return {
            "new_releases": [ALBUM],
            "moods_and_genres": [{"title": "Quiet", "params": "quiet=="}],
            "new_videos": [{**SONG, "videoId": "video000001", "album": None}],
        }

    def get_charts(self, country):
        rising = {"title": "Miles", "browseId": "UCmiles", "subscribers": "2M", "trend": "up"}
        chart = {"title": f"Top {country}", "playlistId": "PLtop", "thumbnails": []}
        return {"videos": [chart], "artists": [rising]}

    def get_mood_playlists(self, params):
        return [{"title": params, "playlistId": "RDCLAKquiet", "description": "A"}]

    def get_album(self, name):
        if name != "MPREb_blue":
            raise KeyError("Unable to find 'contents'")
        song = {**SONG, "album": "Blue", "thumbnails": None}
        more = {"description": "Made in two days.", "other_versions": [ALBUM]}
        return {**ALBUM, **more, "browseId": None, "tracks": [song]}

    def get_playlist(self, name, limit):
        assert not name.startswith("VL")
        if name == "PLlong":
            songs = [{**SONG, "videoId": f"song{number:07}"} for number in range(min(limit, 5000))]
            author = {"name": "Someone"}
            return {"title": "Long", "author": author, "tracks": songs, "trackCount": 5000}
        else:
            text = {**SONG, "duration_seconds": None, "duration": "1:02:03", "album": None}
            songs = [SONG, text]
        return {"title": "Best", "author": {"name": "Someone"}, "tracks": songs}

    def get_podcast(self, name, limit):
        episode = {
            "videoId": "episode0001",
            "title": "Hour",
            "description": "What was said",
            "duration": "1 hr 2 min",
            "date": "Dec 12",
            "thumbnails": pictures("hour"),
        }
        author = {"name": "Miles", "id": "UCmiles"}
        page = {"title": "Talk", "author": author, "description": "All of it"}
        return {**page, "episodes": [episode]}

    def get_artist(self, name):
        short = {**SONG, "duration": None, "duration_seconds": None, "views": "46M"}
        return {
            "name": "Miles",
            "thumbnails": pictures("miles"),
            "songs": {"browseId": "VLOLAKall", "results": [short]},
            "albums": {"results": [{**ALBUM, "resultType": None, "artists": []}]},
            "related": {"results": [{"title": "Chet", "browseId": "UCchet"}]},
            "description": "He played the trumpet.",
            "monthlyListeners": "7M",
            "videos": {"results": [{**SONG, "videoId": "video000001"}]},
        }

    def get_watch_playlist(self, videoId=None, playlistId=None, radio=False, limit=25):
        if videoId == "gone0000000":
            raise YTMusicServerError("No content returned by the server.")
        song = {"videoId": "song0000003", "title": "Next", "length": "3:05"}
        song = {**song, "artists": [MILES], "thumbnail": pictures("next")}
        lyrics = None if videoId == "instrumental" else "MPLYt" + str(videoId)
        return {"tracks": [{**song, "videoId": videoId}, song], "lyrics": lyrics}

    def get_lyrics(self, name, timestamps):
        if name.endswith("plain"):
            return {"lyrics": "one\n\ntwo", "hasTimestamps": False}
        line = lambda text, start, end: SimpleNamespace(text=text, start_time=start, end_time=end)
        return {"lyrics": [line("♪", 0, 900), line("one", 900, 2000)], "hasTimestamps": True}

    def get_song(self, name):
        if name == "silent0001":
            return {"playabilityStatus": {"status": "ERROR"}}
        offers = [{"mimeType": "video/mp4"}, {"mimeType": "audio/webm", "loudnessDb": -8.99}]
        return {"streamingData": {"adaptiveFormats": offers}}
