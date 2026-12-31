//! Measurements of the window, its panes and what stands in them.

/// The smallest target of anything that can be pressed
/// (M `/foundations/designing/structure`).
pub const TARGET: f32 = 48.0;

/// Material's window size classes (M `/foundations/layout/breakpoints/overview`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WindowClass {
    /// Under 600: one pane, floating navigation.
    Compact,
    /// 600 to 839: one pane, a rail.
    Medium,
    /// 840 to 1199: two panes.
    Expanded,
    /// 1200 to 1599: two panes.
    Large,
    /// From 1600: up to three panes, the rail open.
    ExtraLarge,
}

impl WindowClass {
    /// The class of a window `width` wide.
    pub fn of(width: f32) -> Self {
        match width {
            w if w < 600.0 => Self::Compact,
            w if w < 840.0 => Self::Medium,
            w if w < 1200.0 => Self::Expanded,
            w if w < 1600.0 => Self::Large,
            _ => Self::ExtraLarge,
        }
    }

    /// How many panes stand side by side.
    pub fn panes(self) -> usize {
        match self {
            Self::Compact | Self::Medium => 1,
            Self::Expanded | Self::Large => 2,
            Self::ExtraLarge => 3,
        }
    }

    /// A pane's margin: 16 on a compact window, 24 above it.
    pub fn margin(self) -> f32 {
        if self == Self::Compact {
            crate::space::L
        } else {
            crate::space::XL
        }
    }

    /// The width of a queue or lyrics pane (M `/foundations/layout/scaffold/panes`; S
    /// `PaneScaffoldDirective.kt`): 412 where three panes fit, 360 below.
    pub fn side_pane(self) -> f32 {
        if self == Self::ExtraLarge {
            412.0
        } else {
            LIST_PANE
        }
    }
}

/// The list pane beside a playlist.
pub const LIST_PANE: f32 = 360.0;
/// Between two panes, and between a pane and the window. Material's spacer is 24 between panes;
/// here a pane's own margins stand on both sides of the gap, which makes 56 between contents.
pub const PANE_GAP: f32 = 8.0;

/// The bar between two panes by which they are made wider and narrower, at rest and held (T
/// `DragHandleTokens`, `Width`, `Height`, `PressedWidth` and `PressedHeight`).
pub const PANE_HANDLE: (f32, f32) = (4.0, 48.0);
/// See [`PANE_HANDLE`].
pub const PANE_HANDLE_HELD: (f32, f32) = (12.0, 52.0);
/// What takes the pointer around it (T `DragHandleTokens`, `ContainerWidth`; W3C, WCAG 2.5.8: at
/// least 24). It lies over the outermost 8 of the panes, where nothing can be pressed.
pub const PANE_HANDLE_TARGET: f32 = 24.0;
/// How far a press of a key moves it.
pub const PANE_STEP: f32 = 16.0;
/// How near to the width a pane has by itself it is let go to have that.
pub const PANE_SNAP: f32 = 8.0;

/// The least a main pane may be: what an open rail leaves in the narrowest medium window. It is
/// also what a phone has.
pub const MAIN_LEAST: f32 = 600.0 - RAIL_OPEN - PANE_GAP;

/// The narrowest and shortest window everything still works in.
pub const WINDOW_MIN: (f32, f32) = (360.0, 480.0);

/// What the handle leaves of the main pane: as much between its margins as the narrowest window
/// has between its own.
pub const MAIN_KEEPS: f32 = WINDOW_MIN.0 + 2.0 * (crate::space::XL - crate::space::L);

/// The rail, collapsed (T `NavigationRailCollapsedTokens` gives 80 to 96).
pub const RAIL: f32 = 80.0;
/// The rail, open (T `NavigationRailExpandedTokens`: 220 to 360).
pub const RAIL_OPEN: f32 = 240.0;
/// The pill behind a collapsed rail item's glyph.
pub const RAIL_INDICATOR: (f32, f32) = (56.0, 32.0);
/// A rail item, either way.
pub const RAIL_ITEM: f32 = 56.0;

/// The floating navigation bar (T `NavigationBarTokens`, flexible height 64).
pub const NAV_BAR: f32 = 64.0;
/// Its items, and the pill behind the current one.
pub const NAV_ITEM: f32 = 56.0;
/// From the bar to the window's edge, and between the bar and the player.
pub const NAV_EDGE: f32 = 8.0;
/// How far a list scrolls before the bar folds.
pub const NAV_FOLD: f32 = 40.0;
/// Below this height the bar is folded from the start: two floating rows would leave under five
/// songs in sight.
pub const NAV_FOLD_HEIGHT: f32 = 680.0;

/// A page's header (T `AppBarSmallTokens`: 64).
pub const HEADER: f32 = 64.0;
/// One of the kinds in a choice over a page, wide enough for "Playlists".
pub const CHOICE: f32 = 90.0;
/// From here the choice of the library stands on one line with its buttons: four cells and their
/// padding, three buttons, the margins and 8 between.
pub const CHOICE_IN_LINE: f32 = 568.0;
/// Under the choice where it has a line of its own: 64 for the line before it, 48, and 8.
pub const CHOICE_TOP: f32 = 120.0;
/// Under the choice on the page of a search: the field and the choice with 8 over, between and
/// under them.
pub const SEARCH_TOP: f32 = 128.0;
/// A chip (T `FilterChipTokens`: 32).
pub const CHIP: f32 = 32.0;
/// A small button (T `ButtonSmallTokens`: 40).
pub const BUTTON: f32 = 40.0;
/// The large button that plays a page (T `ButtonMediumTokens`: 56).
pub const BUTTON_LARGE: f32 = 56.0;
/// The visible part of an icon button inside its 48 target (T `SmallIconButtonTokens`: 40).
pub const ICON_BUTTON: f32 = 40.0;
/// The search field (T `SearchBarTokens`: 56) and its widest.
pub const FIELD: f32 = 56.0;
/// M `/components/search/specs`: at most 720.
pub const FIELD_MAX: f32 = 720.0;
/// How far the words in a field of a form stand under its edge: 8 and the line of its name (S
/// `TextFieldDefaults.kt`, `TextFieldWithLabelVerticalPadding`, and `BodySmall`, 16 high).
pub const FIELD_NAME: f32 = 24.0;

/// Glyphs (T `SmallIconButtonTokens`, `MediumIconButtonTokens`, `LargeIconButtonTokens`).
pub const GLYPH_SMALL: f32 = 20.0;
/// The size nearly every glyph is drawn at.
pub const GLYPH: f32 = 24.0;
/// The glyph in the large play button, and in an empty page.
pub const GLYPH_LARGE: f32 = 40.0;

/// A row of two lines. Material's is 72; 64 is an 8 margin around a 48 cover, and shows one
/// more song in every eight.
pub const ROW: f32 = 64.0;
/// Its cover.
pub const ROW_COVER: f32 = 48.0;
/// A row of columns, from a pane [`COLUMNS`] wide.
pub const ROW_DENSE: f32 = 56.0;
/// Its cover.
pub const ROW_DENSE_COVER: f32 = 40.0;
/// How far a row is pushed sideways before letting go does something (S
/// `SwipeToDismissBox.kt`, `positionalThreshold`).
pub const ASIDE: f32 = 56.0;
/// Or how fast, in points a second (`DismissVelocityThreshold`).
pub const ASIDE_FAST: f32 = 125.0;
/// A row of columns that stands closer: as high as what can be pressed has to be (D
/// "Accessibility", 48).
pub const ROW_COMPACT: f32 = 48.0;
/// Its cover.
pub const ROW_COMPACT_COVER: f32 = 32.0;
/// The names above the columns.
pub const ROW_HEAD: f32 = 32.0;
/// The narrowest pane that shows a song in columns.
pub const COLUMNS: f32 = 840.0;
/// The narrowest pane with room in a row for its time and a grip: a title keeps half of it.
pub const GRIP_BESIDE_TIME: f32 = 480.0;
/// Room for a time.
pub const TIME: f32 = 56.0;
/// Room for the number of a song on an album.
pub const NUMBER: f32 = 40.0;

/// A tile on Home.
pub const TILE: f32 = 56.0;
/// A cover on a shelf, on a compact window.
pub const SHELF_COMPACT: f32 = 148.0;
/// A cover on a shelf.
pub const SHELF: f32 = 160.0;
/// The narrowest column of a grid of albums.
pub const GRID: f32 = 168.0;
/// The two lines under a cover, with the gap above them.
pub const CAPTION: f32 = 52.0;
/// The cover in a page's header.
pub const HEADER_COVER: f32 = 200.0;
/// The same on a compact window.
pub const HEADER_COVER_COMPACT: f32 = 112.0;
/// The best match of a search.
pub const TOP_RESULT: (f32, f32) = (320.0, 256.0);
/// The same laid flat.
pub const TOP_RESULT_FLAT: f32 = 112.0;

/// The player bar (T `DockedToolbarTokens`: 64).
pub const PLAYER: f32 = 64.0;
/// Its widest.
pub const PLAYER_MAX: f32 = 1120.0;
/// Its cover, inset 8 so the two rounds share a centre.
pub const PLAYER_COVER: f32 = 48.0;
/// From the player to the pane's sides and bottom.
pub const PLAYER_EDGE: f32 = 16.0;
/// Play in the bar: 56, and 96 on the page (T `LargeIconButtonTokens`).
pub const PLAY: f32 = 56.0;
/// Play on the now playing page, as wide as it is when its sides are out.
pub const PLAY_PAGE: (f32, f32) = (128.0, 96.0);
/// Previous and next on the now playing page.
pub const SIDE_PAGE: (f32, f32) = (64.0, 96.0);

/// The width and height of a seek or volume slider's handle (T `SliderTokens`: 44 high; here the
/// extra-small of M `/components/sliders/specs`, for a bar 64 high).
pub const HANDLE: (f32, f32) = (4.0, 28.0);
/// The space between handle and track.
pub const HANDLE_GAP: f32 = 4.0;
/// The line of progress where there is no room to seek
/// (T `LinearProgressIndicatorTokens`: 4).
pub const PROGRESS: f32 = 4.0;
/// The volume control that grows out of the bar.
pub const VOLUME: (f32, f32) = (312.0, 64.0);

/// The now playing cover at its largest.
pub const PLAYING_COVER: f32 = 480.0;
/// The widest column of lyrics.
pub const LYRICS_MAX: f32 = 640.0;

/// A menu (M `/components/menus/specs`: 112 to 280) and its items.
pub const MENU: f32 = 248.0;
/// The widest it may be, for languages with longer words than English.
pub const MENU_WIDE: f32 = 280.0;
/// T `ListTokens`: 48 for a menu item, which is also the least a target may be.
pub const MENU_ITEM: f32 = 48.0;
/// A dialog (T `DialogTokens`: 280 to 560).
pub const DIALOG: f32 = 400.0;
/// What a dialog that scrolls leaves of the window's height: its title, its buttons and the
/// spaces around them are 160, and 40 stays free above and below.
pub const DIALOG_REST: f32 = 240.0;
/// A bottom sheet's grip (T `SheetBottomTokens`).
pub const SHEET_GRIP: (f32, f32) = (32.0, 4.0);
/// How far a page comes in from the side it lies on, while the one before it goes as far the other
/// way. Compose moves pages by a fifth of the screen (S `NavigationTransitions.kt`,
/// `SlideFraction`), which is this on a phone. A wide pane keeps the distance, so that a large
/// surface does not cross half the window for one press.
pub const PAGE_SLIDE: f32 = 80.0;
/// The solid shape over the questions of the first run: a large button
/// (T `LargeIconButtonTokens`: 96).
pub const WELCOME: f32 = 96.0;
/// A snackbar with one line, and with two (T `SnackbarTokens`: 48 and 68).
pub const SNACKBAR: f32 = 48.0;
/// The second of them.
pub const SNACKBAR_LINES: f32 = 68.0;
/// Over and under its words, which are 20 a line.
pub const SNACKBAR_PAD: f32 = 14.0;
/// Its width where there is room.
pub const SNACKBAR_WIDTH: f32 = 360.0;
/// Its width with an answer of several words (S `Snackbar.kt`: at most 600).
pub const SNACKBAR_WIDE: f32 = 560.0;
/// The bar for chosen songs, under the player's height so that it weighs less.
pub const CHOSEN: f32 = 56.0;
/// Room in it for "128 songs", and for "128" where there is less.
pub const CHOSEN_COUNT: (f32, f32) = (84.0, 40.0);
/// The width of a usual letter of that.
pub const CHOSEN_LETTER: f32 = 8.5;
/// The disc over the words of a page that has nothing on it yet.
pub const BLANK: f32 = 72.0;
/// The list of the sections beside Settings, and the narrowest pane that has room for it.
pub const SECTIONS: f32 = 200.0;
/// See [`SECTIONS`].
pub const SECTIONS_BESIDE: f32 = 840.0;
/// The largest picture of a theme to choose from. Three stand beside one another on the narrowest
/// window too.
pub const THEME_CARD: (f32, f32) = (176.0, 96.0);
/// The line around the chosen one.
pub const CARD_CHOSEN: f32 = 2.0;
/// The widest group of settings.
pub const SETTINGS_MAX: f32 = 640.0;
/// A setting.
pub const SETTING: f32 = 64.0;
/// The box of something to mark (T `CheckboxTokens`, `ContainerWidth`).
pub const CHECKBOX: f32 = 18.0;
/// A switch (T `SwitchTokens`): track.
pub const SWITCH: (f32, f32) = (52.0, 32.0);
/// Its handle off, on and pressed.
pub const SWITCH_HANDLE: [f32; 3] = [16.0, 24.0, 28.0];

/// The loading indicator (T `LoadingIndicatorTokens`: 48 with a 38 shape in it).
pub const LOADING: f32 = 48.0;
/// The shape inside.
pub const LOADING_SHAPE: f32 = 38.0;

/// The thinnest line: a border, a divider, and how far a ring's inner stroke starts from the edge.
pub const HAIRLINE: f32 = 1.0;
/// A focus ring (S `Ripple.kt`, `InsetFocusRingThemeConfiguration`): an outer stroke of 2.
pub const RING_OUTER: f32 = 2.0;
/// An inner stroke of 3 that starts 1 in.
pub const RING_INNER: f32 = 3.0;

/// How far above the lower edge of the lowest glass a page begins to be calmed towards its end,
/// and how much of it is gone there.
pub const EDGE_LEAD: f32 = 16.0;
/// See [`EDGE_LEAD`].
pub const EDGE_CALM: f32 = 0.6;
/// How far above the glass the words of a list begin to fade.
pub const EDGE_WORDS: f32 = 24.0;
/// How far above the glass words among covers go out.
pub const EDGE_SINK: f32 = 4.0;
/// How much of them is gone under the middle of it.
pub const EDGE_GONE: f32 = 0.9;
/// How far from the window's edge a list under glass is whole. At the top words stand beside the
/// glass too, in the row of the controls, and are to be read as passing beneath it: 30 % at the
/// middle of that row. At the end the player takes the whole width, so what is under it stays
/// bright.
pub const FADE_TOP: f32 = 88.0;
/// See [`FADE_TOP`].
pub const FADE_END: f32 = 24.0;

/// The least a title in the player bar keeps beside previous and next: twelve letters.
pub const TITLE_LEAST: f32 = 112.0;
/// The least it keeps beside anything more.
pub const TITLE_LESS: f32 = 144.0;
/// The width a title in the bar grows to before the slider does.
pub const TITLE_MOST: f32 = 200.0;
/// The narrowest seek slider in the bar, with its times: 112 of track, half a pixel a second in
/// a song of four minutes.
pub const SEEK_LEAST: f32 = 192.0;
/// The widest.
pub const SEEK_MOST: f32 = 480.0;
/// Room for one of its times.
pub const SEEK_TIME: f32 = 40.0;
/// The same with one digit for the hours: `2:59:58` measures 52.5 at 12.
pub const SEEK_HOURS: f32 = 56.0;
/// The same with two digits for the hours.
pub const SEEK_TENS: f32 = 64.0;
/// The shortest slider for the volume: at 5 % a step, 4 points each.
pub const VOLUME_LEAST: f32 = 80.0;
/// From the bar to the volume above it.
pub const VOLUME_GAP: f32 = 8.0;
/// The least cover that page shows, below which it scrolls: previous, play and next side by side
/// with their gaps and a margin of 16.
pub const PLAYING_COVER_LEAST: f32 = 304.0;
/// A pinned playlist in the open rail.
pub const PINNED: f32 = 48.0;
/// Its cover.
pub const PINNED_COVER: f32 = 32.0;
/// The photo at the top of an artist's page, and on a compact window.
pub const PHOTO: (f32, f32) = (320.0, 240.0);
/// How far the colours of a cover go on beneath it on its page, until they are gone.
pub const GROUND_AFTER: f32 = 96.0;
/// The narrowest pane with a large cover beside its title: below it the title would have less
/// room than the cover.
pub const BESIDE_COVER: f32 = 600.0;
/// One choice of a switch between faces, wide enough for "Data saver".
pub const FACES: f32 = 104.0;
/// The glyphs of previous and next on the now playing page (T `IconButtonLargeTokens`,
/// `IconSize`: 32, with 16 on either side in the narrow width).
pub const SIDE_GLYPH: f32 = 32.0;
/// The slider for how much glass there is, its percentage, and the cover beside it with the
/// piece of glass on that.
pub const LEVEL: f32 = 200.0;
/// Room for "100%".
pub const LEVEL_WORDS: f32 = 44.0;
/// The cover.
pub const SAMPLE: (f32, f32) = (112.0, 72.0);
/// The glass: three small glyphs, 12 in from its ends.
pub const SAMPLE_GLASS: (f32, f32) = (100.0, 40.0);
/// The least room in a group of settings for all of that beside a name.
pub const LEVEL_BESIDE: f32 = 500.0;

/// The curve of the tone: how high it is, and how high in a window lower than
/// [`LOW`](TONE_LOW). Material has no such control. Its ten handles stand in columns as wide as
/// there is room, at least 36 in the narrowest window, and each column is the target.
pub const TONE: f32 = 224.0;
/// The same in a low window, so that the curve and what is under it are seen together.
pub const TONE_FLAT: f32 = 160.0;
/// A window lower than this is low.
pub const TONE_LOW: f32 = 640.0;
/// A handle on the curve: the thumb of Material's switch while it is on (T `SwitchTokens`,
/// `SelectedHandleWidth`: 24) less the room for its glyph, for there is none.
pub const TONE_HANDLE: f32 = 16.0;
/// The curve drawn small on the chip of a preset.
pub const TONE_SMALL: (f32, f32) = (28.0, 16.0);

/// The names in the list of a song's details: "Album artist" fits.
pub const FACT_NAME: f32 = 112.0;

/// The calendar of listening: from one square to the next, at least and at most. Material has no
/// such chart. The least is what the days of half a year fit into beside each other in a compact
/// window, the most is a square as high as the names beside it.
pub const DAY_PITCH: [f32; 2] = [13.0, 19.0];
/// Between two squares.
pub const DAY_GAP: f32 = 3.0;
/// The corners of a square (M `/styles/shape`: extra small would make a dot of it).
pub const DAY_RADIUS: f32 = 3.0;
/// Room for "Mon" before the squares.
pub const DAY_NAME: f32 = 36.0;
/// Room for the months over them.
pub const DAY_MONTHS: f32 = 20.0;

/// The size a cover is loaded at to be looked at by itself: as much as a source has, twice over on
/// a dense screen. Decoded it is 4 MB, or 16, and is let go when it is closed.
pub const VIEW: f32 = 1000.0;
/// The size it is there in at once, which is that of the page of the song.
pub const VIEW_FIRST: f32 = 480.0;
/// Room for "400%" between two buttons.
pub const VIEW_PERCENT: f32 = 64.0;
/// A press that moved farther than this was a drag. Rune ends a run of clicks there too.
pub const DRAG_STARTS: f32 = 4.0;

/// The mini player: a cover, beside it the title, the artist, the line being sung and the buttons,
/// and the slider under them. Material has no such window; every part of it is as large as in the
/// player bar.
pub const MINI: (f32, f32) = (440.0, 220.0);
/// The mini player as the cover alone.
pub const MINI_SQUARE: (f32, f32) = (240.0, 240.0);
/// The mini player as one line: as high as the player bar.
pub const MINI_STRIP: (f32, f32) = (480.0, 64.0);
/// The mini player with the line that is sung, over the next one.
pub const MINI_WORDS: (f32, f32) = (560.0, 152.0);
/// Its cover: as high as three lines and the buttons.
pub const MINI_COVER: f32 = 136.0;
/// The glass its buttons stand on.
pub const MINI_CONTROLS: f32 = 56.0;
/// The line being sung stands this far under the top of the title: under two lines and 4 apart.
pub const MINI_LINE: f32 = 48.0;

/// The window drawn in [`THEME_CARD`]: about a tenth of itself, as far as a tenth can be seen.
pub mod sketch {
    /// The rail.
    pub const RAIL: f32 = 14.0;
    /// A place in it.
    pub const PLACE: [f32; 2] = [10.0, 5.0];
    /// The name of the page.
    pub const TITLE: [f32; 2] = [34.0, 5.0];
    /// The height of a cover.
    pub const COVER: f32 = 20.0;
    /// See [`COVER`].
    pub const COVER_RADIUS: f32 = 3.0;
    /// The height of the player.
    pub const PLAYER: f32 = 15.0;
    /// Its seek bar.
    pub const SEEK: [f32; 2] = [16.0, 2.0];
}
