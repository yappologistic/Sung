//! How close rows stand, and whether a page of groups shows covers or rows.

use std::sync::Arc;

use rune::El;
use sung_language::tr;
use sung_model::{Collection, Command, Layout, Setting};
use sung_theme::metrics;
use sung_ui::{Item, Row, Rows, rows};

use crate::App;
use crate::overlays::Act;
use crate::pages::group_row;
use crate::parts::{COVER_OF, cover, grid, id_key, mark};
use crate::words;

/// The height of a row, and the side of the cover in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Size {
    pub high: f32,
    pub cover: f32,
}

impl App {
    /// A row with a second line under its title.
    pub(crate) fn tall_row(&self) -> Size {
        if self.now.settings.compact {
            Size {
                high: metrics::ROW_DENSE,
                cover: metrics::ROW_DENSE_COVER,
            }
        } else {
            Size {
                high: metrics::ROW,
                cover: metrics::ROW_COVER,
            }
        }
    }

    /// A row of one line.
    pub(crate) fn flat_row(&self) -> Size {
        if self.now.settings.compact {
            Size {
                high: metrics::ROW_COMPACT,
                cover: metrics::ROW_COMPACT_COVER,
            }
        } else {
            Size {
                high: metrics::ROW_DENSE,
                cover: metrics::ROW_DENSE_COVER,
            }
        }
    }

    /// Whether the page with this name shows covers, which it does by itself.
    pub(crate) fn has_covers(&self, name: &str) -> bool {
        self.now.settings.layout(name).grid.unwrap_or(true)
    }

    /// The line in a page's menu that turns covers into rows, or rows into covers.
    pub(crate) fn layout_line(&self, name: &str) -> (Item, Act) {
        let covers = self.has_covers(name);
        let to = Layout {
            // What a page is by itself needs no place among those that are remembered.
            grid: covers.then_some(false),
            ..self.now.settings.layout(name)
        };
        let act = Act::Send(Command::Set(Setting::Layout(name.into(), to)));
        let (glyph, words) = if covers {
            (&sung_assets::ROWS, tr!("Show as list"))
        } else {
            (&sung_assets::GRID, tr!("Show as covers"))
        };
        (Item::new("menu layout", glyph, words), act)
    }
}

/// Groups as covers or as rows, as the person wants the page with this name.
pub(crate) fn groups(
    app: &App,
    name: &str,
    scope: &str,
    label: &str,
    groups: &Arc<[Collection]>,
    width: f32,
) -> El {
    if app.has_covers(name) {
        return grid(app, scope, label, groups, width);
    }
    app.shelves.stand(app.nav.number(), scope, groups, None);
    let margin = app.layout.get().class.margin();
    let (items, keys, names) = (Arc::clone(groups), Arc::clone(groups), Arc::clone(groups));
    let (scope, key_scope) = (scope.to_owned(), scope.to_owned());
    let version = mark(groups.iter().map(|group| &group.id));
    rows(
        &format!("{scope} rows"),
        label,
        Rows {
            count: groups.len(),
            height: app.tall_row().high,
            version,
            key: move |_: &App, i: usize| {
                keys.get(i).map_or_else(
                    || i.to_string(),
                    |group| format!("{key_scope} {}", id_key(&group.id)),
                )
            },
            build: move |app: &App, i: usize| {
                let Some(group) = items.get(i) else {
                    return rune::el();
                };
                let size = app.tall_row();
                let t = &app.theme();
                let key = format!("{scope} {}", id_key(&group.id));
                let row = Row::new(t, &*key, words::title(group))
                    .detail(words::detail(group))
                    .height(size.high)
                    .leading(cover(app, group.art.as_ref(), size.cover).key(COVER_OF))
                    .margin(margin);
                group_row(row, &key, group)
            },
            label: move |_: &App, i: usize| {
                names
                    .get(i)
                    .map_or_else(String::new, |group| words::title(group).to_owned())
            },
        },
    )
}
