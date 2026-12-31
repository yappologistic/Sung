//! The window: the rail, the panes, and what floats over them.

use rune::{Color, Cx, El, HelpLook, Tx, col, el, row};
use rusty_glass::{Edge, Env, scroll_edge};
use sung_assets::{MENU, MENU_OPEN, SETTINGS};
use sung_language::{mark, tr};
use sung_theme::{Theme, metrics, motion, shape, space, type_scale};
use sung_ui::{IconButton, rail_item, rail_marker, weighed};

use crate::App;
use crate::app::Side;
use crate::flying::arrives;
use crate::layout::{Layout, Span};
use crate::moving::Panes;
use crate::nav::{Destination, Page};
use crate::player::{self, glyph};
use crate::wishes::Wishes;
use crate::{inside, lyrics, overlays, pages, playing, queue, tops, widening};

/// The background of the now playing page is made from a cover this large: it is loaded for the
/// player bar anyway.
const SAMPLE: f32 = metrics::PLAYER_COVER;

/// Chooses the colours and the glass for the song and the desktop as they are, for whatever window
/// is about to be drawn. Returns whether light and dark changed places.
pub(crate) fn dress(app: &App, cx: &mut Cx<App>) -> bool {
    let settings = &app.now.settings;
    if settings.reduce_motion {
        cx.reduced_motion(true);
    }
    let dark = app.dark(cx.system_dark());
    app.look_at_stage(cx);
    app.look_at_sweep(cx);
    app.see_window(cx.is_full_screen());
    // Whoever draws a seek bar says so again.
    app.swelling.seen.set(false);
    let wishes = Wishes::of(cx);
    app.wishes.set(wishes);
    app.see_accent(cx.accent());
    let contrast = settings.high_contrast || wishes.more_contrast;
    let theme = Theme::neutral(dark, contrast);
    // The now playing page may be dark in a light window.
    let page = Theme::neutral(true, contrast);
    let track = app.now.player.track.as_ref();
    let art = track.and_then(|track| track.art.as_ref());
    let image = art.map(|art| app.covers.song(&art.0, SAMPLE, app.scale.get()));
    let mut background = app.background.borrow_mut();
    background.follow(art.map(|art| &*art.0), image.as_deref(), dark);
    background.settle(app.travels());
    // What stands on the cover is told from the cover, whatever the rest of the window is.
    let mut on_cover = Theme::neutral(background.under_transport().unwrap_or(dark), contrast);
    let seed = background.seed();
    let [mut theme, page] = [theme, page].map(|one| crate::colour::wear(app, &one, seed));
    if let Some((seed, _)) = crate::colour::source(app, seed, on_cover.dark) {
        on_cover = on_cover.with_cover(seed);
    }
    if let Some(seed) = crate::colour::of_page(app, seed, on_cover.dark) {
        on_cover = on_cover.with_tint(seed);
    }
    drop(background);
    // The page is that of one cover, and all glass on it has the colour that play has there.
    let mut page = if app.is_page_dark() { page } else { theme };
    if let Some(seed) = crate::colour::of_page(app, seed, page.dark) {
        page = page.with_tint(seed);
    }
    for one in [&mut theme, &mut page, &mut on_cover] {
        one.shows_focus = settings.stage.focus_ring;
    }
    sung_ui::set_bolder(settings.stage.bold_text);
    app.on_cover.set(on_cover);
    let before = app.theme.replace(theme);
    app.scenery.dress.set(app.full.is_some().then_some(page));
    app.glass.set_env(Env {
        strength: app.strength(),
        increased_contrast: contrast,
        ..Env::of(cx, theme.on_surface)
    });
    cx.foreground(theme.on_surface);
    // Return presses the focused button, as Space does; Rune leaves that to the application.
    cx.press_on_return();
    // A press with the pointer leaves the keyboard where it was, so Space still plays and
    // pauses after a click and does not press the clicked button again.
    // Who always wants to see where the keyboard is has it at what was clicked.
    if !theme.shows_focus {
        cx.keyboard_focus_only();
    }
    cx.help_look(help(&theme));
    before.dark != dark
}

/// Draws the window.
pub(crate) fn view(app: &App, cx: &mut Cx<App>) -> El {
    let (width, height) = app.size_window(cx);
    let turned = dress(app, cx);
    let layout = app.lay_out(width, height);
    app.layout.set(layout);
    app.panes.set(app.panes_between(&app.drawn, &layout));
    let behind = app.behind();
    let resized = app.panes.get() == Panes::Resized;
    let gone = app.full.is_some() || app.is_new();
    let panes = el()
        .w_full()
        .h_full()
        .children((!layout.compact()).then(|| rail(app, &layout)))
        .child(main_ground(app, &layout))
        .child(tops::over(app))
        .children(layout.list.map(|span| {
            pane(app, &layout, span, pages::list_pane(app))
                .key("list")
                .role("complementary")
                .label(tr!("Playlists"))
                // With the page it stands beside.
                .transition(motion::page())
        }))
        .child(main(app, &layout))
        .children(layout.side.zip(app.side).map(|(span, side)| {
            let (name, content) = match side {
                Side::Lyrics => (mark!("Lyrics"), lyrics::pane(app)),
                Side::Queue => (mark!("Queue"), queue::pane(app)),
            };
            // One in place of the other when the pane is open already. When it opens it brings
            // what it shows with it.
            let shown = el()
                .key(format!("side {name}"))
                .absolute(0.0, 0.0)
                .w_full()
                .h_full();
            let content = app
                .lively(shown)
                .transition(motion::through())
                .child(app.steady(el().w_full().h_full()).child(content));
            // The handle goes with it, and lies half over the pane before it. What holds both is no
            // wider than the pane, because it comes in by its own width, and the pane before it
            // makes room for the pane alone.
            let before = f32::midpoint(metrics::PANE_HANDLE_TARGET, metrics::PANE_GAP);
            let place = Span { x: 0.0, ..span };
            let side_pane = pane(app, &layout, place, content)
                .key("side")
                .role("complementary")
                .label(tr(name));
            let both = el()
                .key("side place")
                .absolute(span.x, 0.0)
                .size(span.width, layout.height)
                .frame_motion(app.pane_motion())
                .children(widening::handle(app, &layout, side).map(|handle| {
                    let high = layout.height - 2.0 * layout.gutter;
                    // From a line on the edge, which has no width that it could stand out of.
                    let edge = el().absolute(0.0, layout.gutter).size(0.0, high);
                    let handle = handle.absolute(-before, 0.0).h(high);
                    edge.paint_order(1).child(handle)
                }))
                .child(side_pane);
            motion::slide(both, rune::Edge::Trailing, app.still())
        }));
    // The page over the panes takes the keyboard with it.
    let panes = if gone {
        panes.inert().a11y_hidden()
    } else {
        panes
    };
    let window = el()
        .w_full()
        .h_full()
        .fill(app.canvas())
        // Always there, so that what comes after it stays what it is.
        .child(behind)
        .child(panes)
        .child(app.on_page(|| playing::room(app)))
        .children(
            app.on_page(|| player::floating(app, playing::wants_bar(app) && !app.is_new()))
                // Glass is never faded: while it is, it cannot see what is behind it. The now
                // playing page slides over the bar's place anyway.
                .map(|el| {
                    el.mount_whole()
                        .transition_motion(rune::Anim::INSTANT, rune::Anim::INSTANT)
                }),
        )
        .children(app.on_page(|| crate::stage::told(app)))
        .children(crate::stage::veil(app))
        .children(crate::welcome::page(app))
        .children(app.on_page(|| inside::draw(app, cx)))
        .children(app.on_page(|| overlays::overlay(app, cx)))
        .children(crate::flying::layer(app, cx))
        .children(app.guarded())
        .children(app.returned())
        .children(app.sample())
        // What says nothing else of itself changes its colours and its opacity on this.
        .motion(motion::DEFAULT_EFFECTS);
    let falls = app.now.settings.stage.season != sung_model::Season::Off;
    let window = if falls || app.fills() {
        window.on_pointer_move_local(|app: &mut App, at: rune::PointerEvent, tx: &mut Tx| {
            app.stir([at.window_x, at.window_y], tx.clock());
            app.follow_pointer(&at, tx);
        })
    } else {
        window
    };
    let window = crate::stage::listens(app, window);
    let window = if resized {
        // The bar may have more to hold now, but nothing in it moves there.
        window.instant_changes()
    } else {
        window
    };
    if turned {
        // Light and dark change in one frame, and the glass with them: its ink has.
        app.glass.settle();
    }
    window
}

/// Tooltips (T `PlainTooltipTokens`): inverse, small corners, `bodySmall`.
fn help(t: &Theme) -> HelpLook {
    let mut look = HelpLook::system(t.dark);
    look.fill = t.inverse_surface;
    look.ink = t.inverse_on_surface;
    look.ring = None;
    look.radius = shape::EXTRA_SMALL;
    look.font = weighed(type_scale::BODY_SMALL);
    look.padding = [space::S, space::XS];
    look
}

/// A pane on the canvas. When the panes make room for one another their edges move on a spring,
/// and what they hold is laid out for its new width at once and goes there with them, so text
/// never wraps anew on the way.
fn pane(app: &App, layout: &Layout, span: Span, content: El) -> El {
    let radius = if layout.compact() { 0.0 } else { shape::LARGE };
    col()
        .absolute(span.x, layout.gutter)
        .size(span.width, layout.height - 2.0 * layout.gutter)
        .radius(radius)
        .clip_rounded(radius)
        .fill(app.ground())
        .frame_motion(app.pane_motion())
        .child(
            app.steady(el().w_full().h_full().mount_whole())
                .child(content),
        )
}

/// What the main pane stands on. Where it is there at once in its new place, because a list that
/// stood beside it has gone, this still goes along with the side pane's edge. Without it there
/// would be a hole between the two until that has come.
fn main_ground(app: &App, layout: &Layout) -> El {
    let with_side = app.drawn.side.is_some() != layout.side.is_some();
    el().key("main ground")
        .absolute(layout.main.x, layout.gutter)
        .size(layout.main.width, layout.height - 2.0 * layout.gutter)
        .radius(if layout.compact() { 0.0 } else { shape::LARGE })
        .fill(app.ground())
        .frame_motion(if with_side {
            app.bar_motion()
        } else {
            app.pane_motion()
        })
}

fn main(app: &App, layout: &Layout) -> El {
    let t = &app.theme();
    let edge = (layout.floating() > 0.0).then(|| {
        let below = if layout.nav.is_some() {
            metrics::NAV_EDGE
        } else {
            layout.bar_bottom
        };
        let below = below - layout.gutter;
        // The page runs on beneath the glass in its own colours, which are all the glass has to
        // show. Only what looks out below it is calmed: words cut in half.
        scroll_edge(
            Edge::Bottom,
            t.surface.alpha(metrics::EDGE_CALM),
            below + metrics::EDGE_LEAD,
            below,
        )
    });
    // A cover may shine through the glass as it is. Words there are as large as those on the glass
    // and could be read as a part of them, so where a page is a list they fade away beneath it.
    let words = pages::words_begin(app).filter(|_| layout.bar.is_some());
    let words = words.map(|begin| {
        let high = layout.floating() - layout.gutter;
        words_edge(t, rune::Edge::Bottom, begin, high).key("words edge")
    });
    let decks = el().absolute(0.0, 0.0).w_full().h_full();
    let decks = if app.panes.get() == Panes::Placed {
        motion::page_stays(decks, app.drawn.main.x - layout.main.x)
    } else {
        decks
    };
    let content = el()
        .w_full()
        .h_full()
        .child(decks.child(deck(app, layout)))
        .children(tops::words_edge(app))
        .child(tops::edge(app))
        .children(words)
        .children(edge);
    let main = pane(app, layout, layout.main, content);
    // The ground of the main pane is there already, and twice it would be paler than the rest.
    let main = if app.shines_through() {
        main.fill(Color::TRANSPARENT)
    } else {
        main
    };
    main.key("main").role("main").label(tr(app.nav.at().name()))
}

/// Lets the words of a list go beneath glass that reaches `high` from one edge of its pane. They
/// begin `begin` from the left, and the covers beside them stay as they are.
pub(crate) fn words_edge(t: &Theme, edge: rune::Edge, begin: f32, high: f32) -> El {
    let above = high + metrics::EDGE_WORDS;
    let (angle, area) = if edge == rune::Edge::Top {
        (0.0, el().pin(Some(begin), Some(0.0), Some(0.0), None))
    } else {
        (
            std::f32::consts::PI,
            el().pin(Some(begin), None, Some(0.0), Some(0.0)),
        )
    };
    area.h(above).inert().a11y_hidden().linear_gradient(
        angle,
        [
            (0.0, t.surface.alpha(0.0)),
            // Half gone where the glass begins, and gone under the middle of it.
            (metrics::EDGE_WORDS / above, t.surface.alpha(0.5)),
            (
                (metrics::EDGE_WORDS + metrics::TARGET * 0.5) / above,
                t.surface.alpha(metrics::EDGE_GONE),
            ),
            (1.0, t.surface),
        ],
    )
}

/// The page being shown, and the one before it while that leaves.
///
/// The pages of a destination lie side by side, each one step further to the right than the one
/// that led to it, and the deck slides so that the last is in sight. So going in brings a page
/// from the right and pushes the old one left, going back does the opposite, and either can turn
/// round halfway (M `/styles/motion/transitions`, "Forward and backward"). The new one is whole at
/// once and the old one fades over it, ground and all: if both faded, the window would blink.
/// Another destination is another deck, and that fade is all there is, for the three have no order
/// to move in ("Top level").
///
/// A page that a cover flew to stands where the one before it does: the cover is what moves, and
/// one movement is enough.
fn deck(app: &App, layout: &Layout) -> El {
    let along = f32::from(app.nav.place()) * metrics::PAGE_SLIDE;
    // The page is keyed by its visit, so going somewhere else is a new element, which scrolls by
    // itself. It comes in as a whole.
    let from_cover = crate::parts::from_cover(app);
    let content = app.steady(col().w_full().h_full());
    let content = if from_cover {
        content.transition(rune::Transition::identity())
    } else {
        content.mount_whole()
    };
    let ground = el()
        .key("page ground")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        // On a ground that something shines through there is nothing to hide behind it.
        .fill(if app.shines_through() {
            Color::TRANSPARENT
        } else {
            app.theme().surface
        })
        .children(app.weather(
            [layout.main.x, layout.gutter],
            [layout.main.width, layout.height - 2.0 * layout.gutter],
        ));
    let page = col()
        .key(format!("visit {}", app.nav.number()))
        .absolute(0.0, 0.0)
        .offset(along, 0.0)
        .pixel_snap_offset(false)
        // Over the page that leaves, for the cover on it is what there is to follow.
        .paint_order(i16::from(from_cover))
        .w_full()
        .h_full()
        .transition(motion::page())
        // What it stands on goes with it, or two pages would be read through each other. Under a
        // cover that flies it comes a little at a time, as all that is beside the cover does.
        .child(if from_cover {
            app.lively(ground).transition(motion::fade())
        } else {
            ground
        })
        .child(content.child(pages::main(app)));
    let deck = el()
        .key(format!("deck {}", app.nav.at().name()))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full();
    app.lively(deck)
        .transition(motion::page())
        .offset(-along, 0.0)
        .offset_motion(app.bar_motion())
        // Text that moves by whole pixels stutters at the slow end of the spring.
        .pixel_snap_offset(false)
        .child(page)
}

/// The rail: Home, Search and Library, and Settings at its foot. Open, it lists the playlists.
#[expect(clippy::cast_precision_loss, reason = "a handful of places")]
fn rail(app: &App, layout: &Layout) -> El {
    let t = &app.theme();
    let open = layout.rail > metrics::RAIL;
    let (sign, label) = if open {
        (&MENU_OPEN, tr!("Close the navigation"))
    } else {
        (&MENU, tr!("Open the navigation"))
    };
    let menu = IconButton::new(t, "rail menu", sign, label)
        .build()
        .on_press(move |app: &mut App| {
            app.rail = Some(!open);
            let Layout { width, height, .. } = app.layout.get();
            if !open && app.lay_out(width, height).rail <= metrics::RAIL {
                // There is no room for both, and this was asked for last.
                app.side = None;
            }
        });
    let inset = (metrics::RAIL - metrics::TARGET) * 0.5;
    let settings = app.nav.page().is_of_settings();
    let places = col()
        .w_full()
        .gap(space::XS)
        .role("tablist")
        .focus_group()
        .children(Destination::ALL.map(|to| {
            let here = app.nav.at() == to && !settings;
            let key = format!("rail {}", to.name());
            let item = rail_item(t, &key, glyph(to, here), tr(to.name()), here, open)
                .on_press(move |app: &mut App, tx: &mut Tx| app.go(to, tx));
            arrives(app, to, item)
        }));
    // Where the chosen item begins: under the button on top, or at the foot.
    let marked = if settings {
        layout.height - space::S - metrics::RAIL_ITEM
    } else {
        let before = Destination::ALL.iter().position(|to| *to == app.nav.at());
        space::S
            + metrics::TARGET
            + space::XS
            + before.unwrap_or(0) as f32 * (metrics::RAIL_ITEM + space::XS)
    };
    let name = tr!("Settings");
    let foot = rail_item(t, "rail Settings", &SETTINGS, name, settings, open)
        .on_press(|app: &mut App, tx: &mut Tx| app.open(Page::Settings, tx));
    col()
        .key("rail")
        .absolute(0.0, 0.0)
        .size(layout.rail, layout.height)
        // With the panes beside it (S `WideNavigationRail.kt`, default spatial).
        .frame_motion(app.pane_motion())
        .py(space::S)
        .role("navigation")
        .label(tr!("Navigation"))
        .child(rail_marker(t, marked, layout.rail, open))
        .child(row().key("rail head").w_full().px(inset).pb(space::XS).child(menu))
        .child(places.key("rail places"))
        .child(if open {
            crate::filing::rail(app)
        } else {
            el().key("rail room").grow(1.0)
        })
        .child(foot)
}
