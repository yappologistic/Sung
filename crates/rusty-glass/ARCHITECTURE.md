# Architecture

How Rusty Glass is built, and how a view becomes pixels. The reasons for single numbers stand beside
them in the code, and this page says where.

## The modules

| Module | What it does |
|---|---|
| `colour` | encoded sRGB, luminance, contrast |
| `shape` | the outline of joined pieces as a distance field |
| `motion` | springs, and the plan by which a piece leaves another |
| `material` | tone, ink, density: the looks of `Glass`, and how far contrast lets them go |
| `env` | what the system and the app ask for, on its way from one state to the next |
| `piece` | one piece: its springs, and the body it has at this moment |
| `stage` | all groups and pieces of a window, kept between frames |
| `group` | `Group` and `Piece`, the builders that a view calls |
| `adapt` | how bright the page is behind a piece that turns with it |
| `selection` | the marker that slides over a row of choices |
| `grip` | the handle of a switch, at its side or in a hand |
| `progress` | the motion of a progress indicator |
| `wave` | the wave that an indicator or a slider has for a line: its shape and its motion |
| `edge` | the ends of content that scrolls under a bar |
| `compositor` | the connection to Rune's frame |
| `render`, `glass.wgsl`, `blur.wgsl` | drawing on the GPU |
| `cpu` | the same picture without a GPU, but for the bending and the blur |
| `material3` | Material's schemes and tokens, and the glass made from them |
| `components` | buttons, bars, menus and the like, made of the modules above |

`material3` and then `components` sit on top. Nothing below them knows that they exist, so the glass
works with colours and controls from anywhere.

A component is a function of its arguments that is written like a builder. It keeps nothing: what is
chosen or open is the app's, and what moves is the stage's. `Ground` is what a solid control has to
know of the glass below: the ink as it is at this moment, and opaque colours that can be read on it.
`Ground::solid` is the same for a page or a dialog, where there is no glass.

[DESIGN.md](DESIGN.md) says which part of a window is made of what.

## From a view to pixels

1. **The view runs.** The app hands its `Env` to the `Stage` and writes pieces. A `Piece` is a
   builder. Its `el()` leaves what the view wants with the stage and returns an ordinary element
   with a *slot*: a tag and two ids that Rune carries through layout. `Group::el` puts one more slot
   under the pieces, the surface that all their glass is drawn in.
2. **Rune lays out**, and the glass has no say in it.
3. **`GlassPass::begin`** collects the slots and gives their places to `Stage::frame`. The stage
   works out for each piece the body it has now, on its way or at rest, and returns a list of what
   to draw. Only then does it move every spring on. Rune has already placed the content by the same
   values, so glass and content are always from the same moment.
4. **Rune draws** everything in order. When it comes to a surface it stops, copies what is painted
   so far, and calls the glass.
5. **The backdrop is blurred**, down in half steps and up again, over the region of the group alone.
6. **One instanced draw** paints the group. For each pixel the shader finds the outline of all
   pieces together, bends the place it reads the picture from, moves brightness and colour as the
   material asks, and adds light, shadow and edge.
7. **If anything moves**, the window is asked for another frame. The view does not run for it: the
   content follows through Rune's `Live` values. At rest nothing is asked for.

A piece that turns light and dark with the page needs an answer from the device. `adapt` copies the
smallest texture of the blur, a few texels, and reads it in a later frame. It asks again only while
answers differ, so this too comes to rest.

Before there is a device, or without one, step 5 and the bending in step 6 fall away and `cpu`
paints into Rune's own picture. The two agree on a plain page to where nobody can tell, which a test
holds.

## What a group costs

On a phone or a laptop the memory that is read and written counts for more than the arithmetic. This is
a bar of 360 by 64 points of regular glass with its shadow, 416 by 120, for each point of that:

| Scale | Passes | Reads to look for detail and to blur | Reads to draw the glass | Bytes the blur writes |
|---|---|---|---|---|
| 1 | 6 | 6 | 4 | 5 |
| 2 | 8 | 19 | 14 | 21 |
| 3 | 9 | 25 | 32 | 30 |

- A pixel of the shadow reads a texture twice, one in the middle of the glass three or four times, and
  one in the bent rim about ten times. A test in `compositor` counts them in the shader itself, so it
  says the same on every computer. The rest of the table follows from `plan` and `every` in `render`.
- The passes are one that looks for detail, 3 to 6 steps down and 2 or 3 up. Drawing the glass is no
  pass of its own.
- Rune copies the page behind each group. For that it ends its own pass and opens it again, and a card
  that draws in tiles stores and loads the whole window once more. So three pieces in one group are
  much cheaper than three groups.

Without a card a pixel takes about 40 nanoseconds on one processor. The work is shared by all of them:
on four, a bar takes 4 milliseconds at scale 2 and a window with a bar, tools and a menu 18.

## Rules that hold everywhere

- **The app holds state, the stage holds motion.** A motion is a value on a spring with a target.
  All else is a function of that value. So it can turn round at any moment, and its phases cannot
  get out of order.
- **Contrast comes before looks.** `material` knows the darkest and the lightest result that any
  backdrop can give, and moves the backdrop until the ink can be read on both. No look leaves the
  module without that.
- **Two pictures of one thing agree.** The outline exists in `shape` and in `glass.wgsl`, the
  colours in `material`, `cpu` and `glass.wgsl`. A constant that exists twice says so, and tests
  compare the numbers and the results.
- **What is kept is bounded.** A group is forgotten when its element is dropped, a piece when a view
  no longer writes it. A group shows at most `MAX_PIECES` as glass. Textures follow the size of the
  glass, and go when the window is hidden or memory is short.
- **Numbers from outside are not trusted.** Lengths and points are cleaned where they come in: what
  is no number is 0 or nowhere.

## Where the numbers come from

| Numbers | Source | Where |
|---|---|---|
| colours of a scheme | material-color-utilities, specification 2025 | `material3/spec.rs`, `material3/hct.rs` |
| type, shape, motion, elevation, states | the tokens of Compose's Material 3 and of Material Web | the files of `material3`, each with its link |
| sizes, spaces and roles of components | the tokens of Compose's Material 3 | the files of `components`, by the name of each token file |
| least contrast | WCAG 2.2 | `material.rs` |
| which glass goes where, dimming under clear glass | Apple's Human Interface Guidelines and talks | `material.rs`, `edge.rs`, `selection.rs` |
| the bent rim, light and shadow | measured in Apple's films of its glass | head of `render.rs`, `glass.wgsl`, `material.rs` |
| widths of the blur | measured by blurring a point | `render.rs`, `WIDTHS` |
| springs of the glass | Material's expressive springs where one fits, else chosen for this crate | `motion.rs` |

## Tests

- Beside the code: what is pure, such as contrast at every strength, springs, and the histories of a
  stage.
- `tests/it`: the public API as an app uses it. `rig.rs` is a window without a window: pointer and
  keys go through Rune, and pixels are read back.
- `tests/it/readme.rs`: the quick start of the README is `examples/hello`, to the letter.
- `examples/bench`: what glass adds to a frame, scene by scene, in time on this computer.
- `tests/it/material3.txt`: 120 schemes from the original library, compared to the last bit.
