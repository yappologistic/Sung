//! The colours a person wrote down for the whole window, in `colours.toml` beside the settings.

/// What the file names, for the light window and for the dark one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnColours {
    /// While the window is light.
    pub light: Shades,
    /// While it is dark.
    pub dark: Shades,
}

/// The colours of one of the two, as `0xRRGGBB`. What is not named stays as it is by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shades {
    /// Buttons, switches, what is chosen, play and the seek bar.
    pub accent: Option<u32>,
    /// The panes. Everything that lies on them or behind them is a step lighter or darker.
    pub surface: Option<u32>,
    /// The text.
    pub text: Option<u32>,
}

impl OwnColours {
    /// Those for a dark window, or for a light one.
    pub const fn shades(&self, dark: bool) -> &Shades {
        if dark { &self.dark } else { &self.light }
    }
}
