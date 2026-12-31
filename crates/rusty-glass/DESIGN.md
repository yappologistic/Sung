# Designing with both

Material 3 and Liquid Glass can share a window, because each has a part of it. This page says which,
and where the two disagree, what this crate chose. The app in `examples/notes` follows it.

## Two layers

Apple describes Liquid Glass as a layer of its own [for controls and
navigation](https://developer.apple.com/design/human-interface-guidelines/materials) that floats
above the content. Material describes the [surfaces](https://m3.material.io/styles/color/roles) of
the content and what separates one from the next. So the line between the two is the line between
what floats and what does not.

| What | Made of | With |
|---|---|---|
| the page and its panes | Material | `Scheme::surface` and the surface containers |
| cards, lists, text, pictures | Material | the roles of the scheme, `shape`, `type_scale` |
| a page of settings | Material | controls on `Ground::solid` |
| a dialog, and choices in it | Material | `Dialog`, `RadioGroup`, `Checkbox` |
| navigation that floats | glass | `NavigationBar`, `NavigationRail`, `Segments` |
| actions for what is on screen | glass | `Toolbar`, `Button`, `IconButton` |
| the main action | glass, in the accent | `Fab`, or `Role::Primary` |
| what comes out of a control | glass | `Menu`, `FabMenu`, `Snackbar` |
| what lies on glass | Material, solid or a film | `Ground`, `Selection`, `Slider`, `Switch` |

If you are not sure, ask whether the content goes on underneath. If it does, glass can show it. If
nothing is ever behind, glass has nothing to do, and a surface of Material is the better choice.

## Do

- **Use little of it.** Apple asks for glass [on the most important functional
  elements](https://developer.apple.com/design/human-interface-guidelines/materials) only. One bar
  and one or two buttons are enough for most windows.
- **Let content run to the edges,** below the bars. That is what there is to see through them.
- **Put a soft end behind a bar over text.** `scroll_edge` lets the text pass away in time, so that
  a line of it does not stand behind a label.
- **Give colour to one thing.** Apple would have you [colour the background of the primary
  action](https://developer.apple.com/design/human-interface-guidelines/color) and leave the others
  plain. That is `Role::Primary` on one button, and no colour on the rest.
- **Let what is on be quieter than that.** A button that is `checked` is `Role::Secondary`, on a bar
  as on glass of its own: the colour that Material gives the chosen one of its
  [tonal buttons](https://github.com/androidx/androidx/blob/androidx-main/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/tokens/FilledTonalIconButtonTokens.kt).
  Several may be on at once, and in the accent each would look like the thing to do next. It turns
  its corners as well, since [colour alone is not seen by
  all](https://developer.apple.com/design/human-interface-guidelines/toggles). Where the state is
  what counts, such as a filter over a list, `color(Role::Primary)` gives it the accent.
- **Keep corners concentric.** What lies in a corner follows it at a distance, in both systems:
  `shape::concentric`.
- **Let things come from where they were called.** A menu opens out of its button and a message out
  of its bar, with `behind`.
- **Leave the system the last word.** Hand `Env::of` to the stage in every view, make the scheme
  with `Seed::system_contrast`, and give the text size of the system to `Cx::zoom`.

## Do not

- **No glass in the content.** A list of glass cards looks busy and is hard to read.
- **No glass on glass.** [Apple advises against
  it](https://developer.apple.com/documentation/technologyoverviews/adopting-liquid-glass), and there
  is nothing sharp left to bend. Controls on glass are solid here, or a film of ink that lets the one
  glass through.
- **No clear glass over a page.** `Glass::clear` is for symbols over photos and video. Words over a
  picture stand on `Glass::regular`.
- **No `state::layer` on glass** to show a hover. It is made for Material's opaque surfaces and takes
  contrast from words on glass. `Env::film` is the same layer with as much of the tone of the glass in
  it as the words need. For a choice, which has to be seen at once, `Env::chosen` is solid.
- **No navigation bar and toolbar at one foot.** The bar holds the places of the app and belongs to
  its first pages, a toolbar the actions of a page further in. Material does [not show both at
  once](https://m3.material.io/components/toolbars/guidelines).
- **No words beside symbols in one bar.** Apple advises to [keep to one of
  them](https://developer.apple.com/documentation/technologyoverviews/adopting-liquid-glass) where
  items share a background.

## Where they disagree

| | Material 3 | Liquid Glass | Here |
|---|---|---|---|
| **A press** | a layer of ink, and corners that change | the glass grows and lights up | glass answers as glass, what is solid as Material, never both |
| **Height** | tones and shadows in six levels | the material itself, with a shadow | glass brings its shadow; `Elevation` is for opaque surfaces |
| **What shows through** | nothing | under text the regular glass blurs it and evens out its brightness | as Apple's since 2026: a faint sharp picture in a haze; the picture is sharp at `Env::strength` 1 and gone from 0.25 down |
| **Colour** | many roles side by side | little, on the main action | the page may have many, the glass one |
| **Dark and light** | the scheme decides | small glass can turn with what is behind it | the scheme decides; `adapts` lets a small piece or a button turn, and `Glass::suited` chooses where the app knows the backdrop |
| **Dialogs and sheets** | an opaque surface over a scrim | glass, and a sheet at full height more opaque | Material's: words want a quiet ground |
| **What is chosen** | a container in a quiet tone | the [symbol and label in the accent](https://developer.apple.com/design/human-interface-guidelines/color) | a solid fill of the scheme, moved to another tone of its colour where it would sink into the glass |
| **Sliders and switches** | opaque | glass while they are touched | what carries the value is solid; empty tracks and disabled fills are films, so the glass goes on under them |
