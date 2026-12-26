"""Finds songs at the server whose address is in the file `address` beside these modules.

`gone-*` is not available, `expires-*` gets an address that has run out the first time,
`never-*` every time, `fickle-*` always from the loader that was made first, and everything else
gets a good one. `adult-*` is only for somebody who is signed in.
"""

import os
import time


class DownloadError(Exception):
    pass


COUNT = {}
LOADERS = []


class YoutubeDL:
    def __init__(self, options):
        self.options = options
        LOADERS.append(self)

    def __enter__(self):
        return self

    def __exit__(self, *error):
        pass

    def jar(self):
        """What the file with cookies holds, the way the real one takes it."""
        cookies = self.options.get("cookiefile")
        return cookies.getvalue() if cookies else ""

    def extract_info(self, address, download):
        name = address.rsplit("=", 1)[1]
        if name.startswith("gone"):
            raise DownloadError("Video unavailable")
        if name.startswith("said"):
            # The loudness is known before a real address is, which takes seconds.
            asked = os.path.join(os.environ["PYTHONPATH"], "asked-" + name)
            while not os.path.exists(asked):
                time.sleep(0.01)
            time.sleep(0.2)
        if name.startswith("adult") and "SID" not in self.jar():
            raise DownloadError("Sign in to confirm your age")
        COUNT[name] = COUNT.get(name, 0) + 1
        old = name.startswith("never") or (name.startswith("expires") and COUNT[name] == 1)
        old = old or (name.startswith("fickle") and LOADERS[0] is self)
        kind = "webm" if "[ext=webm]" in self.options["format"].split("/")[0] else "m4a"
        with open(os.path.join(os.environ["PYTHONPATH"], "address")) as file:
            server = file.read()
        state = "old" if old else "good"
        return {"url": f"{server}/{state}/{name}.{kind}", "http_headers": {"X-Player": "yes"}}
