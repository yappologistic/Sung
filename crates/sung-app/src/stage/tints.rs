//! The colours of the cover in a setting that a shader draws. Another song brings others, and they
//! glide there as what lies behind the page does: a sky that changed in one picture would flash.

use rune::{Color, Live};
use sung_model::{Art, Scene};
use sung_theme::motion;

use super::{horizon, records};
use crate::App;
use crate::ring::Pose;

/// What a shader takes of them.
pub(super) type Shades = [Color; 4];

/// The colours of the cover on their way.
#[derive(Debug)]
pub(super) struct Tints {
    scene: Scene,
    dark: bool,
    from: [Color; 2],
    to: [Color; 2],
    share: Pose,
    live: [Live<Color>; 4],
}

impl Tints {
    /// The ground and the light as they are now.
    fn now(&self) -> [Color; 2] {
        let share = self.share.at;
        let [from, to] = [self.from, self.to];
        [mix(from[0], to[0], share), mix(from[1], to[1], share)]
    }
}

pub(super) fn mix(a: Color, b: Color, share: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * share,
        g: a.g + (b.g - a.g) * share,
        b: a.b + (b.b - a.b) * share,
        a: 1.0,
    }
}

fn shades(scene: Scene, dark: bool, [ground, light]: [Color; 2]) -> Shades {
    if scene == Scene::Horizon {
        horizon::shades(dark, ground, light)
    } else {
        records::shades(dark, ground, light)
    }
}

impl App {
    /// What the shader of `scene` follows.
    pub(super) fn tints(&self, scene: Scene, art: Option<&Art>, dark: bool) -> [Live<Color>; 4] {
        match &self.scenery.tints {
            Some(tints) if tints.scene == scene => tints.live.clone(),
            _ => shades(scene, dark, self.field(art, dark)).map(Live::new),
        }
    }

    /// Goes on to the colours of the song that plays. Returns whether they are on their way, and
    /// whether the view has to look at them anew.
    pub(super) fn tint(&mut self, scene: Scene, passed: f32, still: bool) -> (bool, bool) {
        let page = self.scenery.dress.get();
        let dark = page.map_or_else(|| self.theme().dark, |page| page.dark);
        let kept = self.scenery.tints.take();
        let kept = kept.filter(|tints| tints.scene == scene);
        let is_new = kept.is_none();
        let track = self.now.player.track.clone();
        let art = track.as_ref().and_then(|track| track.art.as_ref());
        let waits = art.is_some_and(|art| self.fields(art, dark).is_none());
        let to = match &kept {
            // Its colours are not there yet. Going to none on the way would be a blink as well.
            Some(kept) if waits && kept.dark == dark => kept.to,
            _ => self.field(art, dark),
        };
        let mut tints = kept.unwrap_or_else(|| Tints {
            scene,
            dark,
            from: to,
            to,
            share: Pose::still(1.0),
            live: shades(scene, dark, to).map(Live::new),
        });
        if still || tints.dark != dark {
            // Light and dark change at once, as in the rest of the window.
            (tints.from, tints.to, tints.share) = (to, to, Pose::still(1.0));
            tints.dark = dark;
        } else if tints.to != to {
            (tints.from, tints.to, tints.share) = (tints.now(), to, Pose::still(0.0));
        }
        let moves = tints.share.go(motion::SLOW_EFFECTS, 1.0, passed);
        let shades = shades(scene, dark, tints.now());
        for (live, shade) in tints.live.iter().zip(shades) {
            live.set(shade);
        }
        self.scenery.tints = Some(tints);
        (moves, is_new)
    }
}
