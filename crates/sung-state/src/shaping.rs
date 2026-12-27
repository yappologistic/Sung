//! From what a person chose about the sound to what the mixer does.

use std::sync::Arc;

use sung_audio::Route;
use sung_model::{Crossfeed, Device, Fitted, Loudness, Outlet, Room, Settings};

/// What headphones in a jack add to the name of the output, whose loudspeakers have the same one.
const EARS: &str = "#headphones";

/// What the mixer is to do.
pub(crate) fn shape(settings: &Settings, fitted: Fitted) -> sung_audio::Shape {
    let sound = &settings.sound;
    let share = |percent: u8| f32::from(percent) / 100.0;
    sung_audio::Shape {
        tone: fitted.tone.map(|band| f32::from(band) / 2.0),
        room: match sound.room {
            Room::None => sung_audio::Room::None,
            Room::Hall => sung_audio::Room::Hall,
            Room::Wide => sung_audio::Room::Wide,
            Room::NextDoor => sung_audio::Room::NextDoor,
            Room::Radio => sung_audio::Room::Radio,
        },
        depth: share(sound.room_depth),
        crossfeed: match fitted.crossfeed {
            Crossfeed::Off => sung_audio::Crossfeed::Off,
            Crossfeed::Light => sung_audio::Crossfeed::Light,
            Crossfeed::Wide => sung_audio::Crossfeed::Wide,
        },
        singer: if sound.singer {
            share(sound.singer_depth)
        } else {
            0.0
        },
        // Only there songs are raised further than their peaks allow.
        limit: settings.even_loudness && sound.loudness == Loudness::Loud,
    }
}

/// The output in use: the chosen one while it is there, else the system's.
pub(crate) fn outlet(chosen: Option<&str>, devices: &[Device], route: &Route) -> Outlet {
    let named = |id: &str| devices.iter().find(|device| *device.id == *id);
    let chosen = chosen.and_then(named);
    let device = chosen.or_else(|| named(route.system.as_deref()?));
    let Some(device) = device else {
        return Outlet {
            key: Arc::default(),
            name: Arc::default(),
            ears: false,
        };
    };
    let ears = route.ears.contains(&device.id);
    Outlet {
        key: if ears {
            format!("{}{EARS}", device.id).into()
        } else {
            Arc::clone(&device.id)
        },
        name: Arc::clone(&device.name),
        ears,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_chosen_is_nothing_done() {
        let settings = Settings::default();
        assert!(shape(&settings, Fitted::default()).is_none());
        // Off, whatever its strength is.
        let mut settings = Settings::default();
        settings.sound.singer_depth = 100;
        settings.sound.loudness = Loudness::Loud;
        settings.even_loudness = false;
        assert!(shape(&settings, Fitted::default()).is_none());
        settings.even_loudness = true;
        assert!(shape(&settings, Fitted::default()).limit);
    }

    #[test]
    fn the_output_in_use_is_the_chosen_one_while_it_is_there() {
        let device = |id: &str| Device {
            id: id.into(),
            name: id.to_uppercase().into(),
        };
        let devices = [device("desk"), device("headset")];
        let route = Route {
            system: Some("desk".into()),
            ears: vec!["headset".into()],
        };
        let key = |chosen: Option<&str>, devices: &[Device]| {
            let outlet = outlet(chosen, devices, &route);
            (outlet.key.to_string(), outlet.ears)
        };
        assert_eq!(key(None, &devices), ("desk".into(), false));
        assert_eq!(
            key(Some("headset"), &devices),
            ("headset#headphones".into(), true)
        );
        assert_eq!(key(Some("headset"), &devices[..1]), ("desk".into(), false));
        assert_eq!(key(Some("headset"), &[]), (String::new(), false));
    }
}
