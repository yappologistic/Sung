//! Which output the system uses, and when it is pulled out.
//!
//! `PipeWire` calls an output a sink. A sink belongs to a card, and a card with a jack says as
//! its route where the sound leaves it: the loudspeaker or the headphones. A headset that is
//! switched off is a sink that goes. Headphones pulled out of a jack are a route that changes,
//! and the sink stays.
//!
//! This only keeps what it was told. [`watch`](crate::watch) does the listening.

use std::collections::HashMap;

/// Names of routes that end at somebody's ears, as `PipeWire` and ALSA write them:
/// `analog-output-headphones`, `[Out] Headphones`, `headset-output`.
const EARS: [&str; 2] = ["headphone", "headset"];

/// An output that can no longer be heard where it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pulled {
    /// The name of the sink.
    pub(crate) sink: String,
    /// The system had chosen it.
    pub(crate) system: bool,
}

/// Where sound goes: which output the system chose, and which are at somebody's ears.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Ends {
    pub(crate) system: Option<String>,
    /// In the order of their names.
    pub(crate) ears: Vec<String>,
}

#[derive(Debug)]
struct Sink {
    name: String,
    /// The number of its card, if it has one, and the part of it.
    card: Option<u32>,
    part: Option<i32>,
}

/// The sinks, the cards and the system's choice. As large as the computer has outputs.
#[derive(Debug, Default)]
pub(crate) struct Plugs {
    sinks: HashMap<u32, Sink>,
    system: Option<String>,
    /// For each card and each of its parts, the route in use.
    routes: HashMap<(u32, i32), String>,
}

impl Plugs {
    pub(crate) fn sink_came(&mut self, id: u32, name: &str, card: Option<u32>, part: Option<i32>) {
        let name = name.to_owned();
        self.sinks.insert(id, Sink { name, card, part });
    }

    /// Where sound goes now.
    pub(crate) fn ends(&self) -> Ends {
        let at_ears = |sink: &&Sink| {
            let mut routes = self.routes.iter();
            routes.any(|((card, part), route)| {
                sink.card == Some(*card)
                    && sink.part.is_none_or(|own| own == *part)
                    && at_ears(route)
            })
        };
        let ears = self.sinks.values().filter(at_ears);
        let mut ears: Vec<_> = ears.map(|sink| sink.name.clone()).collect();
        ears.sort();
        Ends {
            system: self.system.clone(),
            ears,
        }
    }

    /// Something went. `None` if it was no sink.
    pub(crate) fn gone(&mut self, id: u32) -> Option<Pulled> {
        self.routes.retain(|(card, _), _| *card != id);
        let sink = self.sinks.remove(&id)?;
        Some(self.pulled(sink.name))
    }

    /// The system chose another output, or none.
    pub(crate) fn system_uses(&mut self, name: Option<String>) {
        self.system = name;
    }

    /// The sound of a part of a card leaves it here now. Returns the sinks that were heard in
    /// headphones until then.
    pub(crate) fn routed(&mut self, card: u32, part: i32, route: &str) -> Vec<Pulled> {
        let before = self.routes.insert((card, part), route.to_owned());
        if !before.is_some_and(|before| before != route && at_ears(&before)) || at_ears(route) {
            return Vec::new();
        }
        let sinks = self.sinks.values();
        let of_card = sinks.filter(|sink| sink.card == Some(card));
        of_card.map(|sink| self.pulled(sink.name.clone())).collect()
    }

    fn pulled(&self, sink: String) -> Pulled {
        let system = self.system.as_ref() == Some(&sink);
        Pulled { sink, system }
    }
}

/// Whether a route with this name ends there.
fn at_ears(route: &str) -> bool {
    let route = route.to_lowercase();
    EARS.iter().any(|name| route.contains(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: u32 = 45;

    fn laptop() -> Plugs {
        let mut plugs = Plugs::default();
        plugs.sink_came(52, "built-in", Some(CARD), Some(3));
        plugs.sink_came(71, "headset", Some(64), None);
        plugs.system_uses(Some("built-in".to_owned()));
        assert_eq!(plugs.routed(CARD, 3, "analog-output-speaker"), []);
        plugs
    }

    fn pulled(sink: &str, system: bool) -> Pulled {
        Pulled {
            sink: sink.to_owned(),
            system,
        }
    }

    #[test]
    fn headphones_are_pulled_out_and_nothing_else_is() {
        let mut plugs = laptop();
        // Plugging in is not pulling out, and neither is hearing the same thing twice, which
        // happens whenever the volume changes.
        for _ in 0..2 {
            assert_eq!(plugs.routed(CARD, 3, "analog-output-headphones"), []);
        }
        // The microphone's side of the card, and another card.
        assert_eq!(plugs.routed(CARD, 4, "analog-output-speaker"), []);
        assert_eq!(plugs.routed(64, 3, "analog-output-speaker"), []);
        assert_eq!(
            plugs.routed(CARD, 3, "analog-output-speaker"),
            [pulled("built-in", true)]
        );
        assert_eq!(plugs.routed(CARD, 3, "analog-output-speaker"), []);
    }

    #[test]
    fn a_sink_that_goes_is_pulled_and_other_things_are_not() {
        let mut plugs = laptop();
        assert_eq!(plugs.gone(99), None);
        assert_eq!(plugs.gone(71), Some(pulled("headset", false)));
        assert_eq!(plugs.gone(71), None);
        plugs.sink_came(80, "headset", Some(64), None);
        plugs.system_uses(Some("headset".to_owned()));
        assert_eq!(plugs.gone(80), Some(pulled("headset", true)));
        // Its card went, so what it said before counts no more when the number is used again.
        plugs.routed(CARD, 3, "[Out] Headphones");
        plugs.gone(CARD);
        assert_eq!(plugs.routed(CARD, 3, "[Out] Speaker"), []);
    }

    #[test]
    fn headphones_are_known_where_they_are() {
        let mut plugs = laptop();
        let ends = |plugs: &Plugs| (plugs.ends().system.unwrap_or_default(), plugs.ends().ears);
        assert_eq!(ends(&plugs), ("built-in".into(), vec![]));
        // Another part of the same card, such as the screen's loudspeakers.
        plugs.sink_came(53, "screen", Some(CARD), Some(7));
        plugs.routed(CARD, 3, "analog-output-headphones");
        assert_eq!(ends(&plugs), ("built-in".into(), vec!["built-in".into()]));
        plugs.routed(64, 1, "headset-output");
        plugs.system_uses(Some("headset".to_owned()));
        let both = vec!["built-in".into(), "headset".into()];
        assert_eq!(ends(&plugs), ("headset".into(), both));
        plugs.routed(CARD, 3, "analog-output-speaker");
        plugs.gone(71);
        assert_eq!(ends(&plugs), ("headset".into(), vec![]));
    }
}
