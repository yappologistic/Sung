# Languages

Sung speaks English and Spanish. It follows the system, or Settings, Appearance, *Language*. Titles,
names and the words on the command line stay as they are.

## Make one better

The words of each language are one file, such as `crates/sung-language/languages/es.po`, which any
editor for gettext opens (Poedit, for one) and any other editor too. Change what stands behind `msgstr`. What is in braces, as in `{count}`, stays as it is.

## Add one

French, for example:

1. `cargo xtask languages fr` makes `fr.po` with everything there is to translate. Put the rule for its
   plurals behind `Plural-Forms` at the top.
2. Translate it. `cargo xtask tidy` says what is still missing.
3. Add a line for it under `languages!` in `crates/sung-language/src/lib.rs`.

## In the code

Words for the screen are written as `tr!("Next song")`, and `cargo xtask languages` puts new
ones into every file.
