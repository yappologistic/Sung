//! What the engine does with the person's music server: songs that are liked there, playlists that
//! are kept there, and the queue. None of it can be taken back, because another player may have
//! changed the same since.

use std::sync::Arc;

use sung_language::{tr, trn};
use sung_model::{
    CollectionId, Command, Edit, NoticeKind, Offer, Origin, PageRequest, Question, Source, Track,
    TrackId, View,
};
use sung_server::{Added, Change as Edited, KeptQueue, Report, Trouble};

use super::Core;
use super::library;
use crate::server::{Done, Event, Work};

/// The most songs a queue is taken over with. A page has no more rows either.
const LONGEST: usize = 5_000;

impl Core {
    /// Takes what comes back from the server.
    pub(super) fn of_server(&mut self, event: Event) {
        match event {
            Event::Link(link) => {
                if self.server.told(link) {
                    for source in [Source::Subsonic, Source::Jellyfin] {
                        self.pages.source_came(source, &self.store);
                    }
                }
            }
            Event::SignedIn(number, answer) => {
                if self.server.signed_in(number, answer) {
                    self.server_went();
                }
            }
            Event::About(number, answer) => {
                if self.server.about(number, answer) {
                    self.server_went();
                }
                self.facts_changed(|question| matches!(question, Question::Details(_)));
            }
            Event::Done(done) => self.server_done(done),
        }
    }

    /// Another server is shown now, another part of it, or none.
    pub(super) fn server_went(&mut self) {
        self.pages.show_server(self.server.shown());
        for source in [Source::Subsonic, Source::Jellyfin] {
            self.pages.source_went(source, &self.store);
        }
    }

    /// Tells others what happened to a song: the server about its own, and whoever counts what is
    /// listened to about all of them.
    pub(super) fn tell(&mut self, report: Report) {
        self.listens.tell(&report, &self.store);
        if is_there(&report.track().id.0) && self.view.settings.server_reports {
            self.server.tell(report);
        }
    }

    /// Does what concerns the server. Returns what does not.
    pub(super) fn edit_server(&mut self, edit: Edit) -> Option<Edit> {
        let (id, change) = match edit {
            Edit::Like(track, liked) if is_there(&track.id.0) => {
                self.like_there(vec![track], liked);
                return None;
            }
            Edit::LikeAll(tracks, liked) => {
                let (theirs, ours): (Vec<_>, Vec<_>) =
                    tracks.into_iter().partition(|track| is_there(&track.id.0));
                if !theirs.is_empty() {
                    self.like_there(theirs, liked);
                }
                return (!ours.is_empty()).then_some(Edit::LikeAll(ours, liked));
            }
            Edit::Rate(track, rating) => {
                // Kept here as well, for the lists that ask for stars.
                if self.server.view().rates && is_there(&track.id.0) {
                    self.server.work(Work::Rate(Arc::clone(&track), rating));
                }
                return Some(Edit::Rate(track, rating));
            }
            Edit::CreateServerPlaylist { title, tracks } => {
                self.server.work(Work::Create { title, tracks });
                return None;
            }
            Edit::RenamePlaylist { id, title } if is_there(&id.id) => (id, Edited::Rename(title)),
            Edit::DeletePlaylist(id) if is_there(&id.id) => (id, Edited::Delete),
            Edit::AddToPlaylist { id, tracks } if is_there(&id.id) => {
                let again = false;
                (id, Edited::Add { tracks, again })
            }
            Edit::AddAgain { id, tracks } if is_there(&id.id) => {
                let again = true;
                (id, Edited::Add { tracks, again })
            }
            Edit::RemoveRows { id, rows } if is_there(&id.id) => (id, Edited::Remove(rows)),
            Edit::RemoveFromPlaylist { id, index, track } if is_there(&id.id) => {
                (id, Edited::Remove(vec![(index, track)]))
            }
            Edit::MoveRows { id, rows, to } if is_there(&id.id) => (id, Edited::Move { rows, to }),
            Edit::MoveInPlaylist { id, from, to } if is_there(&id.id) => {
                // This one says only the place. Without a page there is nobody who could move it.
                let song = self.song_at(&id, from)?;
                let rows = vec![(from, song)];
                (id, Edited::Move { rows, to })
            }
            Edit::RestoreVersion { ref id, .. }
            | Edit::SetCover { ref id, .. }
            | Edit::RemoveCover(ref id)
                if is_there(&id.id) =>
            {
                self.not_changed(id, Trouble::Unable);
                return None;
            }
            other => return Some(other),
        };
        let title = self.title_there(&id);
        self.server.work(Work::Change { id, title, change });
        None
    }

    /// The song at a place in a playlist that is open.
    fn song_at(&self, id: &CollectionId, at: usize) -> Option<TrackId> {
        let page = self.pages.group(id, &self.store)?;
        let sung_model::Loadable::Ready(body) = &*page else {
            return None;
        };
        let song = crate::pages::rows(body).get(at)?;
        Some(song.id.clone())
    }

    fn title_there(&self, id: &CollectionId) -> Arc<str> {
        let title = self.server.title(id).or_else(|| {
            let page = self.pages.group(id, &self.store)?;
            let sung_model::Loadable::Ready(body) = &*page else {
                return None;
            };
            let (summary, _) = crate::pages::songs(body)?;
            Some(Arc::clone(&summary.title))
        });
        title.unwrap_or_else(|| tr!("the playlist").into())
    }

    fn like_there(&mut self, tracks: Vec<Arc<Track>>, liked: bool) {
        if !liked {
            // It may have been liked here by the app before this one, which did not tell the
            // server.
            let ours = tracks
                .iter()
                .filter(|track| self.view.library.likes(&track.id));
            let ours: Vec<_> = ours.cloned().collect();
            if !ours.is_empty() {
                self.store.edit(Edit::LikeAll(ours, false));
            }
        }
        self.server.like(tracks, liked);
    }

    /// The queue is sent to the server, for another player to go on with.
    pub(super) fn send_queue(&mut self) {
        let queue = self.queue.view();
        let Some(current) = queue.current else {
            let text = tr!("There is nothing in the queue");
            self.notices.say(NoticeKind::Problem, text);
            return;
        };
        self.server.work(Work::SendQueue(KeptQueue {
            tracks: queue
                .items
                .iter()
                .map(|item| Arc::clone(&item.track))
                .collect(),
            current,
            at: self.player.position(),
        }));
    }

    fn server_done(&mut self, done: Done) {
        let Done {
            work,
            answer,
            liked,
            queue,
            playlists,
        } = done;
        if let Some(playlists) = playlists {
            self.server.show_playlists(playlists);
        }
        match work {
            Work::Like {
                number,
                tracks,
                liked: how,
            } => {
                self.server.has_liked(number, liked);
                self.liked_there(&tracks, how, liked, answer.err());
            }
            Work::Rate(track, _) => {
                if let Err(trouble) = answer {
                    self.say_problem(tr!(
                        "Could not rate “{title}”: {why}",
                        title = track.title,
                        why = trouble
                    ));
                }
                self.facts_changed(
                    |question| matches!(question, Question::Details(id) if *id == track.id),
                );
            }
            Work::Create { title, .. } => {
                match answer {
                    Ok(added) => {
                        let text = tr!("Made “{title}” on the music server", title);
                        self.say_done(text, &added);
                    }
                    Err(trouble) => {
                        self.say_problem(tr!(
                            "Could not make “{title}”: {why}",
                            title,
                            why = trouble
                        ));
                    }
                }
                self.lists_changed(None);
            }
            Work::Change { id, title, change } => match answer {
                Ok(added) => self.changed_there(&id, &title, &change, &added),
                Err(trouble) => {
                    self.not_changed(&id, trouble);
                    // Whoever moved a row sees it where it is.
                    self.lists_changed(Some(&id));
                }
            },
            Work::SendQueue(_) => match answer {
                Ok(added) => {
                    self.say_done(tr!("Queue saved on the music server").to_owned(), &added);
                }
                Err(trouble) => {
                    self.say_problem(tr!("Could not save the queue: {why}", why = trouble));
                }
            },
            Work::TakeQueue => match (answer, queue) {
                (Ok(_), Some(queue)) if !queue.tracks.is_empty() => self.take_over(queue),
                (Ok(_), _) => {
                    let text = tr!("There is no queue on the music server").to_owned();
                    self.say_problem(text);
                }
                (Err(trouble), _) => {
                    self.say_problem(tr!("Could not get the queue: {why}", why = trouble));
                }
            },
        }
    }

    /// `done` of the songs were liked, or not liked any more, before there was trouble.
    fn liked_there(
        &mut self,
        tracks: &[Arc<Track>],
        liked: bool,
        done: usize,
        trouble: Option<Trouble>,
    ) {
        if let Some(trouble) = trouble {
            let rest = tracks.get(done..).unwrap_or_default();
            self.say_problem(match (rest, liked) {
                ([track], true) => tr!(
                    "Could not like “{title}”: {why}",
                    title = track.title,
                    why = trouble
                ),
                ([track], false) => tr!(
                    "Could not unlike “{title}”: {why}",
                    title = track.title,
                    why = trouble
                ),
                (rest, true) => tr!(
                    "Could not like {count} songs: {why}",
                    count = rest.len(),
                    why = trouble
                ),
                (rest, false) => tr!(
                    "Could not unlike {count} songs: {why}",
                    count = rest.len(),
                    why = trouble
                ),
            });
        } else if tracks.len() > 1 {
            let text = if liked {
                library::liked(tracks.len())
            } else {
                library::unliked(tracks.len())
            };
            self.notices.say(NoticeKind::Done, text);
        }
        if let Some(track) = tracks.first() {
            let is_liked = |request: &PageRequest| {
                matches!(
                    request,
                    PageRequest::Browse {
                        view: View::Liked,
                        ..
                    }
                )
            };
            self.pages.anew(track.source, is_liked, &self.store);
        }
    }

    fn changed_there(&mut self, id: &CollectionId, title: &str, change: &Edited, added: &Added) {
        match change {
            // Seen where it was done.
            Edited::Rename(_) | Edited::Move { .. } => {}
            Edited::Delete => {
                self.pages.is_gone(id);
                let text = tr!("Deleted “{title}”", title);
                self.notices.say(NoticeKind::Done, text);
            }
            Edited::Remove(rows) => {
                let text = library::removed_from(rows.len(), title);
                self.notices.say(NoticeKind::Done, text);
            }
            Edited::Add { .. } => {
                let there = added.there.len();
                let text = match (added.new, there) {
                    (0, 0) => tr!("Nothing was added to “{title}”", title),
                    (0, 1) => tr!("It is in “{title}” already", title),
                    (0, _) => tr!("They are in “{title}” already", title),
                    (1, _) => tr!("Added to “{title}”", title),
                    (new, _) => library::added_to(new, title),
                };
                let offer = (there > 0).then(|| Offer {
                    label: library::again(there),
                    command: Box::new(Command::Edit(Edit::AddAgain {
                        id: id.clone(),
                        tracks: added.there.clone(),
                    })),
                });
                let text = with_others(text, added);
                self.notices.offer(NoticeKind::Done, text, offer);
            }
        }
        self.lists_changed(Some(id));
    }

    /// Reads the playlists of the server anew where they are open, and what is in this one.
    fn lists_changed(&mut self, id: Option<&CollectionId>) {
        let Some((source, _)) = self.server.shown() else {
            return;
        };
        let is_changed = |request: &PageRequest| match request {
            PageRequest::Browse { view, .. } => *view == View::Playlists,
            PageRequest::Collection(of) => Some(of) == id,
            _ => false,
        };
        self.pages.anew(source, is_changed, &self.store);
    }

    fn take_over(&mut self, queue: KeptQueue) {
        let KeptQueue {
            mut tracks,
            current,
            at,
        } = queue;
        // The current one is among them however long it is.
        let from = current.saturating_sub(LONGEST / 2);
        tracks.drain(..from);
        tracks.truncate(LONGEST);
        let start = (current - from).min(tracks.len().saturating_sub(1));
        self.replace_queue(|queue| queue.replace(tracks, start, Origin::Manual));
        self.begin(true, at);
    }

    fn not_changed(&mut self, id: &CollectionId, trouble: Trouble) {
        let title = self.title_there(id);
        self.say_problem(tr!(
            "Could not change “{title}”: {why}",
            title,
            why = trouble
        ));
    }

    fn say_problem(&mut self, text: String) {
        self.notices.say(NoticeKind::Problem, text);
    }

    fn say_done(&mut self, text: String, added: &Added) {
        let text = with_others(text, added);
        self.notices.say(NoticeKind::Done, text);
    }
}

/// Adds how many songs were left out because they are from somewhere else.
fn with_others(text: String, added: &Added) -> String {
    match added.others {
        0 => text,
        others => {
            let left = trn!(
                others,
                "1 song is not from there",
                "{count} songs are not from there"
            );
            format!("{text}. {left}")
        }
    }
}

/// Whether something with this id is on a music server.
fn is_there(id: &str) -> bool {
    matches!(Source::of(id), Source::Subsonic | Source::Jellyfin)
}
