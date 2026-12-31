//! The smallest app with glass, and the quick start of the README, word for word.
//!
//! `cargo run --example hello`

use rune::{App, AppSpec, Color, Cx, El, el, row};
use rusty_glass::components::{Button, Size};
use rusty_glass::material3::{Role, Seed};
use rusty_glass::{Env, GlassCompositor, Stage};

#[derive(Default)]
struct Player {
    glass: Stage, // It remembers the pieces of glass and moves them.
    paused: bool,
}

fn view(player: &Player, cx: &mut Cx<Player>) -> El {
    // Every colour comes from one seed, as light, dark and strong as the system is.
    let seed = Seed::new(Color::srgb(0x0067_50a4)).system_contrast(cx);
    let scheme = seed.scheme(cx.system_dark());
    // Larger text of the system makes everything larger.
    cx.zoom(cx.system_text_scale());
    // What else the person asked for, such as less motion, and the ink of the focus ring.
    player.glass.set_env(Env::of(cx, scheme.on_surface));

    // Pieces of one group can join.
    let mut group = player.glass.group("transport");
    let label = if player.paused { "Play" } else { "Pause" };
    let play = Button::new(&scheme, "play", label)
        .size(Size::Medium)
        .color(Role::Primary)
        .on_press(|player: &mut Player| player.paused = !player.paused)
        .el(&mut group);
    let next = Button::new(&scheme, "next", "Next")
        .size(Size::Medium)
        .behind("play") // It comes out of the other button, and goes back into it.
        .shown(!player.paused)
        .on_press(|_: &mut Player| {})
        .el(&mut group);
    let glass = group.el(row().gap(8.0).child(play).child(next));

    // What stands before the glass in the view is what shows through it.
    let layer = || row().absolute(0.0, 0.0).w_full().h_full().center();
    let disc = el().size(136.0, 136.0).radius(68.0);
    el().w_full()
        .h_full()
        .fill(scheme.surface)
        .child(layer().child(disc.fill(scheme.tertiary_container)))
        .child(layer().child(glass))
}

fn main() {
    let _warming = rusty_glass::warm(); // The driver starts before the window asks for it.
    let window = AppSpec::new("Player", (480.0, 320.0), Player::default, view);
    App::new(window)
        .compositor(GlassCompositor::new(|player: &Player| &player.glass))
        .run();
}
