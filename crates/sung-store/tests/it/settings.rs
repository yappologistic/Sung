use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use sung_model::{
    Appearance, Chord, Colour, DeskChoice, Layout, Setting, Settings, Shortcut, Sort, SortBy,
};
use sung_store::{Event, Store, Way, proxy};
use sung_testkit::Dice;

use crate::{next, open};

#[test]
fn a_choice_survives_and_leaves_the_rest_of_the_file_alone() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("config/settings.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        "# mine\nappearance = \"dark\" # at night\nfuture = 3\noutput = \"dac\"\ninterface_size = 150\n",
    )
    .unwrap();

    let (store, saved, _inbox) = open(home.path());
    assert_eq!(saved.settings.appearance, Appearance::Dark);
    assert_eq!(saved.settings.output.as_deref(), Some("dac"));
    assert_eq!(saved.settings.interface_size, Some(150));
    assert_eq!(saved.trouble, Vec::<String>::new());
    store.set(Settings {
        appearance: Appearance::Light,
        output: None,
        interface_size: None,
        ..saved.settings
    });
    drop(store);

    let text = fs::read_to_string(&path).unwrap();
    assert!(
        text.starts_with("# mine\nappearance = \"light\" # at night\nfuture = 3\n"),
        "{text}"
    );
    assert!(!text.contains("output"), "{text}");
    assert!(!text.contains("interface_size"), "{text}");
    let (_store, saved, _inbox) = open(home.path());
    assert_eq!(saved.settings.appearance, Appearance::Light);
    assert_eq!(saved.settings.output, None);
}

#[test]
fn a_file_with_a_mistake_is_kept_aside() {
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("config");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("settings.toml"), "appearance = purple\n").unwrap();
    let (store, saved, _inbox) = open(home.path());
    assert_eq!(saved.settings, Settings::default());
    // A notice has two lines: where the file went comes before why.
    let said = &saved.trouble[0];
    let start = "Unreadable settings are kept as settings.toml.broken. (";
    assert!(said.starts_with(start), "{said}");
    store.set(saved.settings);
    drop(store);
    let aside = fs::read_to_string(config.join("settings.toml.broken")).unwrap();
    assert_eq!(aside, "appearance = purple\n");
}

#[test]
fn the_first_steps_are_shown_until_they_are_done_and_only_where_nothing_was() {
    let home = tempfile::tempdir().unwrap();
    let (store, saved, _inbox) = open(home.path());
    assert!(!saved.settings.welcomed);
    // Closed without a choice.
    drop(store);
    let (store, saved, _inbox) = open(home.path());
    let mut settings = saved.settings;
    assert!(!settings.welcomed, "they were not done");
    settings.apply(Setting::Welcomed(true));
    store.set(settings);
    drop(store);
    let (_store, saved, _inbox) = open(home.path());
    assert!(saved.settings.welcomed);

    // Somebody who used Sung before there were first steps.
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("config");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("settings.toml"), "glass = 20\n").unwrap();
    let (_store, saved, _inbox) = open(home.path());
    assert!(saved.settings.welcomed);
}

#[test]
fn how_things_look_is_kept() {
    let home = tempfile::tempdir().unwrap();
    let (store, saved, _inbox) = open(home.path());
    let mut settings = saved.settings;
    let grid = |grid| Layout {
        grid: Some(grid),
        ..Layout::default()
    };
    // Twice, because the second time the lists are in the file already.
    for (rgb, order, is_grid) in [
        (0x00_10_20, ["Mixes", "New"], true),
        (0xff_10_20, ["New", "Mixes"], false),
    ] {
        settings.apply(Setting::Colour(Colour::Own(rgb)));
        settings.apply(Setting::HomeOrder(order.map(Into::into).to_vec()));
        settings.apply(Setting::HomeHidden(order[1].into(), true));
        settings.apply(Setting::Layout("playlists".into(), grid(is_grid)));
        store.set(settings.clone());
    }
    let sort = Sort {
        by: SortBy::Album,
        down: true,
    };
    let sorted = Layout {
        sort,
        ..Layout::default()
    };
    settings.apply(Setting::Layout("Liked".into(), sorted));
    settings.apply(Setting::Layout("odd \"name\" = [x]".into(), grid(true)));
    store.set(settings.clone());
    drop(store);
    let (_store, saved, _inbox) = open(home.path());
    assert_eq!(saved.trouble, Vec::<String>::new());
    assert_eq!(saved.settings, settings);
}

#[test]
fn the_switch_for_the_colour_of_the_cover_became_a_choice() {
    for (before, after) in [
        ("cover_colour = true\n", Colour::Cover),
        ("cover_colour = false\n", Colour::Plain),
        (
            "cover_colour = true\ncolour = \"desktop\"\n",
            Colour::Desktop,
        ),
    ] {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("config/settings.toml");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, before).unwrap();
        let (store, saved, _inbox) = open(home.path());
        assert_eq!(saved.settings.colour, after, "{before}");
        store.set(saved.settings);
        drop(store);
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("cover_colour"), "{text}");
        assert_eq!(open(home.path()).1.settings.colour, after);
    }
}

/// They are a table of their own in the file, and what is as it was at first is not written there.
#[test]
fn the_choices_about_the_desktop_are_kept_and_taken_back() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("config/settings.toml");
    let key: Chord = "Ctrl+N".parse().unwrap();
    // A Mac has another name for it.
    let name = key.to_string();
    let mut choices = [
        DeskChoice::Background(true),
        DeskChoice::Keys(Shortcut::Next, vec![key]),
        DeskChoice::Background(false),
        DeskChoice::UsualKeys(None),
    ]
    .into_iter();
    for is_said in [true, false] {
        let (store, saved, _inbox) = open(home.path());
        assert_eq!(saved.trouble, Vec::<String>::new());
        let mut settings = saved.settings;
        for choice in choices.by_ref().take(2) {
            settings.apply(Setting::Desk(choice));
        }
        store.set(settings.clone());
        drop(store);
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.contains(&name), is_said, "{text}");
        let (_store, saved, _inbox) = open(home.path());
        assert_eq!(saved.settings, settings);
    }
}

/// The times that settings were kept at, once this asked for it.
fn kept(store: &Store, inbox: &Receiver<Event>, settings: &Settings) -> Arc<[u64]> {
    store.keep_settings(Arc::new(settings.clone()));
    loop {
        match next(inbox) {
            Event::KeptSettings(all) => return all,
            Event::Failed(why) => panic!("{why}"),
            _ => {}
        }
    }
}

/// The last seven that differ from the ones before them, whatever is chosen when.
#[test]
fn settings_of_earlier_can_be_gone_back_to() {
    let home = tempfile::tempdir().unwrap();
    let (mut store, saved, mut inbox) = open(home.path());
    let mut wanted: Vec<Settings> = Vec::new();
    let mut settings = saved.settings;
    let mut dice = Dice(5);
    for round in 0..60 {
        match dice.below(4) {
            0 => settings.apply(Setting::Colour(Colour::Cover)),
            1 => settings.apply(Setting::Colour(Colour::Desktop)),
            2 => settings.desk.awake = !settings.desk.awake,
            // Another start.
            _ => {
                drop(store);
                (store, _, inbox) = open(home.path());
            }
        }
        let all = kept(&store, &inbox, &settings);
        if wanted.first() != Some(&settings) {
            wanted.insert(0, settings.clone());
            wanted.truncate(7);
        }
        assert!(all.is_sorted_by(|a, b| a > b), "{all:?}");
        let there: Vec<_> = all
            .iter()
            .map(|at| store.settings_of(*at).unwrap())
            .collect();
        assert_eq!(there, wanted, "round {round}");
    }
    assert!(store.settings_of(1).is_err());
    // What else is in the folder is none of its business.
    let folder = home.path().join("config/settings-earlier");
    fs::write(folder.join("mine.toml"), "mine").unwrap();
    settings.desk.stars = !settings.desk.stars;
    assert_eq!(kept(&store, &inbox, &settings).len(), 7);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 8);
}

/// They may hold the password of a proxy.
#[cfg(unix)]
#[test]
fn nobody_else_can_read_the_settings() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("config/settings.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "glass = 10\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let (store, saved, inbox) = open(home.path());
    let mut settings = saved.settings;
    settings.apply(Setting::Desk(DeskChoice::Stars(true)));
    let at = kept(&store, &inbox, &settings)[0];
    store.set(settings);
    drop(store);
    let earlier = home
        .path()
        .join(format!("config/settings-earlier/{at}.toml"));
    for file in [path, earlier] {
        let mode = fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{}", file.display());
    }
}

#[test]
fn the_way_out_is_known_before_anything_is_opened() {
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("config");
    assert_eq!(proxy(&config), Way::Straight);
    let (store, mut saved, _inbox) = open(home.path());
    assert_eq!(proxy(&config), Way::Straight);
    let way = DeskChoice::Proxy(Some("socks5://10.0.0.2".into()));
    saved.settings.apply(Setting::Desk(way));
    store.set(saved.settings);
    drop(store);
    assert_eq!(
        proxy(&config),
        Way::Through("socks5://10.0.0.2:1080".into())
    );
}

/// What was meant to be a proxy never turns into none: not at the start, not once the settings are
/// open, and not at the start after that, which finds what this one has written.
#[test]
fn a_proxy_that_cannot_be_read_closes_the_way() {
    let through = |it: &str| Way::Through(it.into());
    let cases = [
        // One that is no address.
        ("desk = { proxy = \"a b\" }", Way::Blocked),
        ("[desk]\nproxy = \"ftp://10.0.0.2\"", Way::Blocked),
        ("[desk]\nproxy = \"\"", Way::Straight),
        // A file that makes no sense, which still names one.
        ("[desk]\nproxy = [5]", Way::Blocked),
        (
            "[desk]\nproxy = \"10.0.0.2:80",
            through("http://10.0.0.2:80"),
        ),
        (
            "x\ndesk = { proxy = '10.0.0.2:80' }",
            through("http://10.0.0.2:80"),
        ),
        (
            "x\ndesk.proxy = 10.0.0.2:80 # mine",
            through("http://10.0.0.2:80"),
        ),
        ("x\nproxy = \"\"", Way::Straight),
        // And one that names none.
        ("x\n# proxy = \"10.0.0.2:80\"", Way::Straight),
        ("desk = 3", Way::Straight),
    ];
    for (text, way) in cases {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("config");
        fs::create_dir_all(&config).unwrap();
        fs::write(config.join("settings.toml"), text).unwrap();
        assert_eq!(proxy(&config), way, "{text}");
        let (store, saved, _inbox) = open(home.path());
        assert_eq!(proxy(&config), way, "{text}");
        let said = saved.trouble.iter().any(|it| it.contains("no address"));
        assert_eq!(said, way == Way::Blocked, "{text}: {:?}", saved.trouble);
        // Another choice does not take the line away.
        store.set(Settings {
            appearance: Appearance::Dark,
            ..saved.settings
        });
        drop(store);
        assert_eq!(proxy(&config), way, "{text}");
    }
}

/// With nothing left of the file, the last settings that were kept say it.
#[test]
fn a_proxy_of_earlier_counts_if_the_file_is_gone_to_pieces() {
    for broken in [&b"\0\0\0"[..], b"[desk", b"\xff\xfe = 1"] {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("config");
        let (store, mut saved, _inbox) = open(home.path());
        for address in ["10.0.0.2:80", "10.0.0.3:80"] {
            let way = DeskChoice::Proxy(Some(address.into()));
            saved.settings.apply(Setting::Desk(way));
            store.keep_settings(Arc::new(saved.settings.clone()));
        }
        drop(store);
        fs::write(config.join("settings.toml"), broken).unwrap();
        let way = Way::Through("http://10.0.0.3:80".into());
        assert_eq!(proxy(&config), way);
        let (_store, saved, _inbox) = open(home.path());
        assert_eq!(
            saved.settings.desk.proxy.as_deref(),
            Some("http://10.0.0.3:80")
        );
        assert_eq!(saved.trouble.len(), 1);
        assert!(saved.trouble[0].contains("The proxy stays. ("));
        assert_eq!(proxy(&config), way);
    }
}

/// Whatever became of the file, there are settings within their bounds, what is chosen then is
/// there at the next start, and a proxy that the file still names is not lost without a word.
#[test]
fn a_file_in_any_state_gives_settings_that_can_be_kept() {
    let home = tempfile::tempdir().unwrap();
    let (store, saved, _inbox) = open(home.path());
    let mut settings = saved.settings;
    for choice in [
        Setting::Colour(Colour::Cover),
        Setting::Speed(150),
        Setting::Crossfade(7),
        Setting::Layout(
            "Liked".into(),
            Layout {
                grid: Some(true),
                ..Layout::default()
            },
        ),
        Setting::Desk(DeskChoice::Proxy(Some("10.0.0.2:80".into()))),
    ] {
        settings.apply(choice);
    }
    store.set(settings);
    drop(store);
    let whole = fs::read(home.path().join("config/settings.toml")).unwrap();
    let named = "proxy = \"http://10.0.0.2:80\"";
    assert!(String::from_utf8_lossy(&whole).contains(named));
    let (mut dice, mut aside) = (Dice(9), 0);
    for round in 0..250 {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("config");
        fs::create_dir_all(&config).unwrap();
        let bytes = dice.damage(&whole);
        fs::write(config.join("settings.toml"), &bytes).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        let way = proxy(&config);
        let (store, saved, _inbox) = open(home.path());
        assert_eq!(proxy(&config), way, "round {round}\n{text}");
        assert_eq!(saved.settings, saved.settings.clone().bounded(), "{text}");
        let is_whole = text.parse::<toml_edit::DocumentMut>().is_ok();
        if !is_whole {
            aside += 1;
            assert_eq!(
                fs::read(config.join("settings.toml.broken")).unwrap(),
                bytes
            );
            let is_named = text.lines().any(|line| line.trim() == named);
            assert!(!is_named || way != Way::Straight, "{text}");
        }
        let mut chosen = saved.settings;
        chosen.apply(Setting::Crossfade(3));
        store.set(chosen.clone());
        drop(store);
        let (_store, saved, _inbox) = open(home.path());
        assert_eq!(saved.settings, chosen, "round {round}\n{text}");
        assert_eq!(proxy(&config), way, "{text}");
    }
    assert!((50..250).contains(&aside), "{aside}");
}

/// The names of all entries in a table and in those within it.
fn entries(table: &toml_edit::Table) -> Vec<Vec<String>> {
    let mut all = Vec::new();
    for (name, item) in table {
        all.push(vec![name.to_owned()]);
        let inner = item.as_table_like();
        let inner = inner.map(|inner| inner.iter().map(|(name, item)| (name, item.clone())));
        let inner = inner.map_or_default(toml_edit::Table::from_iter);
        for mut path in entries(&inner) {
            path.insert(0, name.to_owned());
            all.push(path);
        }
    }
    all
}

/// One value that means nothing, from a slip of the hand or from a newer version, costs that one.
#[test]
fn a_mistake_costs_the_setting_it_is_in_and_no_other() {
    let mut settings = Settings::default();
    for choice in [
        Setting::Colour(Colour::Cover),
        Setting::Speed(150),
        Setting::Crossfade(7),
        Setting::Font(Some("Inter".into())),
        Setting::Layout(
            "Liked".into(),
            Layout {
                grid: Some(true),
                ..Layout::default()
            },
        ),
        Setting::Desk(DeskChoice::Proxy(Some("10.0.0.2:80".into()))),
    ] {
        settings.apply(choice);
    }
    let whole = toml_edit::ser::to_document(&settings).unwrap();
    let mut found = 0;
    for path in entries(whole.as_table()) {
        let (last, folders) = path.split_last().unwrap();
        // The proxy is not given up with the rest, which has tests of its own.
        if path[0] == "desk" && (folders.is_empty() || last == "proxy") {
            continue;
        }
        let with = |change: &dyn Fn(&mut dyn toml_edit::TableLike)| {
            let mut document = whole.clone();
            let mut table: &mut dyn toml_edit::TableLike = document.as_table_mut();
            for name in folders {
                table = table.get_mut(name).unwrap().as_table_like_mut().unwrap();
            }
            change(table);
            document.to_string()
        };
        let text = with(&|table| {
            table.insert(last, toml_edit::value("\u{1}?"));
        });
        if toml_edit::de::from_str::<Settings>(&text).is_ok() {
            continue;
        }
        found += 1;
        let without = with(&|table| {
            table.remove(last);
        });
        // What stands around it may need it.
        let wanted = toml_edit::de::from_str::<Settings>(&without);
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("config");
        fs::create_dir_all(&config).unwrap();
        fs::write(config.join("settings.toml"), &text).unwrap();
        let (store, saved, _inbox) = open(home.path());
        assert_eq!(saved.trouble.len(), 1, "{path:?}");
        assert!(saved.trouble[0].contains("All others stay. ("), "{path:?}");
        if let Ok(wanted) = wanted {
            assert_eq!(saved.settings, wanted.bounded(), "{path:?}");
        }
        assert_eq!(
            saved.settings.crossfade,
            if last == "crossfade" { 0 } else { 7 }
        );
        drop(store);
        let (_store, again, _inbox) = open(home.path());
        assert_eq!(again.trouble, Vec::<String>::new(), "{path:?}");
        assert_eq!(again.settings, saved.settings, "{path:?}");
    }
    assert!(found > 60, "{found}");
}
