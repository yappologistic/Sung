# Changelog

All notable changes to this project are written here. The format is that of [Keep a
Changelog](https://keepachangelog.com/en/1.1.0/), and versions will follow [Semantic
Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

### Added

- `components`: Material 3's components on glass. `Button`, `IconButton`, `ButtonGroup`,
  `SplitButton`, `Fab`, `FabMenu`, `Toolbar`, `NavigationBar`, `NavigationRail`, `Segments`,
  `SearchBar`, `Menu`, `Snackbar`, `Slider`, `Switch`,
  `RadioGroup`, `Checkbox`, `Progress`, `Badge` and `tooltip`.
  - `Ground` is what a control lies on: a piece of the app's own, or a solid page with
    `Ground::solid`. `Dialog` is solid itself and over a scrim, as Material has it.
  - The parts of a `SplitButton` keep the page between them under a press.
  - They have names and roles for screen readers, answer the keyboard, and follow the direction of
    the window and the settings of the system.
  - Bars, choices and a search bar become as narrow as their parent, and the tools of a toolbar
    scroll.
  - A `Menu` opens out of any button and takes only the room of that. It lies over what is near it,
    turns to where the window has room, and scrolls in a low one.
  - A `Slider` lies or stands, has steps if it is told to, and takes the room there is with `fills`.
    A `Switch` can be dragged and thrown as well as pressed.
  - A button that is `checked` has the secondary colour. The accent is for the one main action.
  - Accents and quiet words can be read in every frame while the theme changes.
  - A `Badge` is a dot or a count on the icon of a place or a button.
  - The buttons of a `ButtonGroup` can be `connected`: 3 points apart, they have the shape of one, the
    one that is on is round, and a press changes its corners. With `choice` one of them is on at any
    time, for screen readers and the arrow keys too.
  - `Progress::wavy` and `Slider::wavy`: Material's wave, for work that somebody watches and for the
    place in a song. It lies straight under a hand, where motion is reduced and while nothing runs,
    and asks for frames only where it is seen.
  - `symbol`: an icon that goes over into the one that replaces it, such as play into pause. The
    buttons have it already, and the plus of a `FabMenu` turns into its cross.
- `material3`: colour schemes from a seed colour by the rules of 2025, with six styles and a level
  of contrast (`Seed`, `Style`, `Scheme`), Material's colour space (`Hct`, `TonalPalette`), the type
  and shape scales, `MotionScheme`, `Elevation`, state layers and `WindowClass` with the width of
  its panes. `Seed::system_contrast` is the scheme with high contrast where the person asked the
  system for more.
- Glass in the colours of a scheme: `Scheme::glass`, `glass_icon`, `glass_prominent`,
  `glass_icon_prominent`, and `Scheme::fill` for every colour role.
- `Piece::adapts`: glass that turns light or dark with the page behind it, where the app does not
  know that page. `Button` and `IconButton` have it too.
- `Glass::suited`: light or dark glass by the colour behind it, where the app knows that colour.
- `Env::film` and `Ground::film`: a state layer that lets the glass through and keeps what is written
  on it readable.
- `Env::show_borders`: a thin line around every piece for people who want to see edges.
- `Env::reduced_bright_effects`: a press that does not flash, for people whom that disturbs.
- `Selection::follows_direction`: a row of choices that begins at the right in an interface that runs
  from right to left. In a column it lays out what stands on each choice that way.
- `Selection::ring` and `Selection::hover`: the colours of the focus ring around a choice and of the
  one under the pointer.
- `hard_scroll_edge`: an even end with a straight boundary, for text beside the glass, pinned heads
  and crowded bars.
- `shape::concentric`: the radius for a corner inside of another one.
- The examples `hello`, which is the quick start, `notes`, a small app with Material in its page and
  glass above it, and `bench`, which measures what glass adds to a frame.
- `DESIGN.md`: when to use glass, when Material, and what this crate chose where the two disagree.
- An overview of the inside in `ARCHITECTURE.md`, and `THIRD_PARTY_NOTICES.md`.

### Changed

- Glass was measured against Apple's own, from its films and pictures of 2025 and 2026, and follows
  it: how bright it is over every grey, how strong colours come through, how deep the rim is and how
  far it bends, where light runs along the edge, a dark line at the sides, and a fainter shadow.
- Liquid glass shows a faint sharp picture in a haze, as Apple's does since 2026. At full strength the
  picture is sharp.
- The shadow follows the page: faint on a plain one, deeper over words, without rings, and calm while
  the page scrolls.
- The light on a rim has the colour of its glass, and dark glass has a clean edge on bright pages.
  Frosted glass has an edge line on a light page.
- Regular glass has no coloured fringe, neither in its rim nor around letters. Clear glass keeps a
  faint one.
- The page under a symbol is shown at full resolution.
- A press, a parting and a joining are as quick as in Apple's film. Held glass leans after the finger
  and springs back once when it is let go, and its light goes on into the pieces beside it. What
  `opens` like a menu closes more softly.
- Pieces part and join on a neck that is seen, and their colours run into each other until they part.
  What comes out of another piece is round before it pulls away.
- The marker of a selection can be dragged, answers a finger at once, and shows the pointer. With
  reduced motion it fades to its new choice.
- `scroll_edge` fades the page along one long curve, as Apple's does, and no longer cuts it off before
  the bar. Give it a height of 40 points, the bar and the room behind it, and 0 for `beyond`.
- Drawing is lighter. Pixels that belong to another piece are left before the joins are worked out,
  each group has textures of about its own size, the blur is left out where no pixel shows it, and the
  rim reads the page less than half as often. Sixteen moving pieces take a little over half the time
  on a software renderer, and large glass on dense screens up to 38 % less memory for textures.
- Glass painted without a graphics card, as in the first frames of a window, takes a small part of the
  time it did. All processors share the work, and glass at rest is not painted again.
- `warm` hands what it made to the first window, which had to make it once more.
- The work of a frame no longer grows with the square of the pieces and groups in a window, and a
  group that shows no glass no longer costs a copy of the window behind it.
- `GlassPass::trim_caches` keeps what the last frame used, unless it is asked for everything.
- The compiler warns where an element of glass is thrown away.
- The licence field is `MIT AND Apache-2.0`, because the colour rules follow a library under the
  Apache License 2.0. Everything else stays MIT.
- The first page of the documentation is written for it. It was the README.

### Fixed

- A press on glass beside its controls no longer reaches the page behind it. `inert` on what
  `Piece::el` returns lets it through.
- Pressed glass lets go while the pointer is elsewhere, and a button that was disabled for a moment
  is lit again under the pointer.
- A brighter page no longer makes glass darker. Dark glass was darkest over light grey pages, and
  light glass over dark grey ones, so a picture had its own negative in it.
- The least contrast holds in the pixels too, with dither and the light of the rim. White on clear
  glass came to 2.92 to 1 instead of 3.
- Glass on a fading page that does not begin in the corner of the window is no longer cut off or
  shifted, and glass over a half-transparent page no longer too dark.
- Glass at the edge of its group or window no longer smears the page in its rim.
- The rim of small pieces shows what is there, also farther away than the blur used to reach.
- A large panel no longer has streaks in its rim, nor a seam where they ended.
- Three pieces that join no longer show a crease, and pieces that part no light line between them.
  Nearly square corners have no crease either.
- What opens like a menu shows no grey fog on its way, and a piece that goes back into another leaves
  no line beside it. A dark one that goes back into light glass stays glass, as does a light one that
  goes back into dark.
- A piece without room draws no line of glass.
- Without a graphics card a button keeps all of its glass while a piece goes back into it, and a press
  has its light.
- The marker of a `Selection` stays on its choice in an interface that runs from right to left.
- Which pieces of a crowded group are opaque follows the order they are written in.
- Lengths, places, strengths and colours that are no numbers, lost drags and presses, and very long
  staggered rows no longer leave glass pressed or keep the window drawing.
- A window whose layers have another format than itself no longer builds its pipelines in every
  frame.
- Groups of a view that runs without being drawn no longer add up.
- The glass shader no longer declares a name twice in one scope, which strict compilers refuse.

## 0.1.0 - 2026-12-24

The first version: regular, icon and clear glass, one strength from solid to clear, groups whose
pieces join and part, menus, a sliding selection, soft scroll edges, answers to the system's
settings, and glass without a graphics card.
