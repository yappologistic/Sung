<div align="center">

<img src="packaging/io.github.yappologistic.sung-next.svg" alt="" width="96" height="96">

# Sung

**A music player that looks alive.**<br>
YouTube Music without an account, your own files and your music server, in one window.

[![Release](https://img.shields.io/github/v/release/yappologistic/Sung?label=release)](https://github.com/yappologistic/Sung/releases/latest)
[![Check](https://github.com/yappologistic/Sung/actions/workflows/check.yml/badge.svg)](https://github.com/yappologistic/Sung/actions/workflows/check.yml)
[![Systems](https://img.shields.io/badge/runs%20on-Linux%20%7C%20Windows%20%7C%20macOS-444)](#install)
[![License: MIT](https://img.shields.io/badge/license-MIT-444)](LICENSE)
[![Buy me a coffee](https://img.shields.io/badge/buy%20me%20a%20coffee-ffdd00?logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/e_gurl)

[**Install**](#install) · [What it does](#what-it-does) · [Keys](#keys) · [Guides](#guides) · [Contribute](#contribute)

<picture>
<source media="(prefers-color-scheme: dark)" srcset="packaging/pictures/home-dark.webp">
<img src="packaging/pictures/home-light.webp" alt="Home in Sung: albums to go back to, what is pinned, what is new, and the player floating over them" width="100%">
</picture>

</div>

Sung is a native program, written in Rust on the [Rune](https://github.com/anomalyco/rune) toolkit.
There is no browser inside, no account to make and no telemetry: your library, your history and your
settings stay on your computer.

## What it does

### Plays everything you have

- **YouTube Music**: songs, albums, artists, playlists and videos, new releases, the charts of 68
  countries, playlists for every mood, and podcasts. No account.
- **Your files**: folders on your computer, sorted by album, artist and genre.
- **Your server**: Navidrome and other Subsonic servers, and Jellyfin.
- **Apple Music**, through a running [Cider](https://cider.sh).

One playlist can mix all of them.

### Lyrics that move with the voice

<picture>
<source media="(prefers-color-scheme: dark)" srcset="packaging/pictures/lyrics-dark.webp">
<img src="packaging/pictures/lyrics-light.webp" alt="The lyrics of a song, with light that has reached the middle of a word" width="100%">
</picture>

Light runs through every word and every letter while it is sung. Where only the time of a line is known,
Sung works out the rest of it. Choose letters, words or whole lines under *Light up*. Second voices are
smaller, other alphabets can have Latin letters beneath, and you can use your own LRC files. Mark a few
lines to copy them, or press one to go there.

Sung asks lrclib.net for them, by title, artist, album and length. *Find lyrics online* turns that off.

### A page for the song that plays

<picture>
<source media="(prefers-color-scheme: dark)" srcset="packaging/pictures/flow-dark.webp">
<img src="packaging/pictures/flow-light.webp" alt="The stage Flow: the cover and the lyrics over the colours of the cover, which move" width="100%">
</picture>

In *Flow* the colours of the cover move behind it like something liquid. Or show the song as one cover, as
records to leaf through, as a horizon, as words, across the whole window or as its video. It fills the
screen, and the controls step aside until you move. Snow, petals, leaves or fireflies fall if you ask for
them.

<div align="center">

<picture>
<source media="(prefers-color-scheme: dark)" srcset="packaging/pictures/records-dark.webp">
<img src="packaging/pictures/records-light.webp" alt="Records to leaf through" width="32%">
</picture>
<picture>
<source media="(prefers-color-scheme: dark)" srcset="packaging/pictures/horizon-dark.webp">
<img src="packaging/pictures/horizon-light.webp" alt="A cover that sets behind mountains" width="32%">
</picture>
<picture>
<source media="(prefers-color-scheme: dark)" srcset="packaging/pictures/words-dark.webp">
<img src="packaging/pictures/words-light.webp" alt="The line that is sung, across the page" width="32%">
</picture>

</div>

All glass on this page takes the colour of the cover, and the queue goes along when the next song begins.

### Looks the way you want

Light and dark, any colour, the colours of the cover or [a file of your own](docs/colours.md), any font
that is installed, covers that move, glass as clear as you like, and a mini player in four shapes.

### Sounds right

- Quiet and loud songs play about equally loud.
- Songs follow without a gap, fade into each other, or are blended by how they end and begin.
- An equaliser for each output, rooms, other speeds, a quieter singer, and headphones that sound like
  loudspeakers.
- Songs can be kept for later, for when there is no network.

### Knows your taste

- Likes, stars, playlists in folders, and smart playlists that fill themselves by genre, year, stars and
  how often or how long ago you heard a song.
- What you mark as not for you never plays by itself.
- History, statistics and news from the artists you follow.

### Feels at home on your desktop

- Media keys, notifications, a tray icon and a timer for sleep.
- [Bars and scripts](docs/scripts.md) can steer it, and [Discord](docs/discord.md) can show what plays.
- English and Spanish, and [your language](#languages) if you translate it.

## Install

Everything is on the page of the [**latest release**](https://github.com/yappologistic/Sung/releases/latest).

| System | Take |
|---|---|
| **Windows** 10 and 11 | `windows-x86_64-setup.exe`, or `windows-aarch64-setup.exe` for ARM.<br>Without installing: the `.zip`, with `Sung.exe` in it |
| **macOS** 13 and later | `macos-aarch64.dmg` for Apple silicon, `macos-x86_64.dmg` for Intel |
| **Linux**, any distribution | the [Flatpak](#flatpak), with everything it needs |
| **Linux**, with your system's own programs | the line below, or the `.tar.gz` |

```sh
curl -fsSL https://raw.githubusercontent.com/yappologistic/Sung/main/install.sh | bash
```

It checks the download against the release and puts Sung under `~/.local`. Run it again to update. What
Sung needs there, and how to remove it, is in the [guide for Linux](docs/install.md#linux).

> [!NOTE]
> Windows and macOS are still a beta, and Sung is not signed there, so both warn at the first start.
>
> - **Windows**: choose *More info*, then *Run anyway*. The installer asks for no administrator.
> - **macOS**: drag Sung to Applications and open it once. Then choose *Open Anyway* in System Settings
>   under Privacy & Security, and open it again.

### Flatpak

```sh
flatpak install --user ./sung-next-*-linux-x86_64.flatpak
```

Run this in the folder of the file, for `aarch64` with that name. It does not update itself: install the
next release the same way. [What is different in it](docs/install.md#flatpak).

### If songs stop playing

YouTube changes now and then. *Update* beside *Reading YouTube*, under Settings, Playback, often helps. If Sung says
that YouTube refuses for now, too much was asked of it from your connection, and that ends by itself.

## Keys

| Key | What it does |
|---|---|
| <kbd>Space</kbd> | Play or pause. On a cover, look inside the album without leaving the page |
| <kbd>Ctrl</kbd> <kbd>K</kbd> | Search |
| <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>P</kbd> | Quick actions: type what you want to do |
| <kbd>←</kbd> <kbd>→</kbd> | Back or forward 10 seconds; with <kbd>Ctrl</kbd> the previous or next song |
| <kbd>Ctrl</kbd> <kbd>↑</kbd> <kbd>↓</kbd>, <kbd>M</kbd> | Volume, mute |
| <kbd>Ctrl</kbd> <kbd>L</kbd>, <kbd>Ctrl</kbd> <kbd>Y</kbd> | Queue, lyrics |
| <kbd>F11</kbd>, <kbd>Ctrl</kbd> <kbd>M</kbd> | Now playing, mini player |
| <kbd>S</kbd> <kbd>B</kbd> <kbd>F</kbd> | On the playing page: next stage, next backdrop, fill the screen |
| <kbd>F1</kbd> | All keys |

Press a row on the page of all keys to give it others.

## Guides

| Guide | What is in it |
|---|---|
| [Install on Linux, and build it](docs/install.md) | What it needs, Flatpak, other places, building from the source |
| [Colours of your own](docs/colours.md) | A file with your colours, or the ones of your wallpaper |
| [Bars and scripts](docs/scripts.md) | Every word Sung takes on the command line, and Waybar |
| [Discord](docs/discord.md) | Show what plays on your profile |
| [Where it keeps things](docs/files.md) | Settings, library and cache on each system |
| [Languages](docs/languages.md) | Make a translation better, or add one |

### Colours of your own

Sung can take its whole scheme from a file and follows it while you edit it.
[The guide](docs/colours.md) has an example and a template for Matugen, which writes the file from your
wallpaper.

### Languages

Sung speaks English and Spanish. All words of a language are in one file that any editor for
translations opens. [The guide](docs/languages.md) says how to improve one or begin another.

## Coming from the old Sung

Up to 0.12 Sung was another program, in C++ and Qt. This one is written anew, is called `sung-next` and
shares no files with it, so both can be installed at once. On its first start it offers to copy your
likes, playlists and history, and only reads the old library.

<details>
<summary>What does not come along, and how to remove the old one</summary>

The token for ListenBrainz and the login of a music server have to be given once more, and album covers
from MusicBrainz are gone. To copy later, use the line in Settings.

To remove the old program and keep its library:

```sh
rm ~/.local/bin/sung ~/.local/share/applications/sung.desktop
```

Leave `~/.local/lib/sung` where it is: the new one uses the `yt-dlp` and `ytmusicapi` in it. The last
state of the old code has the tag [`v0.12.0`](https://github.com/yappologistic/Sung/tree/v0.12.0).

</details>

## Contribute

A bug or an idea is welcome as an [issue](https://github.com/yappologistic/Sung/issues), and a
[translation](docs/languages.md) as much as code.

[`ARCHITECTURE.md`](ARCHITECTURE.md) is a map of the code. `cargo run --release` tries it, and
`cargo xtask check` is the gate for a change; it needs [cargo-nextest](https://nexte.st), and asks
`desktop-file-validate` and `appstreamcli` about the files in `packaging` when they are installed.

If you like Sung, you can [buy me a coffee](https://buymeacoffee.com/e_gurl).

## Licence

MIT, see [`LICENSE`](LICENSE), with Apache License 2.0 for the colour rules and shadows of the glass. The
font is Google Sans Flex (SIL Open Font License 1.1), the icons are Lucide (ISC License). The licences of
all parts are in every package, on Linux in `share/licenses/sung-next`.

Sung is an independent project and is not affiliated with Google, YouTube, Apple or Cider.
