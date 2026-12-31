# Third-party notices

Rusty Glass is under the [MIT licence](LICENSE). Two of its files follow the work of others under
another licence, and some of its numbers are published by others. This page says which.

An application that ships Rusty Glass ships this page or its content as well, together with
[LICENSE](LICENSE) and [LICENSES/Apache-2.0.txt](LICENSES/Apache-2.0.txt).

## material-color-utilities

- Source: <https://github.com/material-foundation/material-color-utilities>, commit e7dd2e6
- Copyright 2021, 2022, 2023, 2025 Google LLC
- Licence: Apache License, Version 2.0, in [LICENSES/Apache-2.0.txt](LICENSES/Apache-2.0.txt). The
  project has no NOTICE file.

| Here | What it follows |
|---|---|
| `src/material3/spec.rs` | the palettes, tables and rules in `dynamic_scheme.ts`, `color_spec_2021.ts`, `color_spec_2025.ts`, `dynamic_color.ts`, `contrast_curve.ts`, `contrast.ts`, `hct.ts` and `tonal_palette.ts` |
| `src/material3/hct.rs` | the solver and the constants in `hct_solver.ts`, `cam16.ts`, `viewing_conditions.ts`, `color_utils.ts` and `temperature_cache.ts` |

**Changes:** both files are written anew in Rust, with other names and another structure, and hold
only what a scheme for phones needs. The search along the edge of sRGB in `hct.rs` is a different
one. The changes are under the MIT licence.

`tests/it/material3.txt` is what the library prints for 120 schemes. The tests compare with it. The
colours in one test of `tests/it/material3.rs` come from its `hct_test.ts`.

## Numbers

These places take single values from published design tokens, and no code. Each names its source.

- `androidx.compose.material3`, Copyright The Android Open Source Project, Apache License 2.0:
  `src/material3/elevation.rs`, `motion.rs`, `shape.rs`, `state.rs`, `type_scale.rs` and `window.rs`
- `material-web`, Copyright Google LLC, Apache License 2.0: the shadows in
  `src/material3/elevation.rs`

## Rune

Rusty Glass is built on [Rune](https://github.com/anomalyco/rune), Copyright (c) 2026 Anomaly, MIT
licence. Nothing of Rune is in this repository: Cargo fetches it. Rune has
[notices of its own](https://github.com/anomalyco/rune/blob/fe9b5cfd5409a32d66958d3ecad4645197ae2c75/THIRD_PARTY_NOTICES.md),
which an application has to pass on too.

## Pictures and icons

The covers, the branches and the icons of the examples are computed or drawn in `examples/gallery`,
and are under the MIT licence.
