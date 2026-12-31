//! A picture of the person's own for a playlist: which part of it becomes the cover.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use rune::{
    Drag, El, FileDialogOptions, Key, KeyEvent, Phase, SurfaceFit, Tx, WheelEvent, col, el,
};
use sung_language::tr;
use sung_model::{Art, CollectionId, Command, Crop, Edit};
use sung_theme::{metrics, shape, space};
use sung_ui::{Button, Look, Slider, dialog, loading};

use crate::App;
use crate::app::Overlay;
use crate::dial::Dial;
use crate::tending::{close, said};
use crate::{files, tuning};

/// How much closer than the largest square one can get.
const MOST: f32 = 3.0;
/// One press of an arrow key moves the picture by this share of what is seen.
const PAN: f32 = 0.1;

/// The part that was chosen so far.
#[derive(Debug)]
pub(crate) struct Cropping {
    id: CollectionId,
    file: PathBuf,
    /// The address of a small copy of it.
    picture: Art,
    /// The middle of the part, 0 to 1 across and down the picture.
    at: [f32; 2],
    /// That when a drag began.
    held: Option<[f32; 2]>,
    /// How much closer than the largest square.
    zoom: f32,
    slider: Dial,
}

fn times(zoom: f32) -> String {
    format!("{zoom:.1}×")
}

impl Cropping {
    fn new(id: CollectionId, file: PathBuf) -> Self {
        // The same file may hold another picture than the last time.
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let stamp = now.unwrap_or_default().as_millis().to_string();
        let path = file.to_string_lossy();
        let picture = Art::own(&stamp, &path).unwrap_or_else(|| Art((&*path).into()));
        let mut cropping = Self {
            id,
            file,
            picture,
            at: [0.5; 2],
            held: None,
            zoom: 1.0,
            slider: Dial::new([1.0, MOST], 0.1, times),
        };
        cropping.slider.settle(1.0);
        cropping
    }

    /// How large the picture is drawn for its part to fill a square of `side`.
    fn drawn(&self, [w, h]: [f32; 2], side: f32) -> [f32; 2] {
        let scale = side * self.zoom / w.min(h);
        [w * scale, h * scale]
    }

    /// Goes to another part, never beyond an edge of the picture.
    fn go(&mut self, to: [f32; 2], picture: [f32; 2]) {
        let drawn = self.drawn(picture, 1.0);
        for ((at, to), drawn) in self.at.iter_mut().zip(to).zip(drawn) {
            // Half of what is seen, as a share of the picture.
            let half = 0.5 / drawn;
            *at = to.clamp(half, 1.0 - half);
        }
    }

    fn set_zoom(&mut self, zoom: f32, picture: [f32; 2]) {
        self.zoom = zoom.clamp(1.0, MOST);
        self.slider.ask(self.zoom, self.zoom);
        self.slider.settle(self.zoom);
        self.go(self.at, picture);
    }
}

/// Asks the desktop for a picture, and then for the part of it.
pub(crate) fn choose(id: CollectionId, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: tr!("Choose a cover").to_owned(),
        ..FileDialogOptions::default()
    };
    let options = options.filter(tr!("Pictures"), &["png", "jpg", "jpeg", "webp"]);
    tx.open_file(
        options,
        move |app: &mut App, answer, _: &mut Tx| match answer {
            Ok(Some(file)) => app.crop(id, file),
            Ok(None) => {}
            Err(_) => files::no_dialog(app),
        },
    );
}

impl App {
    /// Opens the dialog for a picture.
    pub(crate) fn crop(&mut self, id: CollectionId, file: PathBuf) {
        self.overlay = Some(Overlay::Crop(Box::new(Cropping::new(id, file))));
    }

    /// Changes the part, once the picture is there.
    fn cropped(&mut self, with: impl FnOnce(&mut Cropping, [f32; 2])) {
        let Some(size) = self.crop_picture().and_then(|picture| size_of(&picture)) else {
            return;
        };
        if let Some(Overlay::Crop(cropping)) = &mut self.overlay {
            with(cropping, size);
        }
    }

    fn crop_picture(&self) -> Option<sung_ui::Picture> {
        let Some(Overlay::Crop(cropping)) = &self.overlay else {
            return None;
        };
        let address = &cropping.picture.0;
        Some(self.covers.once(address, metrics::VIEW, self.scale.get()))
    }

    fn crop_key(&mut self, key: &KeyEvent) -> bool {
        let by = match &key.key {
            Key::Left => [-PAN, 0.0],
            Key::Right => [PAN, 0.0],
            Key::Up => [0.0, -PAN],
            Key::Down => [0.0, PAN],
            _ => return false,
        };
        self.cropped(|cropping, size| {
            let [w, h] = cropping.drawn(size, 1.0);
            let [x, y] = cropping.at;
            cropping.go([x + by[0] / w, y + by[1] / h], size);
        });
        true
    }

    fn save_cover(&mut self) {
        let Some(Overlay::Crop(cropping)) = self.overlay.take() else {
            return;
        };
        let [x, y] = cropping.at;
        let zoom = cropping.zoom;
        self.send(Command::Edit(Edit::SetCover {
            id: cropping.id,
            file: cropping.file,
            crop: Crop { x, y, zoom },
        }));
    }
}

fn size_of(picture: &rune::Image) -> Option<[f32; 2]> {
    #[expect(clippy::cast_precision_loss, reason = "a picture's side")]
    let size = picture.size().map(|size| size.map(|side| side as f32));
    size.filter(|[w, h]| *w > 0.0 && *h > 0.0)
}

/// The dialog: the part as the cover will be, and how close it is.
pub(crate) fn dialog_of(app: &App, cropping: &Cropping) -> El {
    let t = &app.theme();
    let width = tuning::room(app);
    // Beside the picture there are a title, the slider and the buttons.
    let rest = metrics::DIALOG_REST + metrics::TARGET;
    let side = width
        .min(app.layout.get().height - rest)
        .max(metrics::HEADER_COVER_COMPACT);
    let picture = app.crop_picture();
    let failed = picture
        .as_ref()
        .is_some_and(|picture| picture.error().is_some());
    let size = picture.as_deref().and_then(size_of);
    let ready = size.is_some();
    let save = Button::new(t, "save cover", tr!("Save"), Look::Filled)
        .enabled(ready)
        .build();
    let save = if ready {
        save.on_press(App::save_cover)
    } else {
        save
    };
    let close = close(app, "cancel", tr!("Cancel"));
    if failed {
        let words = tr!("This picture cannot be read.");
        return dialog(t, "dialog", tr!("Cover"), said(app, words), vec![close])
            .modal(true, |app: &mut App| app.overlay = None);
    }
    // It is only loaded once it has a place, so it has one before anybody knows its shape.
    let (at, drawn) = size.map_or(([0.5; 2], [side; 2]), |size| {
        (cropping.at, cropping.drawn(size, side))
    });
    let seen = picture.map(|picture| {
        let ([across, down], [wide, high]) = (at, drawn);
        el().absolute(side * 0.5 - across * wide, side * 0.5 - down * high)
            .size(wide, high)
            .pixels_fit(picture.pixels(), SurfaceFit::Fill)
            .a11y_hidden()
    });
    let waiting = (!ready).then(|| col().w_full().h_full().center().child(loading(t)));
    let frame = el()
        .key("crop")
        .size(side, side)
        .clip_rounded(shape::MEDIUM)
        .fill(t.surface_container_highest)
        // The arrow keys are its own.
        .role("application")
        .label(tr!("The part that is the cover"))
        .focusable(true)
        .children(waiting)
        .children(seen)
        .on_key(|app: &mut App, key: &KeyEvent, _: &mut Tx| app.crop_key(key))
        .on_wheel(|app: &mut App, turned: WheelEvent, _: &mut Tx| {
            let steps = turned.ticks.unwrap_or(turned.dy / metrics::TARGET);
            app.cropped(|cropping, size| {
                cropping.set_zoom(cropping.zoom + steps * 0.1, size);
            });
            true
        })
        .on_drag(move |app: &mut App, drag: &mut Drag, _: &mut Tx| {
            app.cropped(|cropping, size| {
                let before = *cropping.held.get_or_insert(cropping.at);
                let [w, h] = cropping.drawn(size, side);
                let to = [before[0] - drag.dx / w, before[1] - drag.dy / h];
                let back = drag.phase == Phase::Up && drag.cancelled();
                cropping.go(if back { before } else { to }, size);
                if drag.phase == Phase::Up {
                    cropping.held = None;
                }
            });
        });
    let zoom = cropping.zoom;
    let slider = Slider::new(t, "crop zoom", tr!("Zoom"), width)
        .spoken(times(zoom))
        .build(&cropping.slider.place)
        .on_drag(move |app: &mut App, drag: &mut Drag, _: &mut Tx| {
            app.cropped(|cropping, size| {
                let zoom = cropping.slider.drag(drag, width, cropping.zoom);
                cropping.set_zoom(zoom, size);
            });
        })
        .on_step(|app: &mut App, steps, _: &mut Tx| {
            app.cropped(|cropping, size| {
                let zoom = cropping.slider.steps(cropping.zoom, steps);
                cropping.set_zoom(zoom, size);
            });
        })
        .on_step_limit(|app: &mut App, last, _: &mut Tx| {
            app.cropped(|cropping, size| {
                cropping.set_zoom(if last { MOST } else { 1.0 }, size);
            });
        })
        .on_set_value(|app: &mut App, share, _: &mut Tx| {
            #[expect(clippy::cast_possible_truncation, reason = "a share")]
            app.cropped(|cropping, size| {
                let zoom = cropping.slider.at(share as f32);
                cropping.set_zoom(zoom, size);
            });
        });
    let body = col()
        .w_full()
        .gap(space::S)
        .items_center()
        .child(sung_ui::ring(t, frame))
        .child(slider);
    dialog(t, "dialog", tr!("Cover"), body, vec![close, save])
        .modal(true, |app: &mut App| app.overlay = None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sung_model::CollectionKind;

    fn cropping() -> Cropping {
        let id = CollectionId {
            kind: CollectionKind::Playlist,
            id: "p".into(),
        };
        Cropping::new(id, "a.png".into())
    }

    /// The frame is always full, whatever the picture's shape and however hard it is pulled.
    #[test]
    fn the_part_never_leaves_the_picture() {
        for size in [[400.0, 400.0], [1600.0, 900.0], [300.0, 2000.0]] {
            for zoom in [1.0, 1.7, MOST] {
                for to in [[0.5, 0.5], [-9.0, 9.0], [9.0, -9.0], [0.2, 0.7]] {
                    let mut now = cropping();
                    now.set_zoom(zoom, size);
                    now.go(to, size);
                    let drawn = now.drawn(size, 300.0);
                    for (at, long) in now.at.iter().zip(drawn) {
                        let begins = 150.0 - at * long;
                        assert!(
                            begins < 0.01 && begins + long > 299.99,
                            "{now:?} of {size:?}"
                        );
                    }
                }
            }
        }
    }

    /// Going back out brings the part back into the picture.
    #[test]
    fn zooming_out_stays_inside() {
        let size = [1600.0, 900.0];
        let mut now = cropping();
        now.set_zoom(MOST, size);
        now.go([1.0, 1.0], size);
        let near = now.at;
        now.set_zoom(1.0, size);
        assert!(
            now.at[0] < near[0] && (now.at[1] - 0.5).abs() < 0.001,
            "{now:?}"
        );
    }
}
