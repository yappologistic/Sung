//! What happened between two looks at the outputs.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{Change, Route};

/// How long after the system chose another output the one before still counts as its choice. When
/// that goes away, the system may say so before or after it chooses.
const RECENT: Duration = Duration::from_secs(2);

/// An output at one look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Seen {
    pub(super) id: Arc<str>,
    pub(super) name: Arc<str>,
    pub(super) is_ears: bool,
    pub(super) is_chosen: bool,
}

/// Remembers the last look.
#[derive(Debug, Default)]
pub(super) struct Sight {
    /// `None` before the first.
    last: Option<Vec<Seen>>,
    /// The choice before this one, and when that ended.
    before: Option<(Arc<str>, Instant)>,
    /// What was last told.
    route: Route,
}

impl Sight {
    /// Compares, and returns what is to be told, in this order: the outputs that cannot be heard
    /// any more where they were, that there are others, and where sound goes now.
    pub(super) fn look(&mut self, seen: Vec<Seen>, now: Instant) -> Vec<Change> {
        let chosen = |seen: &[Seen]| {
            let mut all = seen.iter();
            all.find(|output| output.is_chosen)
                .map(|output| Arc::clone(&output.id))
        };
        let system = chosen(&seen);
        let mut changes = Vec::new();
        if let Some(last) = &self.last {
            let was = chosen(last);
            if was != system {
                self.before = was.map(|was| (was, now));
            }
            let recent = |id: &Arc<str>| {
                let before = self.before.as_ref();
                before.is_some_and(|(was, then)| was == id && now.duration_since(*then) < RECENT)
            };
            for output in last {
                let is = seen.iter().find(|other| other.id == output.id);
                if is.is_none_or(|is| output.is_ears && !is.is_ears) {
                    changes.push(Change::Pulled {
                        system: output.is_chosen || recent(&output.id),
                        id: Arc::clone(&output.id),
                    });
                }
            }
            let names = |seen: &[Seen]| -> Vec<_> {
                let names = seen.iter().map(|output| (&output.id, &output.name));
                names
                    .map(|(id, name)| (Arc::clone(id), Arc::clone(name)))
                    .collect()
            };
            if names(last) != names(&seen) {
                changes.push(Change::Outputs);
            }
        }
        let ears = seen.iter().filter(|output| output.is_ears);
        let mut ears: Vec<_> = ears.map(|output| Arc::clone(&output.id)).collect();
        ears.sort();
        let route = Route { system, ears };
        if route != self.route {
            self.route = route.clone();
            changes.push(Change::Route(route));
        }
        self.last = Some(seen);
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Outputs by their names. `*` is the system's choice and `~` is at somebody's ears.
    fn seen(outputs: &str) -> Vec<Seen> {
        let one = |word: &str| {
            let id: Arc<str> = word.trim_end_matches(['*', '~']).into();
            Seen {
                name: Arc::clone(&id),
                id,
                is_ears: word.contains('~'),
                is_chosen: word.contains('*'),
            }
        };
        outputs.split_whitespace().map(one).collect()
    }

    /// What is told, in words, for looks that follow each other after so many milliseconds.
    fn told(looks: &[(u64, &str)]) -> Vec<Vec<String>> {
        let mut sight = Sight::default();
        let mut now = Instant::now();
        let mut look = |&(after, outputs): &(u64, &str)| {
            now += Duration::from_millis(after);
            let changes = sight.look(seen(outputs), now);
            let word = |change| match change {
                Change::Outputs => "outputs".to_owned(),
                Change::Pulled { id, system: true } => format!("pulled {id} of the system"),
                Change::Pulled { id, system: false } => format!("pulled {id}"),
                Change::Route(Route { system, ears }) => {
                    format!("to {} ears {}", system.unwrap_or_default(), ears.join(" "))
                }
            };
            changes.into_iter().map(word).collect()
        };
        looks.iter().map(&mut look).collect()
    }

    #[test]
    fn what_is_there_at_first_is_no_news() {
        assert_eq!(
            told(&[(0, "speaker* headset~"), (5, "speaker* headset~"), (5, "")]),
            [
                vec!["to speaker ears headset"],
                vec![],
                vec![
                    "pulled speaker of the system",
                    "pulled headset",
                    "outputs",
                    "to  ears "
                ],
            ]
        );
        assert_eq!(told(&[(0, "")]), [Vec::<String>::new()]);
    }

    #[test]
    fn headphones_that_go_are_pulled_whenever_the_system_chooses_another() {
        let gone = "pulled headset of the system";
        for looks in [
            // Both at once, the choice first, and the choice last.
            &[(0, "speaker headset~*"), (9, "speaker*")][..],
            &[
                (0, "speaker headset~*"),
                (9, "speaker* headset~"),
                (90, "speaker*"),
            ],
            &[(0, "speaker headset~*"), (9, "speaker"), (90, "speaker*")],
        ] {
            let told = told(looks).concat();
            assert_eq!(
                told.iter().filter(|word| *word == gone).count(),
                1,
                "{told:?}"
            );
            assert_eq!(told.last().map(String::as_str), Some("to speaker ears "));
        }
        // It was not used any more for a while.
        let later = [
            (0, "speaker headset~*"),
            (9, "speaker* headset~"),
            (3000, "speaker*"),
        ];
        assert_eq!(
            told(&later)[2],
            ["pulled headset", "outputs", "to speaker ears "]
        );
    }

    #[test]
    fn headphones_are_pulled_out_of_an_output_that_stays() {
        assert_eq!(
            told(&[(0, "built-in*"), (9, "built-in~*"), (9, "built-in*")]),
            [
                vec!["to built-in ears "],
                vec!["to built-in ears built-in"],
                vec!["pulled built-in of the system", "to built-in ears "],
            ]
        );
    }

    #[test]
    fn a_new_output_is_not_a_pulled_one() {
        assert_eq!(
            told(&[(0, "speaker*"), (9, "speaker headset~*")])[1],
            ["outputs", "to headset ears headset"]
        );
    }
}
