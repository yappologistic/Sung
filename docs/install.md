# Install on Linux, and build it

Windows and macOS need nothing but the file from the
[latest release](https://github.com/yappologistic/Sung/releases/latest). On Linux there are three ways:

- the [Flatpak](#flatpak), which brings everything along and runs on any distribution
- the [installer](#linux), which uses the programs of your system
- [building it](#build-it) yourself

## Linux

It needs glibc 2.39 or later, which Arch, Fedora 40, Ubuntu 24.04 and Debian 13 have. Sung is made and
tried on Wayland.

### 1. What it needs

`ffmpeg`, PipeWire, and Python 3 with `yt-dlp` and `ytmusicapi`.

```sh
# Arch, CachyOS
sudo pacman -S --needed ffmpeg yt-dlp python-ytmusicapi libpipewire alsa-lib
# Debian and Ubuntu
sudo apt install ffmpeg python3-venv libpipewire-0.3-0 libasound2t64
# Fedora, with ffmpeg from RPM Fusion
sudo dnf install ffmpeg python3 pipewire-libs alsa-lib
```

Where the distribution has no `ytmusicapi`, or an old `yt-dlp`, give Sung its own:

```sh
python3 -m venv ~/.local/lib/sung/runtime
~/.local/lib/sung/runtime/bin/pip install --upgrade 'yt-dlp[default]' ytmusicapi
```

The first start says what is missing. Good to have as well:

- **A graphics driver with Vulkan** draws the window. Without one the processor does.
- **A JavaScript runtime**: `deno`, `node`, `quickjs` or `bun`. Without one YouTube cuts some songs off.
- **ffmpeg 9.0 or later**, for covers that move and are WebP files.
- **`python-pysocks`** behind a SOCKS proxy, or `pysocks` with the second line above.

### 2. Sung itself

```sh
curl -fsSL https://raw.githubusercontent.com/yappologistic/Sung/main/install.sh | bash
```

This fetches the latest release, makes sure that it is what the release says it is, and puts it under
`~/.local`. Open **Sung** from the menu of your desktop, or run `~/.local/bin/sung-next`.

| To | Run |
|---|---|
| update it | the same line again |
| put it somewhere else | the same line with ` -s -- --prefix /some/place` behind `bash` |
| remove it, and keep the library | the same line with ` -s -- --remove` behind `bash` |

If you would rather not run a script from the internet, take the archive from the release. The script in
it knows `--prefix` and `--remove` too:

```sh
tar -xf sung-next-*-linux-x86_64.tar.gz
./sung-next-*/install.sh
```

### When songs stop playing

YouTube has changed something. *Update* beside *Reading YouTube* in Settings often helps, and so does the
line with `pip` above. If Sung says that YouTube refuses for now, too much was asked of it from your
connection. That ends by itself.

## Flatpak

Any distribution with [Flatpak](https://flatpak.org/setup/) can run this one. In the folder of the file:

```sh
flatpak install --user ./sung-next-*-linux-x86_64.flatpak
```

It fetches the runtime from Flathub, which brings ffmpeg and Python, and has `yt-dlp`, `ytmusicapi` and
a JavaScript runtime in it. Open **Sung** from the menu, or run
`flatpak run io.github.yappologistic.sung-next`, which takes the [words for scripts](scripts.md) too.

What is different in it:

- **It does not update itself**, and neither does `flatpak update`: install the file of the next release
  the same way. *Update* beside *Reading YouTube* works, and so does the update of the runtime.
- It sees your Music folder, and other folders once you have added them in Sung. It writes to neither.
- What it keeps is under `~/.var/app/io.github.yappologistic.sung-next`, apart from that of a Sung
  installed otherwise. The library of the old Sung can be copied.
- Covers that move and are WebP files stand still until the runtime has ffmpeg 9.0.
- `--quit` ends it, but does not wait until it has ended.
- It does not see Discord. If you want [that](discord.md), allow it once with your number, and start
  Discord before Sung:

  ```sh
  flatpak override --user --filesystem=xdg-run/discord-ipc-0 --env=SUNG_DISCORD_APP_ID=123456789012345678 io.github.yappologistic.sung-next
  ```

To take it away again. With `--delete-data` your library goes too:

```sh
flatpak uninstall io.github.yappologistic.sung-next
```

## Build it

For Arch there is a `PKGBUILD` in `packaging/arch`; run `makepkg -si` there. Anywhere else:

```sh
# Arch
sudo pacman -S --needed rustup clang cmake pkgconf libpipewire alsa-lib
# Debian and Ubuntu, with Rust from https://rustup.rs
sudo apt install build-essential libclang-dev cmake pkg-config libpipewire-0.3-dev libasound2-dev
```

```sh
git clone https://github.com/yappologistic/Sung.git
cd Sung
cargo xtask install
```

`rust-toolchain.toml` picks the right Rust. The build takes ten minutes or more. To try Sung without
installing it: `cargo run --release`.

`--prefix /usr/local` is another place, `--destdir` is for whoever makes a package, and
`cargo xtask uninstall` with the same words takes the files away again.

**On Windows** Rust needs the Build Tools for Visual Studio with CMake and Clang in them, **on macOS** the
command line tools of Xcode and CMake. `ffmpeg` and Python with `yt-dlp` and `ytmusicapi` have to be on
the `PATH` there, or in a folder beside the program as in the packages, which `packaging/windows.sh` and
`packaging/macos.sh` make.
