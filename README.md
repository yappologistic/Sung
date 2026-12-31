<div align="center">

<img src="packaging/pictures/artist.png" alt="An artist's page in Sung, with the queue beside it and the player floating over the albums" width="100%">

<a href="https://buymeacoffee.com/e_gurl">
  <img src="https://cdn.buymeacoffee.com/buttons/v2/default-yellow.png" alt="Support Sung on Buy Me a Coffee" width="217" height="60">
</a>

# Sung

**YouTube Music, your music files and your music server. Native on Linux, Windows and macOS.**

[![Check](https://github.com/yappologistic/Sung/actions/workflows/check.yml/badge.svg)](https://github.com/yappologistic/Sung/actions/workflows/check.yml)
[![Release](https://img.shields.io/github/v/release/yappologistic/Sung)](https://github.com/yappologistic/Sung/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[Install](#install) · [Coming from the old Sung](#coming-from-the-old-sung) · [Keys](#keys) · [Working on it](#working-on-it)

</div>

Sung finds and plays songs, albums, artists and playlists of YouTube Music without an account. It is
written in Rust on the [Rune](https://github.com/anomalyco/rune) toolkit, with no browser inside.

- **Your music too**: local files and folders, Navidrome and other Subsonic servers, Jellyfin, and
  Apple Music through a running [Cider](https://cider.sh). Playlists can mix them.
- **Discover**: what is new, the charts of 68 countries, and playlists for every mood; podcasts, and
  news from the artists you follow.
- **A library of its own**: likes, playlists in folders, smart playlists, pins on Home and in the rail,
  history and statistics stay on this computer. In a wide window songs stand in the columns you choose
  and are sorted by any of them, and the genres of your files have a place of their own.
  Songs can be dragged to a playlist or into the queue.
- **Look inside** an album or a playlist without leaving the page: its cover opens where it stands,
  songs play from it, and it goes back.
- **Your taste**: what is not for you never plays by itself, songs can have one to five stars, and a
  smart playlist fills itself by both, by year, genre and how often or how long ago you heard a song.
  Explicit songs can be marked.
- **Lyrics** that follow the song, or your own LRC files. If you like, words light up one by one where
  the source times them, second voices stand smaller, other alphabets have Latin letters beneath, and
  lines follow one another up, with a light on the one that is sung and its word a little higher.
- **Sound**: quiet and loud songs play about equally loud, songs join without a gap, overlap, or are
  blended by how they end and begin, and played songs can be kept for later. A tone for each output,
  rooms, slowed and sped up songs, a quieter singer, and headphones that sound like loudspeakers.
- **Looks**: light and dark, any colour you like, from the cover, from Noctalia or from
  [a file of your own](#colours-of-your-own), any font that is installed, covers that move, a
  visualiser and a mini player in four shapes, whose cover can move too.
- **Stages**: the playing page as one cover, as records to leaf through, as a horizon, as words,
  across the whole window or as the video of the song, before a backdrop you choose, as strong or as
  soft as you like, and behind every page if you want. It can fill the screen, and its controls go
  away until you move. Snow, petals, leaves or fireflies fall if you ask for them.
- **Part of the desktop**: media keys, notifications, and one window however often it is started. The
  music can go on without the window, with a sign in the tray, and bars and scripts can steer it. It
  keeps the computer awake or saves its battery if you want that, stops at any time of day, goes
  through a proxy where a network needs one, and can [show what plays on Discord](#on-discord). It
  speaks English and Spanish, and [your language](#languages) if you translate it.

## Install

Take the file for your computer from the
[latest release](https://github.com/yappologistic/Sung/releases/latest). There is nothing else to
install on Windows and macOS, nor with the Flatpak.

| System | File |
|---|---|
| Windows 10 and 11 | `windows-x86_64-setup.exe`, or `windows-aarch64-setup.exe` for ARM |
| Windows, without installing | `windows-x86_64.zip` or `windows-aarch64.zip`; start `Sung.exe` in it |
| macOS 13 and later | `macos-aarch64.dmg` for Apple silicon, `macos-x86_64.dmg` for Intel |
| Linux, with everything it needs | `linux-x86_64.flatpak` or `linux-aarch64.flatpak`, see [Flatpak](#flatpak) |
| Linux, with the programs of the system | `linux-x86_64.tar.gz` or `linux-aarch64.tar.gz`, see [below](#linux) |

Windows and macOS are new here and still a beta. Sung is signed by nobody whom Microsoft or Apple
know, so both warn before its first start:

- **Windows**: choose *More info*, then *Run anyway*. The installer asks for no administrator.
- **macOS**: drag Sung to Applications and open it once. Then choose *Open Anyway* in System Settings
  under Privacy & Security, and open it again.

If YouTube has changed something and songs stop playing, *Update* beside *Reading YouTube* in Settings
often helps.

### Linux

Sung is made and tried on Wayland. It needs `ffmpeg`, Python 3 with `yt-dlp` and `ytmusicapi`, and
PipeWire. It asks YouTube itself and turns to
the two Python programs for what it does not understand. The first start says what is missing. A
graphics driver with Vulkan draws the window; without one the processor does.

    # Arch, CachyOS
    sudo pacman -S --needed ffmpeg yt-dlp python-ytmusicapi libpipewire alsa-lib
    # Debian and Ubuntu
    sudo apt install ffmpeg python3-venv libpipewire-0.3-0 libasound2t64
    # Fedora, with ffmpeg from RPM Fusion
    sudo dnf install ffmpeg python3 pipewire-libs alsa-lib

Where the distribution has no `ytmusicapi`, or an old `yt-dlp`, give Sung its own:

    python3 -m venv ~/.local/lib/sung/runtime
    ~/.local/lib/sung/runtime/bin/pip install --upgrade 'yt-dlp[default]' ytmusicapi

Behind a SOCKS proxy they need `python-pysocks` too, or `pysocks` with the second line.

The second line is also the cure when YouTube has changed something and songs stop playing. If
Sung says that YouTube refuses for now, too much was asked of it from your connection. That ends by
itself.

A JavaScript runtime (`deno`, `node`, `quickjs` or `bun`) is used if there is one; without it YouTube
cuts some songs off. Covers that move and are WebP files need ffmpeg 9.0 or later.

Then install it. It needs glibc 2.39 or later, which Arch, Fedora 40, Ubuntu 24.04 and Debian 13
have.

    curl -fsSL https://raw.githubusercontent.com/yappologistic/Sung/main/install.sh | bash

That fetches the [latest release](https://github.com/yappologistic/Sung/releases/latest), makes sure
that it is what the release says it is, and puts it under `~/.local`. Open **Sung** from the menu of
your desktop, or run `~/.local/bin/sung-next`. The same line brings it up to date. Another place is
named behind it, and `--remove` takes it away again and leaves the library alone:

    curl -fsSL https://raw.githubusercontent.com/yappologistic/Sung/main/install.sh | bash -s -- --prefix /some/place
    curl -fsSL https://raw.githubusercontent.com/yappologistic/Sung/main/install.sh | bash -s -- --remove

If you would rather not run a script from the internet, take the archive from the release, unpack it
and install it with the script inside, which knows a place and `--remove` too:

    tar -xf sung-next-*-linux-x86_64.tar.gz
    ./sung-next-*/install.sh

### Flatpak

Any distribution with [Flatpak](https://flatpak.org/setup/) can run this one. In the folder of the
file:

    flatpak install --user ./sung-next-*-linux-x86_64.flatpak

It fetches the runtime from Flathub, which brings ffmpeg and Python, and has `yt-dlp`, `ytmusicapi`
and a JavaScript runtime in it. Open **Sung** from the menu, or run
`flatpak run io.github.yappologistic.sung-next`, which takes the [words](#from-bars-and-scripts) for
bars and scripts too.

- **It does not update itself**, and neither does `flatpak update`: install the file of the next
  release the same way. *Update* beside *Reading YouTube* works, and so does the update of the runtime.
- It sees your Music folder, and other folders once you have added them in Sung. It writes to neither.
- What it keeps is under `~/.var/app/io.github.yappologistic.sung-next`, apart from that of a Sung
  installed otherwise. The library of the [old Sung](#coming-from-the-old-sung) can be copied.
- Covers that move and are WebP files stand still until the runtime has ffmpeg 9.0.
- `--quit` ends it, but does not wait until it has ended.
- It does not see Discord. If you want [that](#on-discord), allow it once with your number, and start
  Discord before Sung:

      flatpak override --user --filesystem=xdg-run/discord-ipc-0 --env=SUNG_DISCORD_APP_ID=123456789012345678 io.github.yappologistic.sung-next

`flatpak uninstall io.github.yappologistic.sung-next` takes it away again; with `--delete-data` your
library goes too.

### Built here

For Arch there is a `PKGBUILD` in `packaging/arch`; run `makepkg -si` there. Anywhere else:

    # Arch
    sudo pacman -S --needed rustup clang cmake pkgconf libpipewire alsa-lib
    # Debian and Ubuntu, with Rust from https://rustup.rs
    sudo apt install build-essential libclang-dev cmake pkg-config libpipewire-0.3-dev libasound2-dev

    git clone https://github.com/yappologistic/Sung.git
    cd Sung
    cargo xtask install

`--prefix /usr/local` is another place, `--destdir` is for whoever makes a package, and
`cargo xtask uninstall` with the same words takes the files away again.

On Windows Rust needs the Build Tools for Visual Studio with CMake and Clang in them, and on macOS the
command line tools of Xcode and CMake. `ffmpeg` and Python with `yt-dlp` and `ytmusicapi` have to be
on the `PATH` there, or in a folder beside the program as in the packages, which
`packaging/windows.sh` and `packaging/macos.sh` make.

`rust-toolchain.toml` picks Rust 1.100. The build takes ten minutes or more. To try it without
installing: `cargo run --release`.

## Coming from the old Sung

Up to 0.12 Sung was another program, in C++ and Qt. This one is written anew, is called `sung-next`
and shares no files with it, so both can be installed at once. On its first start it offers to copy
your likes, playlists and history; Settings has the same line later. Your old library is only read.

Not everything came along: the token for ListenBrainz and the login of a music server have to be given
once more, and album covers from MusicBrainz are gone.

To remove the old program and keep its library:

    rm ~/.local/bin/sung ~/.local/share/applications/sung.desktop

Leave `~/.local/lib/sung` where it is: the new one uses the `yt-dlp` and `ytmusicapi` in it. The last
state of the old code has the tag [`v0.12.0`](https://github.com/yappologistic/Sung/tree/v0.12.0).

## Where it keeps things

| What | Linux | Windows | macOS |
|---|---|---|---|
| Settings, and the last seven of earlier | `~/.config/sung-next` | `%APPDATA%\Sung` | `~/Library/Application Support/Sung` |
| Library, passwords and tokens | `~/.local/share/sung-next` | `%APPDATA%\Sung` | `~/Library/Application Support/Sung` |
| Kept songs and pictures, can be deleted | `~/.cache/sung-next` | `%LOCALAPPDATA%\Sung` | `~/Library/Caches/Sung` |

In the Flatpak these are `config`, `data` and `cache` in `~/.var/app/io.github.yappologistic.sung-next`,
each with `sung-next` in it.

A password in the address of a proxy is in those files too, so leave them out if you share your
settings. The programs that Sung starts are told it as well. If what the settings name as the proxy
is no address, Sung asks nothing of the internet until you put it right under Settings, Desktop, and
start it again.

`SUNG_NEXT_HOME=/some/folder` puts all of it there, for a try.

## Colours of your own

Write a `colours.toml` into the folder of the settings and choose it under Settings, Appearance,
Colour. Sung follows the file while it is open in your editor. Every line may be left out.

```toml
[dark]
accent = "#e0a458"
surface = "#1b1d23"
text = "#f2ecdf"

[light]
accent = "#8a4b08"
surface = "#fbf7f0"
text = "#2a2118"
```

Text that would be hard to read on the surface is made darker or lighter until it is not. If the file
has a mistake, Sung names the line and stays as it was.

[Matugen](https://github.com/InioX/matugen) can write it from your wallpaper. Keep this as
`~/.config/matugen/templates/sung.toml`:

```toml
[dark]
accent = "{{colors.primary.dark.hex}}"
surface = "{{colors.surface.dark.hex}}"
text = "{{colors.on_surface.dark.hex}}"

[light]
accent = "{{colors.primary.light.hex}}"
surface = "{{colors.surface.light.hex}}"
text = "{{colors.on_surface.light.hex}}"
```

and name it in `~/.config/matugen/config.toml`:

```toml
[templates.sung]
input_path = "~/.config/matugen/templates/sung.toml"
output_path = "~/.config/sung-next/colours.toml"
```

On Linux *Window transparency* in the same part of Settings lets the desktop show through, as far as
titles can still be read. A blur behind it is a matter of your compositor.

## Keys

| Key | What it does |
|---|---|
| Space | Play or pause; on the cover of an album or a playlist, look inside it where it stands |
| Left, Right | Back or forward 10 seconds; with Shift 0.1 seconds |
| Ctrl+Left, Ctrl+Right | Previous or next song |
| Ctrl+Up, Ctrl+Down, M | Volume, mute |
| Ctrl+K | Search |
| Ctrl+1 to Ctrl+4 | Home, search, library, Discover |
| Ctrl+Shift+P | Quick actions: type what you want to do |
| Ctrl+L, Ctrl+Y | Queue, lyrics |
| Shift+click, Ctrl+C | Mark lines of lyrics, copy them |
| F11, Ctrl+M | Now playing, mini player |
| S, B, F | On the playing page: next stage, next backdrop, fill the screen |
| F1 | All keys |

All but the marking of lyrics can be others: press a row on the page of keys, then the keys you want.
An action can have two. Like, shuffle and repeat have none until you give them one.

## From bars and scripts

These words steer the Sung that is open, for keys of the desktop, bars and scripts:

| Word | What it does |
|---|---|
| `--play-pause`, `--next`, `--previous` | What they say |
| `--play WORDS`, `--play LINK` | Play the first song with these words, from your library or else from YouTube Music, or what a link leads to |
| `--play` | Go on playing. With an empty queue it goes on with what you heard last, or else plays your liked songs or your library, as the play button, Space and the media key do |
| `--queue WORDS`, `--queue LINK` | Put it at the end of the queue |
| `--volume 40`, `+5`, `-5` | Set the volume, in percent |
| `--seek 1:30`, `+10`, `-10` | Go to a place in the song |
| `--like`, `--shuffle` | The other way round, or `on` or `off` |
| `--repeat` | The next way, or `off`, `all` or `one` |
| `--show` | Bring the window to the front |
| `--quit` | End Sung, and wait until it has ended |
| `--status` | Say what plays, as a line of JSON |
| `--follow` | Say it again whenever it changes, until it is stopped |

A line has `status` (`playing`, `paused`, `loading`, `stopped`, `failed` or `closed`), `title`,
`artist`, `album`, `cover`, `position` and `length` in seconds, `volume`, `muted`, `shuffle`, `repeat`,
`liked` and `queue`, and `text`, `tooltip` and `class` for bars. In Waybar:

    "custom/sung": {
        "exec": "sung-next --follow",
        "return-type": "json",
        "escape": true,
        "on-click": "sung-next --play-pause",
        "on-scroll-up": "sung-next --volume +5",
        "on-scroll-down": "sung-next --volume -5"
    }

`--follow` goes on while Sung is closed and reports it when it opens. All of this goes over the bus of
your own session, which no other person on the computer can reach.

## On Discord

Sung can show the song and its artist on your Discord profile as *Listening*, with a bar while it plays
at its usual speed. Discord wants every program to have an application of its own there, and Sung has
none yet, so for now you give it one of yours: make one in the
[Discord Developer Portal](https://discord.com/developers/applications), whose name is what your
profile will say, and start Sung with its Application ID:

    SUNG_DISCORD_APP_ID=123456789012345678 sung-next

*Show the song on Discord* then stands under Settings, Desktop, and is off until you turn it on. Who
builds Sung can put the number into `APPLICATION_ID` in `crates/sung-desktop/src/discord.rs` instead.

It is cleared when the music pauses, while *Private listening* is on, and when Sung ends. Sung talks
only to the Discord on this computer. Covers of YouTube Music and Apple Music go along as their
address; songs of your own files and servers go without a picture.

## Languages

Sung speaks English and Spanish. It follows the system, or Settings, Appearance, *Language*. Titles,
names and the words on the command line stay as they are.

The words of each language are one file, such as `crates/sung-language/languages/es.po`, which any
editor for gettext opens (Poedit, for one) and any other editor too. To make one better, change what
stands behind `msgstr`. What is in braces, as in `{count}`, stays as it is.

To add a language, French for example:

1. `cargo xtask languages fr` makes `fr.po` with everything there is to translate. Put the rule for its
   plurals behind `Plural-Forms` at the top.
2. Translate it. `cargo xtask tidy` says what is still missing.
3. Add a line for it under `languages!` in `crates/sung-language/src/lib.rs`.

In the code, words for the screen are written as `tr!("Next song")`, and `cargo xtask languages` puts new
ones into every file.

## Working on it

`ARCHITECTURE.md` is a map of the code. `cargo xtask check` is the gate for a change; it needs
[cargo-nextest](https://nexte.st), and asks `desktop-file-validate` and `appstreamcli` about the files
in `packaging` when they are installed.

## Licence

MIT, see `LICENSE`. The font is Google Sans Flex (SIL Open Font License 1.1), the icons are
Lucide (ISC License). The licences of all parts are in every package, on Linux
in `share/licenses/sung-next`.

Sung is an independent project and is not affiliated with Google, YouTube, Apple or Cider.
