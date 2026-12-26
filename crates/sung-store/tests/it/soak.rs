use std::sync::Arc;
use std::time::{Duration, SystemTime};

use sung_model::{Edit, Origin, Queue, QueueItem};
use sung_store::{Play, SavedPlayer};
use sung_testkit::assert_no_leak;

use crate::{open, song};

/// A day of heavy use, over and over: the store is opened, everything is written, it is closed.
/// The songs repeat, so the library itself stays the same size.
#[test]
fn soak_opening_and_writing_leaves_nothing_behind() {
    let home = tempfile::tempdir().unwrap();
    assert_no_leak(30, 2048, |round| {
        let (store, _saved, inbox) = open(home.path());
        for index in 0..20 {
            let track = song(&format!("t{index}"), "Title", "Ann", Some("One"));
            store.edit(Edit::Like(Arc::clone(&track), (index + round) % 2 == 0));
            store.played(Play {
                track: Arc::clone(&track),
                at: SystemTime::UNIX_EPOCH + Duration::from_secs(index as u64),
                listened: Duration::from_secs(30),
                finished: true,
            });
            let items = [QueueItem {
                key: 1,
                track,
                origin: Origin::Manual,
            }]
            .into();
            store.save_queue(
                Queue {
                    items,
                    current: Some(0),
                },
                SavedPlayer::default(),
            );
        }
        drop(store);
        assert!(inbox.try_iter().count() > 0);
    });
}
