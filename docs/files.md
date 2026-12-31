# Where it keeps things

| What | Linux | Windows | macOS |
|---|---|---|---|
| Settings, and the last seven of earlier | `~/.config/sung-next` | `%APPDATA%\Sung` | `~/Library/Application Support/Sung` |
| Library, passwords and tokens | `~/.local/share/sung-next` | `%APPDATA%\Sung` | `~/Library/Application Support/Sung` |
| Kept songs and pictures, can be deleted | `~/.cache/sung-next` | `%LOCALAPPDATA%\Sung` | `~/Library/Caches/Sung` |

In the Flatpak these are `config`, `data` and `cache` in `~/.var/app/io.github.yappologistic.sung-next`,
each with `sung-next` in it.

## Before you share your settings

A password in the address of a proxy is in those files too, so leave them out. The programs that Sung
starts are told it as well. If what the settings name as the proxy is no address, Sung asks nothing of
the internet until you put it right under Settings, Desktop, and start it again.

## Somewhere else

`SUNG_NEXT_HOME=/some/folder` puts all of it there, for a try.
