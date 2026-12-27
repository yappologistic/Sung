use sung_model::{Column, Columns, Layout, Setting, Settings, Sort, SortBy};

#[test]
fn a_list_has_the_columns_it_always_had() {
    let usual = Columns::default();
    let shown: Vec<_> = usual.shown().collect();
    assert_eq!(shown, [Column::Title, Column::Artist, Column::Album]);
    assert!(usual.has(Column::Length) && !usual.need_table());
    let [title, artist, album] = [0, 1, 2].map(|at| usual.share(shown[at]));
    assert_eq!((title * 2, artist), (artist * 3, album));
    // And its settings are written as they were.
    let layout = Layout {
        grid: Some(true),
        ..Layout::default()
    };
    assert_eq!(serde_json::to_string(&layout).unwrap(), r#"{"grid":true}"#);
}

#[test]
fn whatever_is_chosen_every_column_stays_wide_enough_and_comes_back() {
    let mut seed = 11_u64;
    let mut random = move |below: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % below
    };
    for _ in 0..300 {
        let mut columns = Columns::default();
        for _ in 0..40 {
            let column = Column::ALL[random(11) as usize];
            if random(3) == 0 {
                columns = columns.turned(column);
            } else {
                let before: Vec<_> = columns.shown().collect();
                let wide = f32::from(u16::try_from(random(40_000)).unwrap()) - 10_000.0;
                columns = columns.drawn(&[(column, wide)]);
                let after: Vec<_> = columns.shown().collect();
                assert_eq!(after, before, "how wide it is does not take it away");
            }
            assert!(columns.has(Column::Title) && columns.has(Column::Artist));
        }
        let mut settings = Settings::default();
        let layout = Layout {
            columns,
            sort: Sort {
                by: SortBy::Heard,
                down: true,
            },
            ..Layout::default()
        };
        settings.apply(Setting::Layout("Liked".into(), layout));
        let text = serde_json::to_string(&settings).unwrap();
        let read: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(read.bounded().layout("Liked").columns, columns, "{text}");
    }
}

/// A file somebody wrote by hand may hold anything.
#[test]
fn columns_nobody_knows_are_left_out_and_the_title_cannot_be() {
    let text = r#"{"title":0,"year":65535,"mood":80,"album":20,"length":900}"#;
    let read: Columns = serde_json::from_str(text).unwrap();
    let shown: Vec<_> = read.shown().collect();
    let wanted = [Column::Title, Column::Artist, Column::Album, Column::Year];
    assert_eq!(shown, wanted);
    let shares = wanted.map(|one| read.share(one));
    assert_eq!(shares, [300, 200, 20, 65_535]);
}

/// However wide the others were made, a new column is seen.
#[test]
fn a_new_column_is_as_wide_against_the_others_as_by_itself() {
    let usual = Columns::default().turned(Column::Genre);
    let wide = [
        (Column::Title, 600.0),
        (Column::Artist, 400.0),
        (Column::Album, 400.0),
    ];
    let wide = Columns::default().drawn(&wide).turned(Column::Genre);
    let part = |columns: Columns| {
        let shares = columns.shown().map(|one| f32::from(columns.share(one)));
        f32::from(columns.share(Column::Genre)) / shares.sum::<f32>()
    };
    assert!((part(usual) - part(wide)).abs() < 0.001);
}
