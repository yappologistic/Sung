use std::fs;

use sung_model::{Appearance, Colour, Layout, Setting, Settings, Sort, SortBy};

use crate::open;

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
    assert_eq!(saved.trouble.len(), 1);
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
    let sorted = Layout { grid: None, sort };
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
