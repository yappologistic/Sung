//! A question or a few settings that have to be answered first.

use std::fmt;

use rune::{AnimExt, Curve, Easing, El, Icon, IntoPressHandler, ScrollSpec, Transition, TxHandler};

use super::{Button, Ground};
use crate::material3::{Elevation, Fill, Scheme, shape, state, type_scale};
use crate::stage::Stage;

/// `AlertDialog.kt`: `DialogMinWidth`, `DialogMaxWidth`, `dialogPadding`, `IconPadding` and
/// `TitlePadding`, `textPadding`, `ButtonsMainAxisSpacing`.
const NARROWEST: f32 = 280.0;
const WIDEST: f32 = 560.0;
const PADDING: f32 = 24.0;
const UNDER_TITLE: f32 = 16.0;
const UNDER_BODY: f32 = 24.0;
const BETWEEN: f32 = 8.0;
/// `DialogTokens.kt`: `IconSize`.
const ICON: f32 = 24.0;
/// The most of its height, and the room around it in a small window: `max-height` in
/// <https://github.com/material-components/material-web/blob/main/dialog/internal/_dialog.scss>.
const TALLEST: f32 = 560.0;
const AROUND: f32 = 24.0;
/// From how far above it comes, and in which seconds it comes and goes:
/// <https://github.com/material-components/material-web/blob/main/dialog/internal/animations.ts>.
/// It is opaque nearly at once and to nearly the end, so that nobody reads two pages through one
/// another. Its box grows there as well, which is left out here.
const ABOVE: f32 = -50.0;
const COMES: f32 = 0.5;
const GOES: f32 = 0.15;
const FADES: f32 = 0.05;
/// Without the way there is only the fade, which is that of the content there.
const FADES_ALONE: [f32; 2] = [0.25, 0.1];
/// `EASING.EMPHASIZED` and `EASING.EMPHASIZED_ACCELERATE` in
/// <https://github.com/material-components/material-web/blob/main/internal/motion/animation.ts>.
const EMPHASIZED: Easing = Easing::cubic(0.3, 0.0, 0.0, 1.0);
const ACCELERATE: Easing = Easing::cubic(0.3, 0.0, 0.8, 0.15);
/// How far text that scrolls fades at its ends.
const EDGE: f32 = 16.0;

type Make<'a> = Box<dyn FnOnce(&Ground<'a>) -> El + 'a>;

/// Material's basic dialog (`AlertDialog.kt`, `DialogTokens.kt`): a headline, a few words or a few
/// controls, and the answers, over a scrim. It is the one component here that is not glass, because
/// it asks for all of a person's attention and is there to be read.
///
/// Write it last in the root of the view, over everything, and keep it there while it is closed: it
/// takes no room and no press then, and what is on it is not made. What it showed last stays on it
/// while it goes.
///
/// While it is open nothing else can be reached, by pointer, keyboard or screen reader. The
/// keyboard begins at the first control on it, which without any content is the first action, so
/// begin with the harmless one. It goes back to where it was when the dialog closes. If a line of a
/// [`Menu`](super::Menu) opened it, that is gone by then: name the button of the menu with
/// [`returns_to`](Self::returns_to).
///
/// It is as wide as what is on it wants, from 280 to 560 points and never wider than the window
/// allows. What is too long for the window scrolls between the headline and the actions. Actions
/// that do not fit beside each other stand under each other in the same order, which is that of the
/// keyboard. Compose has the last one on top then.
///
/// ```
/// use rune::{Color, El, el};
/// use rusty_glass::Stage;
/// use rusty_glass::components::{Button, Dialog};
/// use rusty_glass::material3::Seed;
///
/// #[derive(Default)]
/// struct Files { glass: Stage, asks: bool, gone: bool }
///
/// fn view(files: &Files) -> El {
///     let scheme = Seed::new(Color::srgb(0x0067_50a4)).scheme(false);
///     let keep = Button::new(&scheme, "keep", "Keep")
///         .on_press(|files: &mut Files| files.asks = false);
///     let delete = Button::new(&scheme, "delete", "Delete").on_press(|files: &mut Files| {
///         files.asks = false;
///         files.gone = true;
///     });
///     let question = Dialog::new(&scheme, &files.glass, "ask", "Delete this file?", files.asks)
///         .text("Nobody can bring it back.")
///         .action(keep)
///         .action(delete)
///         .on_dismiss(|files: &mut Files| files.asks = false)
///         .el();
///     el().w_full().h_full().fill(scheme.surface).child(question)
/// }
/// # let _ = view(&Files { asks: true, ..Files::default() });
/// ```
pub struct Dialog<'a> {
    scheme: &'a Scheme,
    stage: Stage,
    key: String,
    title: String,
    open: bool,
    icon: Option<&'static Icon>,
    text: Option<String>,
    content: Vec<Make<'a>>,
    actions: Vec<Button<'a>>,
    alert: bool,
    home: Option<String>,
    dismiss: Option<TxHandler>,
}

impl fmt::Debug for Dialog<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dialog")
            .field("key", &self.key)
            .field("title", &self.title)
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

impl<'a> Dialog<'a> {
    /// A dialog with a headline, open or closed. `key` is its own in the window.
    pub fn new(
        scheme: &'a Scheme,
        stage: &Stage,
        key: &str,
        title: impl Into<String>,
        open: bool,
    ) -> Self {
        Self {
            scheme,
            stage: stage.clone(),
            key: key.to_owned(),
            title: title.into(),
            open,
            icon: None,
            text: None,
            content: Vec::new(),
            actions: Vec::new(),
            alert: false,
            home: None,
            dismiss: None,
        }
    }

    /// A sign over the headline, which stands in the middle then.
    #[must_use]
    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The words under the headline. A screen reader says them when the dialog opens.
    #[must_use]
    pub fn text(mut self, words: impl Into<String>) -> Self {
        self.text = Some(words.into());
        self
    }

    /// Content of the app under the words, such as a list of settings. `make` is called while the
    /// dialog is open, and gets the ground that a [`Slider`](super::Slider), a
    /// [`Switch`](super::Switch) and the like stand on.
    #[must_use]
    pub fn child(mut self, make: impl FnOnce(&Ground<'a>) -> El + 'a) -> Self {
        self.content.push(Box::new(make));
        self
    }

    /// An answer, after those before it. Without a [`color`](Button::color) it is a text button in
    /// the accent, as Material has them. Two are enough for most dialogs, and three for any.
    #[must_use]
    pub fn action(mut self, button: Button<'a>) -> Self {
        self.actions.push(button);
        self
    }

    /// It interrupts with something that cannot wait, and a screen reader says so (`alertdialog`).
    #[must_use]
    pub fn alert(mut self) -> Self {
        self.alert = true;
        self
    }

    /// What gets the keyboard when the dialog has closed, by its key, where what had it before is
    /// gone.
    #[must_use]
    pub fn returns_to(mut self, key: &str) -> Self {
        self.home = Some(key.to_owned());
        self
    }

    /// Escape, or a press beside the dialog. Without this neither does anything, and only the
    /// dialog's own actions close it.
    #[must_use]
    pub fn on_dismiss<M>(mut self, handler: impl IntoPressHandler<M>) -> Self {
        self.dismiss = Some(handler.into_tx_handler());
        self
    }

    /// The dialog, as a layer over all that stands before it in the same parent.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn el(self) -> El {
        let layer = rune::el()
            .key(format!("{}/layer", self.key))
            .absolute(0.0, 0.0)
            .w_full()
            .h_full();
        if !self.open {
            return layer;
        }
        let fade = |seconds| Curve::tween(seconds, Easing::LINEAR);
        let scrim = rune::el()
            .key(format!("{}/scrim", self.key))
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(self.scheme.scrim.alpha(state::SCRIM))
            .a11y_hidden()
            .transition(Transition::opacity())
            .transition_motion(fade(COMES), fade(GOES));
        let (way, enters, leaves) = if self.stage.env().reduced_motion {
            let [enters, leaves] = FADES_ALONE;
            (Transition::opacity(), fade(enters), fade(leaves).into())
        } else {
            let way = Transition::offset(0.0, ABOVE).combined(Transition::opacity());
            (way, fade(FADES), fade(FADES).delay(GOES - FADES))
        };
        let place = rune::col()
            .key(format!("{}/place", self.key))
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .padding(AROUND)
            .center()
            .transition(way)
            .transition_motion(
                Curve::tween(COMES, EMPHASIZED),
                Curve::tween(GOES, ACCELERATE),
            )
            .transition_opacity_motion(enters, leaves);
        // The most it may have, of which it takes what it needs.
        let most = rune::row()
            .w_full()
            .max_w(WIDEST)
            .h_full()
            .max_h(TALLEST)
            .center();
        layer
            .child(scrim)
            .child(place.child(most.child(self.sheet())))
    }

    fn sheet(self) -> El {
        let scheme = self.scheme;
        let fill = Fill {
            color: scheme.surface_container_high,
            ink: scheme.on_surface,
        };
        let ground = Ground::solid(scheme, &self.stage, fill);
        let part = || rune::row().w_full().px(PADDING);
        let words = format!("{}/words", self.key);
        let described = self.text.is_some();
        let has_body = described || !self.content.is_empty();
        let middle = self.icon.is_some();
        let sign = self.icon.map(|icon| {
            part()
                .justify_center()
                .pb(UNDER_TITLE)
                .child(rune::icon(icon, ICON).color(scheme.secondary).a11y_hidden())
        });
        let title = rune::text(&*self.title)
            .font(type_scale::HEADLINE_SMALL)
            .color(ground.line())
            .role("heading")
            .wrap()
            .min_w(0.0)
            .shrink();
        let title = part().pb(UNDER_TITLE).child(if middle {
            title.align(rune::Align::Center).grow(1.0)
        } else {
            title
        });
        let body = rune::col()
            .w_full()
            .px(PADDING)
            .gap(UNDER_TITLE)
            .children(self.text.map(|text| {
                rune::text(text)
                    .key(words.clone())
                    .font(type_scale::BODY_MEDIUM)
                    .color(ground.quiet())
                    .wrap()
            }))
            .children(self.content.into_iter().map(|make| make(&ground)));
        let body = has_body.then(|| {
            rune::col()
                .key(format!("{}/body", self.key))
                .w_full()
                .min_h(0.0)
                .shrink()
                .scroll(ScrollSpec::default())
                .scroll_edge_fade(EDGE)
                .child(body)
        });
        let actions = part()
            .pt(if has_body { UNDER_BODY } else { 0.0 })
            // Every button has room around it already, up to the 48 points of its target.
            .gaps(0.0, BETWEEN)
            .flex_wrap()
            .justify_end()
            .children(self.actions.into_iter().map(|button| button.on(&ground)));
        let mut sheet = rune::col()
            .key(self.key)
            .max_w_full()
            .max_h_full()
            .py(PADDING)
            .radius(shape::EXTRA_LARGE)
            .fill(fill.color)
            .role(if self.alert { "alertdialog" } else { "dialog" })
            .label(self.title)
            // It asks for the least width and gives way where the window is narrower.
            .child(rune::el().w(NARROWEST).max_w_full())
            .children(sign)
            .child(title)
            .children(body)
            .child(actions);
        for shadow in Elevation::Level3.shadows(scheme.shadow) {
            sheet = sheet.box_shadow(shadow);
        }
        if described {
            sheet = sheet.described_by(words);
        }
        if let Some(home) = self.home {
            sheet = sheet.focus_return(home);
        }
        match self.dismiss {
            Some(dismiss) => sheet.modal_handler(true, dismiss),
            None => sheet.modal_trap(),
        }
    }
}
