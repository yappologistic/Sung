"""A yt-dlp that finds the same sound for every song."""

import subprocess
import sys
import time


class TransportError(Exception):
    pass


class HTTPError(TransportError):
    pass


class ExtractorError(Exception):
    def __init__(self, text, cause=None):
        super().__init__(text)
        self.cause = cause


class GeoRestrictedError(ExtractorError):
    pass


class DownloadError(Exception):
    def __init__(self, text, cause):
        super().__init__(text)
        self.exc_info = (type(cause), cause, None)


class YoutubeDL:
    def __init__(self, options):
        self.options = options

    def __enter__(self):
        return self

    def __exit__(self, *error):
        pass

    def extract_info(self, address, download):
        name = address.rsplit("=", 1)[1]
        quick = "visionos" in self.options["extractor_args"].get("youtube", {}).get("player_client", [])
        if name == "riddle" and quick:
            raise DownloadError("ERROR", ExtractorError("Not available on this app"))
        if name.startswith("song") and not quick:
            raise DownloadError("ERROR", ExtractorError("the slow way for no reason"))
        if name == "closed" and quick:
            words = "Requested format is not available. Use --list-formats for a list"
            raise DownloadError("ERROR", ExtractorError(words))
        if name in ("private", "closed"):
            raise DownloadError("ERROR", ExtractorError("Private video"))
        if name == "abroad":
            words = "Video unavailable. The uploader has not made this video available in your country"
            raise DownloadError("ERROR", GeoRestrictedError(words))
        if name == "changed":
            words = "Unable to extract player version; please report this issue on  https://example.org"
            raise DownloadError("ERROR", ExtractorError(words, KeyError("player")))
        if name == "offers":
            words = "Requested format is not available. Use --list-formats for a list"
            raise DownloadError("ERROR", ExtractorError(words))
        if name == "often":
            inner = ExtractorError("Unable to download API page", HTTPError("HTTP Error 429: Too Many"))
            raise DownloadError("ERROR", inner)
        if name == "bot":
            words = "Sign in to confirm you’re not a bot. Use --cookies-from-browser or --cookies"
            raise DownloadError("ERROR", ExtractorError(words))
        if name == "grown":
            words = "Sign in to confirm your age. Use --cookies-from-browser or --cookies"
            raise DownloadError("ERROR", ExtractorError(words))
        if name == "cable":
            inner = ExtractorError("Unable to download API page", TransportError("timed out"))
            raise DownloadError("ERROR", inner)
        if name in ("song0000009", "silent0001"):
            # As long as it really takes, compared with the question how loud the song is.
            time.sleep(0.7)
        if name == "script":
            # As it does for the player's JavaScript, which here never ends.
            subprocess.run([sys.executable, "-c", "import time; time.sleep(100)"])
        return {
            "url": "https://sound.test/" + self.options["format"].split("/")[0],
            "http_headers": {"User-Agent": "player"},
            "duration": 212,
        }
