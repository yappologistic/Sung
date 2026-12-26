# rusty-glass

Glass for [Rune](https://github.com/anomalyco/rune): buttons, bars, panels and menus that bend, blur
and tint what is behind them, join like drops when they come near each other, and slide out from
behind one another.

## Quick start

A play button. While music plays, a second button comes out from behind it.

```rust,no_run
use rune::{App, AppSpec, Color, Cx, El, TextStyle, row, text};
use rusty_glass::{Env, Glass, GlassCompositor, Stage};

#[derive(Default)]
struct Player {
    glass: Stage,
    playing: bool,
}

fn view(player: &Player, cx: &mut Cx<Player>) -> El {
    player.glass.set_env(Env::of(cx, Color::BLACK));
    let quiet = Glass::icon(Color::WHITE, Color::BLACK);
    let loud = Glass::icon(Color::BLACK, Color::WHITE).prominent();
    let sign = |name: &str| text(name).font(TextStyle::new(24.0, 700.0));

    let mut group = player.glass.group("transport");
    let play = group
        .piece("play", if player.playing { loud } else { quiet })
        .size(128.0, 96.0)
        .radius(28.0)
        .label(if player.playing { "Pause" } else { "Play" })
        .on_press(|player: &mut Player| player.playing = !player.playing)
        .inked(sign(if player.playing { "II" } else { "▶" }))
        .el();
    let next = group
        .piece("next", quiet)
        .size(64.0, 96.0)
        .pill()
        .behind("play")
        .shown(player.playing)
        .label("Next")
        .on_press(|_: &mut Player| {})
        .inked(sign("»"))
        .el();
    // Whatever stands before the glass in the view is what shows through it.
    rune::el()
        .w_full()
        .h_full()
        .child(rune::el().absolute(0.0, 0.0).size(200.0, 320.0).fill(Color::srgb(0x00ef_476f)))
        .child(row().absolute(80.0, 80.0).child(group.el(row().gap(8.0).child(play).child(next))))
}

fn main() {
    // The driver starts to work before the window asks for it.
    let _warming = rusty_glass::warm();
    App::new(AppSpec::<Player> {
        ..AppSpec::new("player", (480.0, 320.0), Player::default, view)
    })
    .compositor(GlassCompositor::new(|player: &Player| &player.glass))
    .run();
}
```

`cargo run -p rusty-glass --example gallery` shows everything the crate does in one window.
`examples/gallery/menu.rs` is a menu whose items unroll out of its button, on the public API alone.

## Which glass

| | carries | contrast over any backdrop | picture behind it |
|---|---|---|---|
| `Glass::regular` | text of any size | 4.5 to 1 | sharp, bright and dark squeezed together |
| `Glass::icon` | a symbol | 3 to 1 | sharp, more of its range |
| `Glass::clear` | a bold white symbol, over media | 3 to 1 | sharp, bright parts dimmed |

The contrast is calculated, not measured from the picture, so it holds for the next picture too.
`Glass::ink_at` gives a quieter ink for secondary text that keeps the same promise. A theme's colour
for secondary text is made for opaque surfaces and usually fails on glass.

## How much glass

`Env::strength` goes from 0 to 1 for all glass of a window. 0 is solid. 0.25 is frosted: a dense tone over
a blurred picture. 0.5, the default, is liquid: the picture stays sharp, and a thick rim bends it, turns it
round and catches light. 1 is the clearest, with the strongest bending and light. The contrasts in the table hold at every value. It can follow
a slider: a new value glides, and the view need not build anything anew for it. Use `Env::ink_at` for quiet
text, because above 0.5 `Glass::ink_at` can be too weak. Reduced transparency and increased contrast win
over it.

A layer of ink at 10 %, as a hovered row has on an opaque page, takes text on clear glass under its contrast.
`Env::fill` gives the same shade as an opaque colour, `Env::ink_on` a quiet ink that can be read on it and
beside it, and `Env::chosen` the pair for what is selected.

## How it moves

The app holds one `bool` per piece and passes it to `Piece::shown`. The `Stage` holds everything that
moves, steps it on springs once per frame without running the view again, and lets go of a piece when
its element has left the view. A motion can be turned round at any moment and goes on with the speed
it has.

`Piece::behind` lets a piece slide out from behind another, joined to it on the way. With `Piece::opens` the
outline of a button becomes that of a menu, in place, and uncovers rows that stand still. `Piece::quick` is
for titles and messages, which must not be a scene of their own.

Pressed glass grows and its neighbours in the group give way. Buttons take keyboard focus and answer
Enter and Space.

## What it asks of an app

- Pieces that can meet belong to one `Group`. Glass over glass has nothing left to show.
- Keep an element in the view with `shown(false)` to send it away. One that is left out is gone at
  once.
- Do not fade, blur or rotate a parent of a group. Rune then paints that parent on a surface of its
  own, with nothing behind the glass.
- A group shows at most `MAX_PIECES` pieces as glass. More are painted opaque.

## Known limits

- Glass and what stands on it are drawn one frame after the input that moves them, together. That
  is the price of stepping both from the same frame.
- Where three pieces join in one place, a crease one pixel wide can stay in the outline.
- Light glass stays light and dark glass dark, whatever is behind them. Neither turns into the other
  over a bright or dark page.
- Without a GPU, with reduced transparency and with increased contrast, pieces are solid or nearly
  so. With reduced motion they fade where they stand.

The module `material` explains the colours and `shape` the outline, with sources. The shader's
optics are explained in `src/render.rs`.
