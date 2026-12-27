//! Songs asked for by their words or a link, by somebody who does not see a page of results.

use sung_model::{Command, Edit, Status};

use crate::rig::{Rig, current, queued, texts, track};

fn found(words: &str, queue: bool) -> Command {
    Command::PlayFound {
        words: words.into(),
        queue,
    }
}

#[test]
fn words_play_the_song_of_the_library_and_else_one_from_the_search() {
    let mut rig = Rig::new();
    rig.send(Command::Edit(Edit::Like(track("tone-1"), true)));
    rig.until(|now| now.library.liked.len() == 1);
    // The search would answer with a song called "Ton".
    rig.send(found(" ton ", false));
    rig.until_playing("tone-1");
    rig.send(found("long-7 long-8", false));
    let now = rig.until_playing("long-7");
    assert_eq!(queued(&now), ["tone-1", "long-7"]);
    // One at the end changes nothing of what plays.
    rig.send(found("long-9 long-10", true));
    let now = rig.until(|now| now.queue.items.len() == 3);
    assert_eq!(queued(&now), ["tone-1", "long-7", "long-9"]);
    assert_eq!(
        (current(&now), &now.player.status),
        ("long-7", &Status::Playing)
    );
}

#[test]
fn a_link_plays_or_queues_the_song_or_all_of_the_list() {
    let mut rig = Rig::new();
    rig.send(found("https://youtu.be/long-abcdef", false));
    rig.until_playing("long-abcdef");
    rig.send(found("https://youtu.be/long-ghijkl?si=x", true));
    let now = rig.until(|now| now.queue.items.len() == 2);
    assert_eq!(queued(&now), ["long-abcdef", "long-ghijkl"]);
    rig.send(found("https://music.youtube.com/browse/MPREb_x", true));
    let now = rig.until(|now| now.queue.items.len() == 10);
    assert_eq!(queued(&now)[2..4], ["x-0", "x-1"]);
    assert_eq!(current(&now), "long-abcdef");
    rig.send(found("https://music.youtube.com/browse/MPREb_y", false));
    let now = rig.until_playing("y-0");
    assert_eq!(now.queue.items.len(), 8);
}

/// The first hundred songs of a long list are there a second before the others.
#[test]
fn a_long_list_is_queued_whole_and_taken_back_at_once() {
    let mut rig = Rig::new();
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    rig.send(found(
        "https://music.youtube.com/playlist?list=PLlong",
        true,
    ));
    let now = rig.until(|now| now.queue.items.len() > 1);
    assert_eq!(now.queue.items.len(), 251);
    assert_eq!(queued(&now)[250], "tone-l249");
    rig.send(Command::Undo);
    rig.until(|now| now.queue.items.len() == 1);
}

#[test]
fn what_is_not_there_is_told_and_only_the_last_wish_counts() {
    let mut rig = Rig::new();
    rig.send(found(" ", false));
    let now = rig.until(|now| !now.notices.is_empty());
    assert_eq!(texts(&now), ["Could not play it: it is not available"]);
    rig.send(found("https://youtu.be/gone-aaaaaa", false));
    // The same words take the place of the notice before.
    let before = now.notices[0].id;
    rig.until(|now| now.notices.iter().any(|notice| notice.id != before));
    // The first takes a little while and the second twenty seconds, and nobody waits for them.
    rig.send(found("late-1", true));
    rig.send(found("https://youtu.be/long-abcdef", false));
    rig.until_playing("long-abcdef");
    std::thread::sleep(std::time::Duration::from_millis(1_500));
    assert_eq!(queued(&rig.now()), ["long-abcdef"]);
    rig.send(found("slow-1", false));
    rig.send(found("long-1", false));
    let now = rig.until_playing("long-1");
    assert_eq!(queued(&now), ["long-abcdef", "long-1"]);
}
