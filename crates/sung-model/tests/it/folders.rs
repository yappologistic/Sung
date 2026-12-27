use std::collections::HashSet;
use std::sync::Arc;

use sung_model::{Folder, FolderEdit};

fn names(all: &[Folder]) -> Vec<(&str, Vec<&str>)> {
    all.iter()
        .map(|folder| (&*folder.name, folder.lists.iter().map(|id| &**id).collect()))
        .collect()
}

#[test]
fn a_playlist_is_in_one_folder_and_stays_when_that_goes() {
    let mut all = Vec::new();
    for edit in [
        FolderEdit::New("  Evening ".into(), Some("a".into())),
        FolderEdit::New(" ".into(), None),
        FolderEdit::New("Work".into(), None),
        FolderEdit::Put("b".into(), Some(1)),
        FolderEdit::Put("a".into(), Some(2)),
        FolderEdit::Put("a".into(), Some(2)),
        FolderEdit::Rename(2, "Desk".into()),
        FolderEdit::Rename(2, "\t".into()),
        FolderEdit::Open(1, false),
    ] {
        assert!(Folder::apply(&mut all, &edit), "{edit:?}");
    }
    assert_eq!(names(&all), [("Evening", vec!["b"]), ("Desk", vec!["a"])]);
    assert!(!all[0].open && all[1].open);
    Folder::apply(&mut all, &FolderEdit::Put("a".into(), None));
    Folder::apply(&mut all, &FolderEdit::Delete(1));
    assert_eq!(names(&all), [("Desk", vec![])]);
}

/// Whatever is done, in whatever order, no limit is passed, and what comes back from the disk is
/// what was there.
#[test]
fn whatever_is_done_the_limits_hold() {
    let mut seed = 7_u64;
    let mut random = move |below: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % below
    };
    let mut all = Vec::new();
    for _ in 0..20_000 {
        let list: Arc<str> = format!("list {}", random(3_000)).into();
        let id = random(130);
        let edit = match random(12) {
            0 => FolderEdit::New("x".repeat(70).into(), Some(list)),
            1 if random(8) == 0 => FolderEdit::Delete(id),
            2 => FolderEdit::Open(id, random(2) == 0),
            3 => FolderEdit::Rename(id, format!("{id}").into()),
            4 => FolderEdit::Put(list, None),
            _ => FolderEdit::Put(list, Some(random(3))),
        };
        Folder::apply(&mut all, &edit);
        assert!(all.len() <= Folder::MOST);
    }
    let lists: Vec<_> = all.iter().flat_map(|folder| &folder.lists).collect();
    assert_eq!(lists.iter().collect::<HashSet<_>>().len(), lists.len());
    assert!(all.iter().all(|folder| folder.lists.len() <= Folder::LISTS));
    assert!(all.iter().all(|folder| folder.name.chars().count() <= 60));
    assert_eq!(Folder::bounded(all.clone()), all);
    let text = serde_json::to_string(&all).unwrap();
    let read: Vec<Folder> = serde_json::from_str(&text).unwrap();
    assert_eq!(Folder::bounded(read), all);
}
