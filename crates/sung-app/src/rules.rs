//! The form for a playlist that fills itself: what its songs have to be like.

use std::sync::Arc;

use rune::{El, TextEdit, Tx, col, row};
use sung_language::{mark, tr};
use sung_model::{CollectionId, Command, Edit, Rules, SmartOrder, Source, Unheard};
use sung_theme::{Theme, metrics, space, type_scale};
use sung_ui::{Button, Look, TextField, chip, dialog, paragraph, scrolls, switch};

use crate::App;
use crate::app::Overlay;
use crate::search::put;
use crate::tuning;

/// The most letters of a title.
pub(crate) const TITLE: usize = 120;

/// What was typed and chosen so far.
#[derive(Debug, Default)]
pub(crate) struct Ruling {
    /// `None` makes a new one.
    id: Option<CollectionId>,
    texts: [TextEdit; 12],
    source: Option<Source>,
    liked: bool,
    unheard: Unheard,
    any: bool,
    added: Option<u16>,
    stars: Option<u8>,
    order: SmartOrder,
}

/// The fields, in the order they are in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Text {
    Name,
    Title,
    Artist,
    Album,
    FromYear,
    ToYear,
    Shortest,
    Longest,
    Genre,
    PlaysLeast,
    PlaysMost,
    Most,
}

impl Text {
    fn name(self) -> &'static str {
        match self {
            Self::Name => mark!("Name"),
            Self::Title => mark!("Words in the title"),
            Self::Artist => mark!("Words in the artist"),
            Self::Album => mark!("Words in the album"),
            Self::FromYear => mark!("From year"),
            Self::ToYear => mark!("To year"),
            Self::Shortest => mark!("From minutes"),
            Self::Longest => mark!("To minutes"),
            Self::Genre => mark!("Words in the genre"),
            Self::PlaysLeast => mark!("Played at least"),
            Self::PlaysMost => mark!("Played at most"),
            Self::Most => mark!("At most so many songs"),
        }
    }
}

impl Ruling {
    /// The form with the rules of a playlist that is there, or for a new one.
    pub(crate) fn of(app: &App, id: Option<&CollectionId>) -> Self {
        let smart = app.now.library.smart.iter();
        let known = smart.clone().find(|smart| Some(&smart.id) == id);
        let mut form = Self {
            id: known.map(|smart| smart.id.clone()),
            ..Self::default()
        };
        if let Some(smart) = known {
            let rules = &smart.rules;
            let number = |number: Option<u16>| number.map(|number| number.to_string());
            let count = |number: Option<u32>| number.map(|number| number.to_string());
            let length = |seconds: Option<u32>| seconds.map(length);
            for (text, said) in [
                (Text::Name, Some(smart.title.to_string())),
                (Text::Title, Some(rules.title.to_string())),
                (Text::Artist, Some(rules.artist.to_string())),
                (Text::Album, Some(rules.album.to_string())),
                (Text::FromYear, number(rules.from_year)),
                (Text::ToYear, number(rules.to_year)),
                (Text::Shortest, length(rules.shortest)),
                (Text::Longest, length(rules.longest)),
                (Text::Genre, Some(rules.genre.to_string())),
                (Text::PlaysLeast, count(rules.plays_least)),
                (Text::PlaysMost, count(rules.plays_most)),
                (Text::Most, number(rules.most)),
            ] {
                put(form.edit(text), &said.unwrap_or_default(), false);
            }
            form.source = rules.source;
            form.liked = rules.liked;
            form.unheard = rules.unheard;
            form.any = rules.any;
            form.added = rules.added;
            form.stars = rules.stars;
            form.order = rules.order;
        }
        form
    }

    #[expect(clippy::indexing_slicing, reason = "there is one for each")]
    fn edit(&mut self, text: Text) -> &mut TextEdit {
        &mut self.texts[text as usize]
    }

    #[expect(clippy::indexing_slicing, reason = "there is one for each")]
    fn typed(&self, text: Text) -> &TextEdit {
        &self.texts[text as usize]
    }

    fn words(&self, text: Text) -> Arc<str> {
        self.typed(text).text.trim().into()
    }

    /// What was typed as rules, or the first field that nobody can make sense of and why.
    fn rules(&self) -> Result<Rules, (Text, &'static str)> {
        let year = |text| match self.typed(text).text.trim() {
            "" => Ok(None),
            typed => match typed.parse::<u16>() {
                Ok(year) if (1000..=9999).contains(&year) => Ok(Some(year)),
                _ => Err((text, tr!("Four digits, as in 1994"))),
            },
        };
        let long = |text| match self.typed(text).text.trim() {
            "" => Ok(None),
            typed => match seconds(typed) {
                Some(seconds) => Ok(Some(seconds)),
                None => Err((text, tr!("Minutes, as in 4 or 3:30"))),
            },
        };
        let count = |text| match self.typed(text).text.trim() {
            "" => Ok(None),
            typed => match typed.parse::<u16>() {
                Ok(count) => Ok(Some(count)),
                Err(_) => Err((text, tr!("A number up to 65,535"))),
            },
        };
        let rules = Rules {
            title: self.words(Text::Title),
            artist: self.words(Text::Artist),
            album: self.words(Text::Album),
            source: self.source,
            from_year: year(Text::FromYear)?,
            to_year: year(Text::ToYear)?,
            shortest: long(Text::Shortest)?,
            longest: long(Text::Longest)?,
            liked: self.liked,
            unheard: self.unheard,
            any: self.any,
            genre: self.words(Text::Genre),
            added: self.added,
            plays_least: count(Text::PlaysLeast)?.map(u32::from),
            plays_most: count(Text::PlaysMost)?.map(u32::from),
            stars: self.stars,
            most: count(Text::Most)?,
            order: self.order,
        };
        if rules.most == Some(0) {
            return Err((Text::Most, tr!("One at least")));
        }
        // Such a rule would be left out without a word.
        if matches!((rules.from_year, rules.to_year), (Some(from), Some(to)) if to < from) {
            return Err((Text::ToYear, tr!("Before the first year")));
        }
        if matches!((rules.shortest, rules.longest), (Some(least), Some(most)) if most < least) {
            return Err((Text::Longest, tr!("Less than the shortest")));
        }
        if matches!((rules.plays_least, rules.plays_most), (Some(least), Some(most)) if most < least)
        {
            return Err((Text::PlaysMost, tr!("Less than the least")));
        }
        Ok(rules)
    }
}

/// A length as it is typed: "4" minutes, or "3:30".
fn length(seconds: u32) -> String {
    match (seconds / 60, seconds % 60) {
        (minutes, 0) => minutes.to_string(),
        (minutes, seconds) => format!("{minutes}:{seconds:02}"),
    }
}

/// The seconds in "4", which are minutes, or in "3:30". At most a day.
fn seconds(typed: &str) -> Option<u32> {
    let (minutes, seconds) = typed.split_once(':').unwrap_or((typed, "0"));
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if !digits(minutes) || !digits(seconds) {
        return None;
    }
    let (minutes, seconds) = (minutes.parse::<u32>().ok()?, seconds.parse::<u32>().ok()?);
    (minutes <= 24 * 60 && seconds < 60).then_some(minutes * 60 + seconds)
}

/// The dialog.
pub(crate) fn dialog_of(app: &App, form: &Ruling) -> El {
    let t = &app.theme();
    let wrong = form.rules().err();
    let field = |text: Text, most: usize| {
        let field = TextField::new(
            t,
            format!("rule {text:?}"),
            tr(text.name()),
            form.typed(text),
        );
        let field = field.wired(move |input| {
            input
                .max_len(most)
                .on_edit_opt(move |app: &mut App| Some(app.ruling()?.edit(text)))
                .on_submit(|app: &mut App, _: &mut Tx| app.save_rules())
        });
        match wrong {
            // A year of two digits is no mistake while it is being typed (M
            // `/components/text-fields/guidelines`, "Error text": after the field is left).
            Some((which, why)) if which == text && form.typed(text).focused => field.help(why),
            Some((which, why)) if which == text => field.wrong(why),
            _ => field,
        }
    };
    let half = (tuning::room(app) - space::M) / 2.0;
    let pair = |left: Text, right: Text, most: usize| {
        let half = |text| col().w(half).child(field(text, most).build());
        row()
            .w_full()
            .gap(space::M)
            .child(half(left))
            .child(half(right))
    };
    let first = field(Text::Name, TITLE);
    let first = if form.id.is_none() {
        first.first()
    } else {
        first
    };
    let mut sources = vec![None, Some(Source::YouTube)];
    let others = app.sources().into_iter().chain(form.source);
    for source in others.map(Some) {
        if !sources.contains(&source) {
            sources.push(source);
        }
    }
    let sources = sources.into_iter().map(|source| {
        let (title, name) = match source {
            Some(source) => (app.source_title(source), app.source_name(source)),
            None => (mark!("Any").to_owned(), tr!("Any").to_owned()),
        };
        chip(
            t,
            &format!("rule source {title}"),
            &name,
            form.source == source,
        )
        .on_press(move |app: &mut App| {
            if let Some(form) = app.ruling() {
                form.source = source;
            }
        })
    });
    let all = [
        (false, mark!("All of these")),
        (true, mark!("Any of these")),
    ];
    let all = of(t, mark!("Songs have"), form.any, &all, |form, any| {
        form.any = any;
    });
    let unheard = [
        (Unheard::Any, mark!("Any")),
        (Unheard::Days(7), mark!("7 days")),
        (Unheard::Days(30), mark!("30 days")),
        (Unheard::Days(90), mark!("90 days")),
        (Unheard::Days(365), mark!("A year")),
        (Unheard::Never, mark!("Never heard")),
    ];
    let unheard = of(
        t,
        mark!("Not heard for"),
        form.unheard,
        &unheard,
        |form, unheard| {
            form.unheard = unheard;
        },
    );
    let added = [
        (None, mark!("Any time")),
        (Some(7), mark!("7 days")),
        (Some(30), mark!("30 days")),
        (Some(90), mark!("90 days")),
        (Some(365), mark!("A year")),
    ];
    let added = of(
        t,
        mark!("Added in the last"),
        form.added,
        &added,
        |form, added| {
            form.added = added;
        },
    );
    let stars = [
        (None, mark!("Any")),
        (Some(1), mark!("1 star")),
        (Some(2), mark!("2 stars")),
        (Some(3), mark!("3 stars")),
        (Some(4), mark!("4 stars")),
        (Some(5), mark!("5 stars")),
    ];
    // Where nobody gives any there is nothing to ask for.
    let gives = app.now.settings.desk.stars || app.gives_stars() || form.stars.is_some();
    let stars = gives.then(|| {
        of(t, mark!("At least"), form.stars, &stars, |form, stars| {
            form.stars = stars;
        })
    });
    let order = [
        (SmartOrder::Title, mark!("Title")),
        (SmartOrder::Added, mark!("Added last")),
        (SmartOrder::MostPlayed, mark!("Played most")),
        (SmartOrder::LastHeard, mark!("Heard last")),
        (SmartOrder::LongestUnheard, mark!("Not heard for longest")),
        (SmartOrder::Newest, mark!("Newest")),
        (SmartOrder::Stars, mark!("Most stars")),
        (SmartOrder::Chance, mark!("By chance, new each day")),
    ];
    let order: Vec<_> = order
        .into_iter()
        .filter(|(order, _)| *order != SmartOrder::Stars || gives || form.order == *order)
        .collect();
    let order = of(
        t,
        mark!("In this order"),
        form.order,
        &order,
        |form, order| {
            form.order = order;
        },
    );
    let liked = form.liked;
    let liked = tuning::in_dialog(
        app,
        switch(t, "rule liked", tr!("Only liked songs"), None, liked).on_press(
            move |app: &mut App| {
                if let Some(form) = app.ruling() {
                    form.liked = !liked;
                }
            },
        ),
    );
    let most = (app.layout.get().height - metrics::DIALOG_REST).max(metrics::DIALOG_REST);
    let fields = col()
        .w_full()
        .px(space::XL)
        .gap(space::L)
        .child(first.build())
        .child(all)
        .child(field(Text::Title, TITLE).build())
        .child(field(Text::Artist, TITLE).build())
        .child(field(Text::Album, TITLE).build())
        .child(field(Text::Genre, TITLE).build())
        .child(choices(t, tr!("Source"), sources.collect()))
        .child(pair(Text::FromYear, Text::ToYear, 4))
        .child(pair(Text::Shortest, Text::Longest, 6))
        .child(added)
        .child(unheard)
        .child(pair(Text::PlaysLeast, Text::PlaysMost, 5))
        .children(stars)
        .child(liked)
        .child(field(Text::Most, 5).build())
        .child(order);
    let body = col()
        .w(tuning::room(app) + 2.0 * space::XL)
        .mx(-space::XL)
        .max_h(most)
        .shrink()
        .child(fields);
    let (title, done) = if form.id.is_some() {
        (tr!("Edit rules"), tr!("Save"))
    } else {
        (tr!("New smart playlist"), tr!("Create"))
    };
    let ready = wrong.is_none() && !form.words(Text::Name).is_empty();
    let save = Button::new(t, "save rules", done, Look::Filled)
        .enabled(ready)
        .build();
    let save = if ready {
        save.on_press(App::save_rules)
    } else {
        save
    };
    let cancel = Button::new(t, "cancel", tr!("Cancel"), Look::Text)
        .build()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(t, "dialog", title, scrolls(body), vec![cancel, save])
        .modal(true, |app: &mut App| app.overlay = None)
}

/// One of a few choices for a part of the form. All names are the English ones, for the keys.
fn of<T: Copy + PartialEq + 'static>(
    t: &Theme,
    title: &str,
    now: T,
    all: &[(T, &str)],
    set: fn(&mut Ruling, T),
) -> El {
    let chips = all.iter().map(|(value, name)| {
        let value = *value;
        chip(t, &format!("rule {title} {name}"), tr(name), now == value).on_press(
            move |app: &mut App| {
                if let Some(form) = app.ruling() {
                    set(form, value);
                }
            },
        )
    });
    choices(t, tr(title), chips.collect())
}

/// A few choices as chips under their name, on as many lines as they need.
fn choices(t: &Theme, title: &str, chips: Vec<El>) -> El {
    col()
        .w_full()
        .child(paragraph(title, type_scale::BODY_LARGE, t.on_surface))
        .child(
            row()
                .w_full()
                .flex_wrap()
                .gap(space::S)
                .role("radiogroup")
                .label(title.to_owned())
                .focus_group()
                .children(chips),
        )
}

impl App {
    /// Opens the form for a playlist's rules, or for a new one.
    pub(crate) fn ask_rules(&mut self, id: Option<&CollectionId>) {
        self.overlay = Some(Overlay::Rules(Box::new(Ruling::of(self, id))));
    }

    fn ruling(&mut self) -> Option<&mut Ruling> {
        match &mut self.overlay {
            Some(Overlay::Rules(form)) => Some(form),
            _ => None,
        }
    }

    /// Keeps the rules. What cannot be made sense of leaves the form open.
    fn save_rules(&mut self) {
        let Some(form) = self.ruling() else {
            return;
        };
        let (title, id) = (form.words(Text::Name), form.id.clone());
        let Some(rules) = form.rules().ok().filter(|_| !title.is_empty()) else {
            return;
        };
        self.overlay = None;
        self.send(Command::Edit(Edit::SaveSmart { id, title, rules }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_is_typed_as_it_is_shown() {
        for all in 0..=3_600 {
            assert_eq!(seconds(&length(all)), Some(all));
        }
        for wrong in [
            "", ":", "3:", ":30", "3:60", "-1", "4 min", "99999", "1:2:3", "٣",
        ] {
            assert_eq!(seconds(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn what_makes_no_sense_is_said_where_it_was_typed() {
        let typed = |pairs: &[(Text, &str)]| {
            let mut form = Ruling::default();
            for (text, words) in pairs {
                put(form.edit(*text), words, false);
            }
            form.rules().map_err(|(text, _)| text)
        };
        assert_eq!(typed(&[]), Ok(Rules::default()));
        assert_eq!(typed(&[(Text::FromYear, "94")]), Err(Text::FromYear));
        assert_eq!(typed(&[(Text::ToYear, "soon")]), Err(Text::ToYear));
        assert_eq!(typed(&[(Text::Longest, "3:75")]), Err(Text::Longest));
        let years = [(Text::FromYear, "1999"), (Text::ToYear, "1990")];
        assert_eq!(typed(&years), Err(Text::ToYear));
        let lengths = [(Text::Shortest, "4"), (Text::Longest, "3:59")];
        assert_eq!(typed(&lengths), Err(Text::Longest));
        let plays = [(Text::PlaysLeast, "9"), (Text::PlaysMost, "3")];
        assert_eq!(typed(&plays), Err(Text::PlaysMost));
        assert_eq!(typed(&[(Text::PlaysLeast, "many")]), Err(Text::PlaysLeast));
        assert_eq!(typed(&[(Text::Most, "0")]), Err(Text::Most));
        let rules = typed(&[(Text::Title, " rain "), (Text::Shortest, "4")]).unwrap();
        assert_eq!((&*rules.title, rules.shortest), ("rain", Some(240)));
    }
}
