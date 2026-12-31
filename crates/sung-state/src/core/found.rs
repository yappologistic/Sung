//! Playing or queueing what an address leads to, and what words find, for somebody who does not
//! look at a page of results: a link that is opened, or an order from outside the window.

use std::sync::Arc;

use sung_catalog::{Error, Ticket};
use sung_language::tr;
use sung_model::{
    CollectionId, Command, Loadable, NoticeKind, Origin, PageRequest, Problem, SearchFilter,
    Source, Target, Track, fold,
};

use super::Core;
use crate::pages::{self, Answer, Asked};

/// The song of an address, on its way.
#[derive(Debug)]
pub(super) struct Leading {
    number: u64,
    /// Withdraws the question when dropped, which is all it is for.
    _asked: Ticket,
    queue: bool,
}

/// A group to be queued, or the results for some words, on their way.
#[derive(Debug)]
pub(super) struct Wanted {
    number: u64,
    /// Withdraws the question when dropped, which is all it is for.
    _asked: Option<Asked>,
    queue: bool,
    /// Only the first of what is found is wanted.
    first: bool,
    /// The beginning of a long group, whose rest is what is on its way.
    begun: Vec<Arc<Track>>,
}

impl Core {
    /// Plays or queues what an address leads to, or else the first song with these words. A newer
    /// wish takes the place of one that is still looked for.
    pub(super) fn play_found(&mut self, words: &str, queue: bool) {
        (self.link, self.wanted) = (None, None);
        match Target::read(words) {
            Some(Target::Song(id)) => self.play_link(&id, queue),
            Some(Target::Page(id)) if queue => self.queue_group(&id),
            Some(Target::Page(id)) => self.play_collection(&id, false),
            None => self.play_words(words.trim(), queue),
        }
    }

    /// Somebody wants music and the queue has none. It goes on with what was heard last, and what
    /// was heard before that follows, as from the first row of the history. Without a history it is
    /// the liked songs, shuffled, and without those whatever the library has. What is not to play by
    /// itself is left out, because nobody named it.
    pub(super) fn play_anything(&mut self) {
        let library = Arc::clone(&self.view.library);
        let wanted = |songs: &[Arc<Track>]| -> Vec<Arc<Track>> {
            let wanted = songs
                .iter()
                .filter(|song| !library.unwanted.leaves_out(song));
            wanted.cloned().collect()
        };
        let heard = wanted(&library.history);
        if !heard.is_empty() {
            self.replace_queue(|queue| queue.replace(heard, 0, Origin::Collection));
            return self.play_current(true);
        }
        let liked = wanted(&library.liked);
        if !liked.is_empty() {
            self.replace_queue(|queue| queue.replace_shuffled(liked, Origin::Collection));
            return self.play_current(true);
        }
        // The mixes are made of all songs there are. They lack those that were heard and are not in
        // the history any more, which a playlist may have.
        let mut groups = library.mixes.iter().chain(&*library.playlists);
        let any = groups.find_map(|group| {
            // One that cannot be read says so on its page.
            let body = self.store.collection(&group.id).ok()??;
            let songs = wanted(pages::rows(&body));
            (!songs.is_empty()).then_some(songs)
        });
        if let Some(songs) = any {
            self.replace_queue(|queue| queue.replace_shuffled(songs, Origin::Collection));
            return self.play_current(true);
        }
        if let Some(album) = library.albums.first() {
            return self.play_collection(&album.id, true);
        }
        let text = tr!("There is nothing to play yet");
        self.notices.say(NoticeKind::Problem, text);
    }

    fn play_words(&mut self, words: &str, queue: bool) {
        // Nothing would be left of signs alone, and then every song has it.
        if fold(words).trim().is_empty() {
            return self.not_played(&Problem::Unavailable);
        }
        if let Some(track) = self.pages.first_own(words) {
            return self.take(vec![track], queue);
        }
        let request = PageRequest::Search {
            query: words.into(),
            filter: SearchFilter::Songs,
        };
        self.want(&request, queue, true);
    }

    fn queue_group(&mut self, id: &CollectionId) {
        let Some(page) = self.pages.group(id, &self.store) else {
            return self.want(&PageRequest::Collection(id.clone()), true, false);
        };
        match &*page {
            Loadable::Ready(body) => {
                let songs = pages::rows(body).to_vec();
                self.queue_all(id, songs, self.pages.rest_of(id));
            }
            Loadable::Failed(problem) => self.not_played(problem),
            Loadable::Loading => {}
        }
    }

    /// Queues a group once all of it is there, so that it is one change to be taken back. `next` is
    /// where it goes on if these songs are only its beginning.
    fn queue_all(&mut self, id: &CollectionId, songs: Vec<Arc<Track>>, next: Option<Arc<str>>) {
        if songs.is_empty() || next.is_none() {
            return self.take_from(songs, true, false);
        }
        let request = PageRequest::Collection(id.clone());
        let (number, asked) = self.pages.ask(&request, next);
        self.wanted = Some(Wanted {
            number,
            _asked: asked,
            queue: true,
            first: false,
            begun: songs,
        });
    }

    fn want(&mut self, request: &PageRequest, queue: bool, first: bool) {
        let (number, asked) = self.pages.ask(request, None);
        self.wanted = Some(Wanted {
            number,
            _asked: asked,
            queue,
            first,
            begun: Vec::new(),
        });
    }

    /// Takes an answer if it is the one that is waited for here, and hands on any other.
    pub(super) fn found(&mut self, number: u64, answer: Answer) -> Option<Answer> {
        if self
            .wanted
            .as_ref()
            .is_none_or(|wanted| wanted.number != number)
        {
            return Some(answer);
        }
        match answer {
            // All of it follows.
            Ok(found) if !found.is_last => {}
            Ok(found) => {
                let wanted = self.wanted.take()?;
                let group = pages::songs(&found.body).filter(|_| wanted.queue && !wanted.first);
                let id = group.map(|(summary, _)| summary.id.clone());
                let mut songs = wanted.begun;
                songs.extend_from_slice(pages::rows(&found.body));
                match id {
                    Some(id) => self.queue_all(&id, songs, found.next),
                    None => self.take_from(songs, wanted.queue, wanted.first),
                }
            }
            Err(problem) => {
                let begun = self.wanted.take().map(|wanted| wanted.begun);
                match begun.filter(|songs| !songs.is_empty()) {
                    Some(songs) => {
                        self.take(songs, true);
                        self.no_more(&problem);
                    }
                    None => self.not_played(&problem),
                }
            }
        }
        None
    }

    fn take_from(&mut self, mut songs: Vec<Arc<Track>>, queue: bool, first: bool) {
        if first {
            songs.truncate(1);
        }
        if songs.is_empty() {
            let text = if first {
                tr!("Nothing was found")
            } else {
                tr!("There are no songs in it")
            };
            self.notices.say(NoticeKind::Problem, text);
            return;
        }
        self.take(songs, queue);
    }

    fn take(&mut self, songs: Vec<Arc<Track>>, queue: bool) {
        if queue {
            self.command(Command::Enqueue(songs));
        } else if let Some(track) = songs.into_iter().next() {
            self.play_now(track);
        }
    }

    pub(super) fn play_link(&mut self, id: &Arc<str>, queue: bool) {
        self.link = None;
        if let Some(track) = self.pages.song(id) {
            return self.take(vec![track], queue);
        }
        if Source::of(id) != Source::YouTube {
            return self.not_played(&Problem::Unavailable);
        }
        let (number, asked) = self.pages.ask_song(id);
        self.link = Some(Leading {
            number,
            _asked: asked,
            queue,
        });
    }

    /// Takes the song a link led to.
    pub(super) fn linked(&mut self, number: u64, answer: Result<Arc<Track>, Error>) {
        let Some(link) = self.link.take_if(|link| link.number == number) else {
            return;
        };
        match answer {
            Ok(track) => self.take(vec![track], link.queue),
            Err(error) => self.not_played(&error.into()),
        }
    }
}
