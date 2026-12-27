use super::latin;

#[track_caller]
fn all(pairs: &[(&str, &str)]) {
    for (line, wanted) in pairs {
        assert_eq!(latin(line).as_deref(), Some(*wanted), "{line}");
    }
}

/// The examples in the rules themselves (National Institute of Korean Language, "Romanization of
/// Korean", chapters 2 and 3), in small letters.
#[test]
fn korean_is_written_as_its_rules_say() {
    all(&[
        ("구미", "gumi"),
        ("영동", "yeongdong"),
        ("백암", "baegam"),
        ("옥천", "okcheon"),
        ("합덕", "hapdeok"),
        ("호법", "hobeop"),
        ("월곶", "wolgot"),
        ("벚꽃", "beotkkot"),
        ("한밭", "hanbat"),
        ("구리", "guri"),
        ("설악", "seorak"),
        ("칠곡", "chilgok"),
        ("임실", "imsil"),
        ("울릉", "ulleung"),
        ("대관령", "daegwallyeong"),
        ("백마", "baengma"),
        ("종로", "jongno"),
        ("왕십리", "wangsimni"),
        ("별내", "byeollae"),
        ("신라", "silla"),
        ("해돋이", "haedoji"),
        ("같이", "gachi"),
        ("굳히다", "guchida"),
        ("맞히다", "machida"),
        ("좋고", "joko"),
        ("놓다", "nota"),
        ("낳지", "nachi"),
        ("묵호", "mukho"),
        ("압구정", "apgujeong"),
        ("낙동강", "nakdonggang"),
        ("팔당", "paldang"),
        ("광희문", "gwanghuimun"),
        // Two consonants at the end.
        ("읽어", "ilgeo"),
        ("많고", "manko"),
        ("앉아", "anja"),
    ]);
}

#[test]
fn kana_are_written_by_hepburn() {
    all(&[
        ("さくら", "sakura"),
        ("しゃしん", "shashin"),
        ("きょう", "kyou"),
        ("ちょっと", "chotto"),
        ("マッチ", "matchi"),
        ("ざっし", "zasshi"),
        ("しんよう", "shin'you"),
        ("こんにちは", "konnichiha"),
        ("コーヒー", "kōhī"),
        ("ウィスキー", "wisukī"),
        ("ファン", "fan"),
        ("パーティー", "pātī"),
        ("チェロ", "chero"),
        ("ヴァイオリン", "vaiorin"),
        ("つづく", "tsuzuku"),
        // A word begins where the kind of kana changes.
        ("ギターをひく", "gitā ohiku"),
        ("きみのメロディ", "kimino merodi"),
        ("ねえ、まって。", "nee,matte."),
        ("あっ", "a"),
    ]);
}

#[test]
fn russian_is_written_by_bgn() {
    all(&[
        ("Москва", "Moskva"),
        ("Ельцин", "Yel’tsin"),
        ("ещё", "yeshchë"),
        ("подъезд", "pod”yezd"),
        ("объём", "ob”yëm"),
        ("Щит", "Shchit"),
        ("ЩИТ", "SHCHIT"),
        ("Я люблю тебя", "Ya lyublyu tebya"),
        ("жизнь моя", "zhizn’ moya"),
        ("ЖЗЛ", "ZHZL"),
    ]);
}

#[test]
fn greek_is_written_by_elot() {
    all(&[
        ("Αθήνα", "Athina"),
        ("άγγελος", "angelos"),
        ("αυτός", "aftos"),
        ("αύριο", "avrio"),
        ("ευχαριστώ", "efcharisto"),
        ("ουρανός", "ouranos"),
        ("μπαμπάς", "bampas"),
        ("Χάος", "Chaos"),
        ("ψυχή", "psychi"),
        ("μαϊμού", "maimou"),
        ("άυλος", "aylos"),
        ("ΘΕΟΣ", "THEOS"),
    ]);
}

#[test]
fn a_line_that_cannot_be_read_whole_is_left_out() {
    for line in [
        "君のメロディ",
        "春日影 さくら",
        "Їжак",
        "ђак",
        "שלום",
        "สวัสดี",
        "Привет 世界",
        // Latin letters need nothing.
        "Hello, déjà vu",
        "",
        "♪ 1, 2, 3",
    ] {
        assert_eq!(latin(line), None, "{line}");
    }
}

#[test]
fn what_is_latin_already_stays_in_a_line_of_both() {
    all(&[
        ("Oh 사랑해 baby!", "Oh saranghae baby!"),
        ("ＯＫ、さくら", "OK,sakura"),
    ]);
}

/// Whatever is read has only letters that everybody has, and every syllable of Korean has a vowel.
#[test]
fn every_syllable_can_be_read() {
    for letter in '\u{ac00}'..='\u{d7a3}' {
        let read = latin(&letter.to_string()).unwrap();
        assert!(
            read.is_ascii() && read.contains(['a', 'e', 'i', 'o', 'u']),
            "{letter} {read}"
        );
        for next in ['가', '나', '라', '마', '이', '하'] {
            assert!(latin(&format!("{letter}{next}")).unwrap().is_ascii());
        }
    }
    for letter in ('\u{3041}'..='\u{3096}').chain('\u{30a1}'..='\u{30f6}') {
        assert!(latin(&letter.to_string()).is_some(), "{letter}");
    }
}
