# Colours of your own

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

## From your wallpaper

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

## A window one can see through

On Linux *Window transparency* in the same part of Settings lets the desktop show through, as far as
titles can still be read. A blur behind it is a matter of your compositor.
