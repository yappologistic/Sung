//! A symbol that can become another one.

use rune::{Color, El, Icon, Live, Transition};

use crate::material3::MotionScheme;

/// How large a symbol is when it begins to come, and when it is gone.
const SMALL: f32 = 0.6;

/// A symbol on glass, in `ink`. Given another icon in a later view, it goes over into that one: the
/// old one shrinks and fades while the new one grows in its place. An icon that is written with
/// [`rune::icon`] is another one from one frame to the next.
///
/// For a button that says what a press will do, such as one that plays and pauses. The buttons of
/// this module have it already. Where motion is reduced it is a fade.
///
/// ```
/// use rune::{Color, El, Icon, row};
/// use rusty_glass::components::symbol;
/// use rusty_glass::{Glass, Stage};
///
/// static PLAY: Icon = Icon { name: "play", view: 24.0, body: "<path d='M8 5l11 7-11 7z'/>" };
/// static PAUSE: Icon = Icon { name: "pause", view: 24.0, body: "<path d='M6 5h4v14H6zM14 5h4v14h-4z'/>" };
///
/// struct Player { glass: Stage, playing: bool }
///
/// fn play(player: &Player) -> El {
///     let mut group = player.glass.group("play");
///     let button = group
///         .piece("play", Glass::icon(Color::srgb(0xf2f2f7), Color::srgb(0x1c1c1e)))
///         .size(128.0, 96.0)
///         .radius(28.0)
///         .label(if player.playing { "Pause" } else { "Play" })
///         .on_press(|player: &mut Player| player.playing = !player.playing);
///     let sign = symbol(if player.playing { &PAUSE } else { &PLAY }, 30.0, &button.ink());
///     let button = button.child(sign).el();
///     group.el(row().child(button))
/// }
/// # let _ = play(&Player { glass: Stage::new(), playing: true });
/// ```
#[must_use = "an element is there only where the view lays it out"]
pub fn symbol(icon: &'static Icon, size: f32, ink: &Live<Color>) -> El {
    changing(icon, size, |icon| icon.live_text_color(ink))
}

/// The same with a colour of any kind, which `paint` gives it.
pub(super) fn changing(icon: &'static Icon, size: f32, paint: impl FnOnce(El) -> El) -> El {
    let motion = MotionScheme::EXPRESSIVE;
    let sign = paint(rune::icon(icon, size))
        .key(icon.name)
        .absolute(0.0, 0.0)
        .transition(
            Transition::scale(SMALL)
                .allow_small_scale()
                .combined(Transition::opacity()),
        )
        .transition_motion(motion.fast_spatial, motion.fast_spatial)
        .transition_opacity_motion(motion.default_effects, motion.default_effects);
    rune::el()
        .size(size, size)
        .shrink_by(0.0)
        .mount_whole()
        .child(sign)
}
