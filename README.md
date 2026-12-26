<div align="center">

<img src="packaging/pictures/artist.png" alt="An artist's page in Sung, with the queue beside it and the player floating over the albums" width="100%">

<a href="https://buymeacoffee.com/e_gurl">
  <img src="https://cdn.buymeacoffee.com/buttons/v2/default-yellow.png" alt="Support Sung on Buy Me a Coffee" width="217" height="60">
</a>

# Sung

**YouTube Music, your music files and your music server. Native on Linux.**

[![Check](https://github.com/yappologistic/Sung/actions/workflows/check.yml/badge.svg)](https://github.com/yappologistic/Sung/actions/workflows/check.yml)
[![Release](https://img.shields.io/github/v/release/yappologistic/Sung)](https://github.com/yappologistic/Sung/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[Install](#install) · [Coming from the old Sung](#coming-from-the-old-sung) · [Keys](#keys) · [Working on it](#working-on-it)

</div>

Sung finds and plays songs, albums, artists and playlists of YouTube Music without an account. It is
written in Rust on the [Rune](https://github.com/anomalyco/rune) toolkit, with no browser inside.

- **Your music too**: local files and folders, Navidrome and other Subsonic servers, Jellyfin, and
  Apple Music through a running [Cider](https://cider.sh). Playlists can mix them.
- **A library of its own**: likes, playlists, smart playlists, pins on Home, history and statistics
  stay on this computer.
- **Lyrics** that follow the song, or your own LRC files.
- **Sound**: quiet and loud songs play about equally loud, songs join without a gap or overlap, and
  played songs can be kept for later.
- **Looks**: light and dark, a colour of your choice, from the cover or from Noctalia, covers that
  move, a visualiser and a mini player.
- **Part of the desktop**: media keys, notifications, and one window however often it is started.

## Install

Sung runs on Linux, on x86_64 and aarch64. It is made and tried on Wayland.

### What it needs

`ffmpeg`, Python 3 with `yt-dlp` and `ytmusicapi`, and PipeWire. Sung asks YouTube itself and turns to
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

The second line is also the cure when YouTube has changed something and songs stop playing. If
Sung says that YouTube refuses for now, too much was asked of it from your connection. That ends by
itself.

A JavaScript runtime (`deno`, `node`, `quickjs` or `bun`) is used if there is one; without it YouTube
cuts some songs off. Covers that move and are WebP files need ffmpeg 9.0 or later.

### Ready to run

Take the archive for your machine from the [latest release](https://github.com/yappologistic/Sung/releases/latest).
It needs glibc 2.39 or later, which Arch, Fedora 40, Ubuntu 24.04 and Debian 13 have.

    tar -xf sung-next-*-linux-x86_64.tar.gz
    ./sung-next-*/install.sh

That puts it under `~/.local`; name another place after it, such as `/usr/local`. Open **Sung** from
the menu of your desktop, or run `~/.local/bin/sung-next`. `./install.sh --remove` takes it away again
and leaves the library alone.

### Built here

For Arch there is a `PKGBUILD` in `packaging/arch`; run `makepkg -si` there. Anywhere else:

    # Arch
    sudo pacman -S --needed rustup clang cmake pkgconf libpipewire alsa-lib
    # Debian and Ubuntu, with Rust from https://rustup.rs
    sudo apt install build-essential libclang-dev cmake pkg-config libpipewire-0.3-dev libasound2-dev

    git clone https://github.com/yappologistic/Sung.git
    cd Sung
    cargo xtask install

`rust-toolchain.toml` picks Rust 1.100. The build takes ten minutes or more. `--prefix /usr/local` is
another place, `--destdir` is for whoever makes a package, and `cargo xtask uninstall` with the same
words takes the files away again. To try it without installing: `cargo run --release`.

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

| What | Where |
|---|---|
| Settings | `~/.config/sung-next` |
| Library, passwords and tokens | `~/.local/share/sung-next` |
| Kept songs and pictures, can be deleted | `~/.cache/sung-next` |

`SUNG_NEXT_HOME=/some/folder` puts all three there, for a try.

## Keys

| Key | What it does |
|---|---|
| Space | Play or pause |
| Left, Right | Back or forward 10 seconds; with Shift 0.1 seconds |
| Ctrl+Left, Ctrl+Right | Previous or next song |
| Ctrl+Up, Ctrl+Down, M | Volume, mute |
| Ctrl+K | Search |
| Ctrl+Shift+P | Quick actions: type what you want to do |
| Ctrl+L, Ctrl+Y | Queue, lyrics |
| F11, Ctrl+M | Now playing, mini player |
| F1 | All keys |

`sung-next --play-pause`, `--next` and `--previous` steer the player that runs, for keys of the desktop.

## Working on it

`ARCHITECTURE.md` is a map of the code. `cargo xtask check` is the gate for a change; it needs
[cargo-nextest](https://nexte.st), and asks `desktop-file-validate` and `appstreamcli` about the files
in `packaging` when they are installed.

## Licence

MIT, see `LICENSE`. The font is Google Sans Flex (SIL Open Font License 1.1), the icons are
Lucide (ISC License). `cargo xtask install` writes the licences of all parts to
`share/licenses/sung-next`.

Sung is an independent project and is not affiliated with Google, YouTube, Apple or Cider.
