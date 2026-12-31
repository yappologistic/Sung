# Architecture

A map of the code, limited to what rarely changes. The `//!` text at the top of each `lib.rs`
has the details.

## The flow

The engine is one thread that owns the queue and everything else that changes. The interface
sends it a `Command` and never waits. When something changed, the engine publishes a `Snapshot`:
an immutable picture whose unchanged parts are the same allocation as before. Every screen is a
function of the latest snapshot, so there is one truth and the interface cannot disagree with it.

Nothing is sent while a song merely plays. A `Clock` says where the song was at one moment and
how fast it goes, and the interface works out the rest.

## The crates

Dependencies point one way. `cargo xtask tidy` holds the allowed graph and checks it.

| Crate | What it does |
|---|---|
| `sung-model` | The words the others share: songs, `Command`, `Snapshot`, `Settings`. No I/O. |
| `sung-language` | The words on the screen in each language, and how code marks them |
| `sung-native` | The few calls to Windows and macOS that no other crate offers. The only place where `unsafe` may stand |
| `sung-process` | Child processes, ended together with their owner, and where the helper programs are found |
| `sung-net` | HTTP: small answers, ranged downloads, cancelling |
| `sung-catalog` | The online catalogue: asked directly for pages and sound, with two helper programs for what is not understood |
| `sung-audio` | Decoding, mixing, effects and output. Knows inputs, not songs |
| `sung-lyrics` | LRC files, lrclib.net, and other alphabets in Latin letters |
| `sung-store` | `settings.toml`, `library.db` and the import from the C++ version |
| `sung-state` | The engine: the queue, and all of the above wired together |
| `sung-desktop` | What the system shows and asks of a player: media keys and controls, notifications, words on the command line, the tray, sleep and battery, and what plays on Discord |
| `rusty-glass` | A glass material for Rune. Independent of Sung |
| `sung-assets` | Icons and the font |
| `sung-theme` | Colour, type, spacing, shape, motion. The only place for such numbers |
| `sung-ui` | Buttons, rows, sliders and other pieces. Know the theme, not the music |
| `sung-app` | The window, the screens and `main` |
| `sung-testkit` | Invented music, drawn covers and the leak check, for tests only |

In `sung-app` the now playing page is `playing.rs`; what else it can look like is one file for each
stage under `stage/`. `stage/filling.rs` gives it the whole screen and lets its controls rest there,
`stage/screening.rs` shows the video of the song, whose pictures `sung-covers` reads in step with the
sound, `stage/backdrop.rs` is what lies behind it, and `season.rs` is what falls behind the window.
`inside.rs` opens an album or a playlist where its cover stands on a page; what it shows is a page like
any other to the engine, open for as long as it is looked at.

Only `rusty-glass`, `sung-theme`, `sung-ui`, `sung-assets` and `sung-app` use Rune. Everything
else can be tested without a window.

## Linux, macOS and Windows

The systems differ in few places, and each of those is one module with a file for each system, such
as `sung-audio`'s `watch`, `sung-process`'s `group` and all of `sung-desktop`. What is outside sees
the same types everywhere, so a `cfg` in the middle of other code is an exception.

`.github/try` installs each package on a computer that has nothing of ours. With the input `screen` of
the release workflow `.github/screen` then uses it on a real screen of macOS and Windows and keeps
pictures of it.

## Rules that hold everywhere

- The interface thread never touches a disk, a network or a lock that is held for long.
- Whatever is started is ended by its owner's `Drop`: threads are joined, children waited for.
- Whatever can grow has a bound, written where it is declared. Soak tests, named `soak_*`, repeat
  the real work and fail when memory, threads, files or children keep growing.
- What cannot be read is never overwritten. It is renamed, and the person is told.
- Unknown is unknown: a song without a length has `None`, not zero.
- Glass is for controls that float over moving content. Text to read is on solid surfaces.
- Words for the screen are marked with `tr!` where they stand. Keys of elements, files, logs and the
  command line are English in every language, and names are never translated.
- Light and dark are neutral. Covers bring the colour.

## Checking a change

`cargo xtask check` runs formatting, tidy, Clippy, rustdoc and every test, and allows no warning.
`-p <crate>` limits it to one crate. Tests need no network, no sound device and no window; the
few that use the real services are ignored by default.
