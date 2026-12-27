//! What a person types and leaves out: the address of a proxy, songs and artists.

use sung_model::{ArtistRef, DeskChoice, NotForMe, Setting, Settings, Unwanted, proxy_address};

#[test]
fn an_address_is_written_as_every_program_reads_it() {
    for (typed, kept) in [
        ("10.0.0.2:3128", "http://10.0.0.2:3128"),
        (" proxy.home ", "http://proxy.home:80"),
        ("HTTP://proxy.home:8080/", "http://proxy.home:8080"),
        ("socks5://10.0.0.2", "socks5://10.0.0.2:1080"),
        ("socks5h://[fd00::1]:9050", "socks5h://[fd00::1]:9050"),
        ("socks5h://[fd00::1]", "socks5h://[fd00::1]:1080"),
        ("socks5://ann:secret@host:1", "socks5://ann:secret@host:1"),
    ] {
        assert_eq!(proxy_address(typed).as_deref(), Some(kept), "{typed}");
    }
    for wrong in [
        "",
        "http://",
        "ftp://host:1",
        "host:0",
        "host:65536",
        "host:+80",
        "host:",
        "two words",
        "host/path",
        "fd00::1",
        "[fd00::zz]:1",
        "@host:1",
        "a/b@host:1",
        // These a program that asks the internet does not read, and goes straight.
        "ann:p^w@host:1",
        "ann:<pw>@host:1",
        "ann:\"pw\"@host:1",
        "ann:p|w@host:1",
        "ann:p\\w@host:1",
        "ann:{p`w}@host:1",
        "ann:[pw]@host:1",
        "host:1\nALL_PROXY=x",
        "hö.example:1",
    ] {
        assert_eq!(proxy_address(wrong), None, "{wrong:?}");
    }
    assert_eq!(proxy_address(&format!("{}:1", "a".repeat(300))), None);
}

/// What was meant to be a proxy and is none is not taken for a wish to go straight.
#[test]
fn what_is_no_address_stays_until_it_is_put_right() {
    let long = format!("{}:1", "a".repeat(400));
    let cut = format!("{}…", "a".repeat(299));
    for (written, kept) in [
        ("two words", Some("two words")),
        (" ftp://host:1 ", Some("ftp://host:1")),
        ("\u{0}", Some("?")),
        (&long, Some(cut.as_str())),
        ("  ", None),
        ("", None),
    ] {
        let mut settings = Settings::default();
        for _ in 0..2 {
            let before = settings.desk.proxy.unwrap_or_else(|| written.into());
            settings.desk.proxy = Some(before);
            settings = settings.bounded();
            assert_eq!(settings.desk.proxy.as_deref(), kept, "{written:?}");
        }
        assert_eq!(kept.and_then(proxy_address), None);
        settings.apply(Setting::Desk(DeskChoice::Proxy(Some(written.into()))));
        assert_eq!(settings.desk.proxy.as_deref(), kept, "{written:?}");
    }
}

/// Whatever is typed, what is kept is kept as it is from then on, and is nothing a program could
/// trip over.
#[test]
fn what_is_kept_is_an_address_already() {
    let signs: Vec<char> = "ab1.-:/@[]#? \n%socks5http".chars().collect();
    let mut seed = 11_u64;
    let mut sound = 0;
    for _ in 0..200_000 {
        let mut next = |below: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize % below
        };
        let start = ["", "http://", "socks5://", "socks5h://"][next(4)];
        let rest: String = (0..next(9)).map(|_| signs[next(signs.len())]).collect();
        let typed = format!("{start}{rest}");
        let Some(address) = proxy_address(&typed) else {
            continue;
        };
        sound += 1;
        assert_eq!(proxy_address(&address), Some(address.clone()), "{typed:?}");
        assert!(
            address.bytes().all(|one| one.is_ascii_graphic()),
            "{typed:?}"
        );
        let mut settings = Settings::default();
        settings.apply(Setting::Desk(DeskChoice::Proxy(Some(typed.into()))));
        assert_eq!(settings.desk.proxy, Some(address));
    }
    assert!(sound > 1000, "{sound}");
}

#[test]
fn what_is_left_out_is_there_once_and_the_last_comes_first() {
    let artist = |name: &str| {
        Unwanted::Artist(ArtistRef {
            name: name.into(),
            id: None,
        })
    };
    let names = |all: &NotForMe| -> Vec<String> {
        let all = all.list().iter();
        all.map(|one| one.name().to_string()).collect()
    };
    let two = NotForMe::new(vec![artist("Ann"), artist("Ben")]);
    let again = two.with(&artist(" BEN "), true).unwrap();
    assert_eq!(names(&again), [" BEN ", "Ann"]);
    assert_eq!(
        names(&again.with(&artist("ann"), false).unwrap()),
        [" BEN "]
    );
    let many = (0..Unwanted::MOST).map(|n| artist(&n.to_string()));
    let full = NotForMe::new(many.collect());
    assert!(full.with(&artist("one more"), true).is_none());
    // One of those that are there needs no more room.
    assert!(full.with(&artist("7"), true).is_some());
}
