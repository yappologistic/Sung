<h1 align="center">Rusty Glass</h1>

<p align="center">
  <b>Liquid glass and Material 3, together, for apps in Rust.</b><br>
  Bars, buttons and menus that bend what is behind them, join and part like drops,<br>
  and take their colours from a Material scheme.
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#components">Components</a> ·
  <a href="#motion">Motion</a> ·
  <a href="#materials">Materials</a> ·
  <a href="#material-3">Material 3</a> ·
  <a href="#accessibility">Accessibility</a> ·
  <a href="#performance">Performance</a> ·
  <a href="#good-to-know">Good to know</a>
</p>

Rusty Glass is a crate for [Rune](https://github.com/anomalyco/rune), a user interface framework
that draws on the GPU. It gives an app:

- **Glass that behaves like glass.** A thick rim bends the picture and catches light, pieces cast
  shadows, and they flow into one another when they come near.
- **Material 3, complete with its colours.** One seed colour makes the whole scheme, for the page and
  for the glass above it. Sizes, shapes, type and springs are Material's own.
- **Words you can read, over any picture.** The contrast is worked out for the worst case, not hoped
  for: at least 4.5 to 1 under text and 3 to 1 under symbols.
- **Motion without animation code.** The app says what is there, and springs find the way.
- **Respect for the system.** Reduced motion, reduced transparency, increased contrast, the keyboard
  and screen readers all work from the start.

## Quick start

Add both crates to your `Cargo.toml`. Your app has to name the same revision of Rune as this crate:

```toml
[dependencies]
rusty-glass = { path = "crates/rusty-glass" }
rune = { git = "https://github.com/anomalyco/rune", rev = "fe9b5cfd5409a32d66958d3ecad4645197ae2c75" }
```

You need Rust 1.100 or later, and on Linux the [two small
libraries](https://github.com/anomalyco/rune/blob/fe9b5cfd5409a32d66958d3ecad4645197ae2c75/crates/rune/README.md#linux-system-packages)
with which Rune opens windows.

Then this is a whole app. A press on the first button sends the second one back into it:

```rust,no_run
use rune::{App, AppSpec, Color, Cx, El, el, row};
use rusty_glass::components::{Button, Size};
use rusty_glass::material3::{Role, Seed};
use rusty_glass::{Env, GlassCompositor, Stage};

#[derive(Default)]
struct Player {
    glass: Stage, // It remembers the pieces of glass and moves them.
    paused: bool,
}

fn view(player: &Player, cx: &mut Cx<Player>) -> El {
    // Every colour comes from one seed, as light, dark and strong as the system is.
    let seed = Seed::new(Color::srgb(0x0067_50a4)).system_contrast(cx);
    let scheme = seed.scheme(cx.system_dark());
    // Larger text of the system makes everything larger.
    cx.zoom(cx.system_text_scale());
    // What else the person asked for, such as less motion, and the ink of the focus ring.
    player.glass.set_env(Env::of(cx, scheme.on_surface));

    // Pieces of one group can join.
    let mut group = player.glass.group("transport");
    let label = if player.paused { "Play" } else { "Pause" };
    let play = Button::new(&scheme, "play", label)
        .size(Size::Medium)
        .color(Role::Primary)
        .on_press(|player: &mut Player| player.paused = !player.paused)
        .el(&mut group);
    let next = Button::new(&scheme, "next", "Next")
        .size(Size::Medium)
        .behind("play") // It comes out of the other button, and goes back into it.
        .shown(!player.paused)
        .on_press(|_: &mut Player| {})
        .el(&mut group);
    let glass = group.el(row().gap(8.0).child(play).child(next));

    // What stands before the glass in the view is what shows through it.
    let layer = || row().absolute(0.0, 0.0).w_full().h_full().center();
    let disc = el().size(136.0, 136.0).radius(68.0);
    el().w_full()
        .h_full()
        .fill(scheme.surface)
        .child(layer().child(disc.fill(scheme.tertiary_container)))
        .child(layer().child(glass))
}

fn main() {
    let _warming = rusty_glass::warm(); // The driver starts before the window asks for it.
    let window = AppSpec::new("Player", (480.0, 320.0), Player::default, view);
    App::new(window)
        .compositor(GlassCompositor::new(|player: &Player| &player.glass))
        .run();
}
```

`cargo run --example hello` runs it from this repository. Two larger examples are there to look at
and to copy from:

| Command | Shows |
|---|---|
| `cargo run --example notes` | a small but whole app: two panes, a menu, a message, settings |
| `cargo run --example gallery` | every component in one window, with every kind of glass |

> [!NOTE]
> Both crates are young. Names and looks can still change, and the [changelog](CHANGELOG.md) says
> when they do. Cargo stays at the commit in your `Cargo.lock` until you run `cargo update`. Rusty
> Glass is developed and tested on Linux. Rune runs on macOS, Windows and other systems too, but the
> glass has not been tested there.

<details>
<summary><b>Tips for development</b></summary>

- **Pictures without a window.** Every app draws itself when it is started with `-- --snap app.png`.
  Add `--theme dark`, `--size 412x860`, `--text-scale 1.6` or `--prefer increase-contrast` to see it
  as others will.
- **Smooth debug builds.** Glass takes some arithmetic in every frame. If a debug build stutters, let
  Cargo optimise your dependencies. They are compiled only once:

  ```toml
  [profile.dev.package."*"]
  opt-level = 2
  ```

- **Documentation.** `cargo doc --open` has the rest, with a list of [what to look at when no glass
  shows](src/lib.rs). [ARCHITECTURE.md](ARCHITECTURE.md) says how it works inside.

</details>

## Components

Material 3 decides sizes, icons, type and colour roles. Glass takes the place of the container, with
its press, its light and its shadow. What lies on glass is solid or a thin film of ink, so there is
never glass on glass.

Your app keeps what is chosen, open or shown, and the component draws it. For anything that is not
here, `Group::piece` makes glass of any size with your own content.

<details>
<summary><b>All components</b></summary>
<br>

| Component | For |
|---|---|
| `Button`, `IconButton` | one action or one switch, in five sizes, of glass or on it |
| `ButtonGroup` | buttons side by side that make room for the one that is pressed, or `connected` ones with the shape of a single button, as tools or as a choice |
| `SplitButton` | one action, and a menu of more like it |
| `Fab`, `FabMenu` | the main action of a page, and a few more that come out of it |
| `Toolbar` | actions for what is on screen, with a floating button that can part from it |
| `NavigationBar`, `NavigationRail` | the places of an app, at the foot or at the side |
| `Badge` | news at a place or a button: a dot or a count on its icon |
| `Segments` | one of two to five choices, with a marker that slides |
| `SearchBar` | a field to search from, with room for an action at its end |
| `Menu` | a list of actions or choices that opens out of its button |
| `Snackbar` | a message that comes out of a bar, with one answer |
| `Dialog` | a question or a few settings that come first, solid and over a scrim |
| `RadioGroup`, `Checkbox`, `Switch` | one of several, each by itself, and on or off |
| `Slider` | a value, or the place in a song, where `wavy` makes it a wave |
| `Progress` | how far work is, or that it goes on, as a bar or a ring, straight or `wavy` |
| `symbol` | an icon that turns into the one that replaces it, on glass of your own |
| `tooltip` | the name of a button that has only a symbol |

The documentation of each has an example.

</details>

## Motion

One press each. The app keeps a `bool` for every piece and passes it to `Piece::shown`, and the
`Stage` does the rest. Any motion can turn round half way, and carries its speed over.

| Written as | A piece |
|---|---|
| `behind` | comes out of another one, joined to it on the way |
| `behind` with `opens` | leaves the button as a drop and spreads to a panel, as a menu does |
| `behind` with `unrolls` and `stagger` | comes in rows, one after the other |
| `quick` | comes and goes without a scene, for titles and messages |

While two pieces are one drop, their colours run into each other. Pressed glass grows, lights up
from under the finger and leans after it, and its neighbours make room.

## When glass, when Material

Google's Material 3 and Apple's Liquid Glass answer different questions, and so they fit together.
**Material says what an app looks like:** every colour, corner, spring and line of type comes from
one system. **Liquid Glass says what floats over it:** controls and navigation are a layer of their
own, and glass stays [out of the
content](https://developer.apple.com/design/human-interface-guidelines/materials) underneath.

In this app the page, the cards and the text are Material's, solid and in the colours of the scheme.
Only what floats over them is glass, and there is little of it.

| Ask | Then use |
|---|---|
| Does it navigate or act, and does content go on underneath? | glass |
| Is it there to be read, such as a card, a list or a dialog? | Material |
| Does it lie on glass? | Material, solid or a film, on a `Ground` |
| Is it the one action that matters? | glass in the accent, and only once |

[DESIGN.md](DESIGN.md) goes further, with what to do, what to avoid, and what Apple and Google say.

## Materials

| Glass | Carries | Contrast | What shows through |
|---|---|---|---|
| `Glass::regular` | text of any size | 4.5 to 1 | a faint picture in a haze |
| `Glass::icon` | a symbol | 3 to 1 | the same, but clearer |
| `Glass::clear` | a white symbol over photos or video | 3 to 1 | the picture, sharp and a little dimmed |
| `.prominent()` | the one action that matters | as before | little, mostly its own tone |

Material's inks are chosen for opaque surfaces and can fail on glass, and thin glass loses its
colour to the picture behind it. So Rusty Glass works out how much glass each pair of colours can
bear before words become hard to read, and stops there. That holds for the next picture too.

Two colours need care. For quieter text use `Env::ink_at`, which keeps the promise where a theme's
secondary colour would not. For the shade under a hovered row use `Env::film`, which lets the glass
through, or `Env::fill`, which is opaque.

### How much glass

One number for the window, `Env::strength`, goes from solid to clear. It can follow a slider in the
settings: a new value glides, and everything stays readable at every step.

## Material 3

A scheme grows from a seed, a style and a level of contrast. Its roles are opaque colours for the
page and tones for the glass above it:

```rust
use rune::Color;
use rusty_glass::material3::{Role, Seed, Style};

let seed = Seed::new(Color::srgb(0x006750a4)).style(Style::Vibrant);
let scheme = seed.scheme(true); // dark

let card = scheme.surface_container_low; // on the page
let bar = scheme.glass(); // over it
let button = scheme.glass_prominent(); // the accent, for the main action
let delete = scheme.fill(Role::Error).glass().prominent();
```

The colours are exactly those of Google's
[material-color-utilities](https://github.com/material-foundation/material-color-utilities), which a
test checks in 120 schemes. The rest of the module holds Material's published tokens:

| Item | What it holds |
|---|---|
| `type_scale` | fifteen styles, and the emphasized set |
| `shape` | corner radii, and the radius for a corner inside another |
| `MotionScheme` | the expressive and the standard springs |
| `Elevation`, `state` | shadows, and layers for hover, focus and press on opaque surfaces |
| `WindowClass` | what a layout does with its width: panes, how wide, and margins |

## Accessibility

- **Contrast** is part of the material: 4.5 to 1 under text and 3 to 1 under symbols, the least that
  [WCAG 2.2](https://www.w3.org/TR/WCAG22/#contrast-minimum) asks for, in every scheme and at every
  strength.
- **Reduced transparency** makes glass nearly solid. **Increased contrast** makes it solid, with an
  outline. **Reduced motion** lets pieces and markers fade where they stand. `Env::of`
  reads all three from the system, and they win over `Env::strength`.
- **Borders** around every piece are one switch, `Env::show_borders`, for people who want to see
  where a control ends. **Bright effects** are another, `Env::reduced_bright_effects`: a press does
  not flash.
- **The keyboard** reaches every button and choice. The focus ring has two strokes, light and dark,
  so one of them shows over any picture.
- **Screen readers** get a role and a name from every component, and from `Piece::label` for glass
  of your own.
- **Targets** are at least 48 points in every component, even where less can be seen.

## Performance

- At rest, glass asks for no frames: a still window draws nothing.
- While something moves, the view does not run again. Springs step once a frame, and what stands on
  the glass follows them through Rune's live values.
- A group costs one blur, over its own part of the window, and one draw. The less of the window is
  glass, the cheaper the frame.
- What is kept is bounded. Textures follow the size of the glass, and go when the window is hidden.
- `rusty_glass::warm()` starts the graphics device while the app still reads its files. A window
  that opens before the device is there shows its glass all the same, painted by the processor.

`cargo run --release --example bench` measures what glass adds to a frame, scene by scene. Compare
its numbers only with others from the same computer.

## Good to know

**For your app**

- Pieces that can meet belong to one `Group`. Glass on glass has nothing left to show.
- Send a piece away with `shown(false)` and keep writing it. One that is left out is gone at once.
  Its room in the layout stays: use `absolute` where that is in the way. A `Menu` takes no more room
  than its button.
- Do not fade, blur or rotate a parent of a group. Rune then paints that parent on a surface of its
  own, with nothing behind the glass.

**Known limits**

- Glass and what stands on it move together, one frame after the input that moves them.
- A group shows at most 16 pieces as glass. Any more are painted opaque.
- The heights of components are Material's and do not grow with the text in them. Hand the text size
  of the system to Rune's `Cx::zoom`, which enlarges everything together. A narrow window has fewer
  points then. Bars, choices and a search bar become as narrow as their parent, and the tools of a
  toolbar scroll. A slider keeps its `width` unless it `fills`, and below 48 points for each choice
  nothing gives way.
- Light glass stays light and dark glass dark, unless a piece or a button is told to turn with the
  page, with `adapts`. It learns how bright the page is a frame or two late, so a new one first
  stands there in its own glass. Where the app knows the colour behind, `Glass::suited` chooses at
  once.
- Without a GPU the glass has its colours, light and shadow, but does not bend or blur.
- Mesa's software renderer compiles the glass anew for every size a window has had, and keeps about a
  tenth of a megabyte for each.

## Changes

[CHANGELOG.md](CHANGELOG.md) says what is new.

## Sources and thanks

- [Rune](https://github.com/anomalyco/rune), which it is built on.
- [Material 3](https://m3.material.io), with
  [material-color-utilities](https://github.com/material-foundation/material-color-utilities) for
  the colours and
  [Compose](https://github.com/androidx/androidx/tree/androidx-main/compose/material3) for the
  tokens.
- Apple's [Human Interface
  Guidelines](https://developer.apple.com/design/human-interface-guidelines/materials) and [Meet
  Liquid Glass](https://developer.apple.com/videos/play/wwdc2025/219/) for where glass belongs and
  how it behaves. The optics and the code are this project's own.
- M. Bjørge, *Bandwidth-Efficient Rendering*, for the blur, and [Inigo
  Quilez](https://iquilezles.org/articles/smin/) for the smooth minimum that the joins begin with.

## Licence

[MIT](LICENSE). The colour rules in two files follow material-color-utilities and stay under the
Apache License 2.0. [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) has the details, and an app has
to pass it on.

Rusty Glass is an independent project. It is not affiliated with, endorsed by or sponsored by Apple
or Google. Their names, and those of Liquid Glass and Material 3, are used here only to say what the
project follows. All trademarks belong to their owners.
