//! What the engine does with the person's own music: edits, what can be taken back, queues that
//! were put away, and files that come and go.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sung_language::{tr, trn};
use sung_model::{
    Clearing, CollectionId, Command, Edit, Fact, Library, Loadable, NotForMe, NoticeKind, Offer,
    Origin, OwnTone, Problem, Question, Setting, Shape, Tags, Track, TrackId, Unwanted,
};
use sung_store::{Brought, Edited, Event, Marks, SavedSession, Songs, What};

use super::{Core, copied};
use crate::errands::Done;
use crate::facts::Known;
use crate::local;
use crate::pages;
use crate::queue::{Removed, Renewed};
use crate::renew;
use crate::server::Work;
use crate::undo::Change;

/// Notes in a library that something is left out, or no longer. Returns whether there was room.
fn avoid_in(library: &mut Arc<Library>, what: &Unwanted, avoided: bool) -> bool {
    let unwanted = library.unwanted.with(what, avoided);
    let has_room = unwanted.is_some();
    if let Some(unwanted) = unwanted {
        Arc::make_mut(library).unwanted = Arc::new(unwanted);
    }
    has_room
}

impl Core {
    /// Takes what came of a write.
    pub(super) fn stored(&mut self, event: Event) {
        match event {
            Event::Library(library, songs) => self.library_changed(library, songs),
            Event::Playlist(playlist) => {
                let id = playlist.summary.id.clone();
                self.pages.playlist_changed(playlist);
                self.facts_changed(|question| {
                    matches!(question, Question::Versions(of) | Question::Untidy(of) if *of == id)
                });
            }
            Event::Edited(edited) => self.edited(edited),
            Event::Counted => self.facts_changed(|question| {
                matches!(
                    question,
                    Question::Statistics(_)
                        | Question::Calendar
                        | Question::Details(_)
                        | Question::Table
                )
            }),
            Event::Imported(report) => {
                self.notices.say(NoticeKind::Done, copied(&report));
            }
            Event::Exported(file) => {
                let text = tr!("Library saved as “{file}”", file = file_name(&file));
                self.notices.say(NoticeKind::Done, text);
            }
            Event::Brought(brought) => self.brought(brought),
            Event::Files(files) => {
                self.local.folders_are(&files);
                let mut sources = (*self.view.sources).clone();
                sources.files = *files;
                sources.files.scan = self.local.scan();
                self.view.sources = Arc::new(sources);
                self.pages.files_changed(&self.store);
                self.facts_changed(|question| {
                    matches!(question, Question::Untidy(_) | Question::Table)
                });
            }
            Event::Renewed(songs) => {
                let songs: Renewed = songs
                    .into_iter()
                    .map(|song| (song.id.clone(), song))
                    .collect();
                self.describe(&songs);
                self.facts_changed(|question| match question {
                    Question::Details(id) => songs.contains_key(id),
                    question => *question == Question::Table,
                });
            }
            Event::KeptSettings(all) => self.view.kept_settings = all,
            Event::Failed(text) => {
                // It may have been one of these, and then it is not to come.
                self.avoiding.clear();
                self.notices.say(NoticeKind::Problem, text);
            }
        }
    }

    fn library_changed(&mut self, mut library: Arc<Library>, songs: Songs) {
        // It may be from before a change that was asked for since.
        self.avoiding
            .retain(|(what, avoided)| library.unwanted.holds(what) != *avoided);
        for (what, avoided) in &self.avoiding {
            avoid_in(&mut library, what, *avoided);
        }
        self.view.library = Arc::clone(&library);
        self.pages.library_changed(library, songs, &self.store);
        self.facts_changed(|question| {
            matches!(
                question,
                Question::Details(_) | Question::Untidy(_) | Question::Table
            )
        });
    }

    /// Changes the library. What is said about it comes when it is done.
    pub(super) fn edit(&mut self, edit: Edit) {
        let Some(edit) = self.edit_server(edit) else {
            return;
        };
        match edit {
            Edit::DeletePlaylist(id) => {
                let mut playlists = self.view.library.playlists.iter();
                let Some(playlist) = playlists.find(|playlist| playlist.id == id) else {
                    return;
                };
                let text = tr!("Deleted “{title}”", title = playlist.title);
                let notice = self.notices.say(NoticeKind::Undoable, text);
                self.undo.push(Change::Playlist(id.clone()), Some(notice));
                self.store.edit(Edit::DeletePlaylist(id));
            }
            Edit::SetCover { id, file, crop } => self.errands.cover(id, file, crop),
            Edit::Avoid(what, avoided) => self.avoid(what, avoided),
            edit => self.store.edit(edit),
        }
    }

    /// Leaves a song or an artist out of what plays by itself, or lets it back in. What waits in the
    /// queue without anybody having put it there goes, and so does such a song that plays now.
    fn avoid(&mut self, what: Unwanted, avoided: bool) {
        if what.key().is_none() {
            // Somebody without a name could be anybody.
            return;
        }
        let name = Arc::clone(what.name());
        self.store.edit(Edit::Avoid(what.clone(), avoided));
        // It counts at once. The library says so only when it is written, and a radio is quicker.
        let has_room = avoid_in(&mut self.view.library, &what, avoided);
        if has_room {
            self.avoiding.retain(|(other, _)| other.key() != what.key());
            self.avoiding.push((what.clone(), avoided));
        }
        // Without room the library says so.
        if !avoided || !has_room {
            return;
        }
        let text = tr!("“{name}” will not play by itself any more", name);
        let notice = self.notices.say(NoticeKind::Undoable, text);
        let goes = NotForMe::new(vec![what.clone()]);
        self.undo.push(Change::Avoided(what), Some(notice));
        let view = self.queue.view();
        let by_itself = view
            .items
            .iter()
            .filter(|item| item.origin == Origin::Autoplay && goes.leaves_out(&item.track));
        let keys: HashSet<u64> = by_itself.map(|item| item.key).collect();
        match self.queue.remove(&keys) {
            Removed::Nothing | Removed::Other => {}
            Removed::Current => self.settle(),
            Removed::Last => {
                // The radio goes on with others. It may ask about a song it has asked about before,
                // and what it asked about the one that goes does not count any more.
                if !self.radio.is_by_name() {
                    self.radio.cancel();
                }
                self.finish_queue();
            }
        }
    }

    fn edited(&mut self, edited: Edited) {
        let Edited {
            id,
            title,
            what,
            version,
        } = edited;
        let text = match &what {
            What::Added { songs: 0, there } => {
                let there = there.len();
                let text = if there == 1 {
                    tr!("It is in “{title}” already", title)
                } else {
                    tr!("They are in “{title}” already", title)
                };
                (there > 0).then_some(text)
            }
            What::Added { songs: 1, .. } => Some(tr!("Added to “{title}”", title)),
            What::Added { songs, .. } => Some(added_to(*songs, &title)),
            // Nothing, or seen where it was done.
            What::Removed(0) | What::Moved | What::Renamed | What::Covered | What::Smart(_) => None,
            What::Removed(songs) => Some(removed_from(*songs, &title)),
            What::Restored => Some(tr!("“{title}” is as it was before", title)),
            What::Liked(songs) => (*songs > 0).then(|| liked(*songs)),
            What::Unliked(songs) => (!songs.is_empty()).then(|| unliked(songs.len())),
        };
        let change = match (&what, version) {
            (What::Smart(before), _) => Some(Change::Smart(before.clone())),
            (What::Unliked(songs), _) if !songs.is_empty() => Some(Change::Unliked(songs.clone())),
            (_, Some(version)) => Some(Change::Edit(id.clone(), version)),
            _ => None,
        };
        let offer = match what {
            What::Added { there, .. } if !there.is_empty() => Some(Offer {
                label: again(there.len()),
                command: Box::new(Command::Edit(Edit::AddAgain { id, tracks: there })),
            }),
            _ => None,
        };
        let notice = text.map(|text| {
            let kind = if change.is_some() {
                NoticeKind::Undoable
            } else {
                NoticeKind::Done
            };
            self.notices.offer(kind, text, offer)
        });
        if let Some(change) = change {
            self.undo.push(change, notice);
        }
    }

    /// Takes back a change to the library.
    pub(super) fn take_back_edit(&mut self, change: Change) {
        match change {
            Change::Playlist(id) => self.store.undelete(id),
            Change::Edit(id, version) => self.store.take_back(id, version),
            Change::Smart(before) => self.store.restore_smart(before),
            Change::Unliked(songs) => self.store.like_again(songs),
            Change::Avoided(what) => self.avoid(what, false),
            Change::Files(ids) => self.store.hide_files(ids, false),
            Change::Tone(OwnTone { name, tone }) => {
                self.set(Setting::Sound(Shape::Keep(name, tone)));
            }
            Change::Settings(before) => self.take_settings((*before).clone()),
            Change::Queue { .. } => {}
        }
    }

    fn brought(&mut self, brought: Brought) {
        self.take_settings(brought.settings);
        let before = self.follows.count();
        for group in brought.follows {
            if self.follows.follow(group, true) {
                break;
            }
        }
        let is_more = self.follows.count() > before;
        if is_more {
            self.keep_follows();
        }
        let text = match (brought.liked, brought.playlists) {
            (0, 0) if is_more => tr!("Added whom you follow").to_owned(),
            (0, 0) => tr!("Everything in it was here already").to_owned(),
            (liked, playlists) => tr!(
                "Added {songs} and {playlists}",
                songs = trn!(liked, "1 liked song", "{count} liked songs"),
                playlists = trn!(playlists, "1 playlist", "{count} playlists")
            ),
        };
        self.notices.say(NoticeKind::Done, text);
    }

    /// The commands about the library that are not an [`Edit`]: all that `command` leaves over.
    pub(super) fn keep(&mut self, command: Command) {
        match command {
            Command::ClearSearches => {
                self.searched = None;
                self.store.clear_searches();
            }
            Command::ForgetSearch(words) => {
                if self.searched.as_ref() == Some(&words) {
                    self.searched = None;
                }
                self.store.forget_search(words);
            }
            Command::Clear(what) => self.clear(what),
            Command::Ask(question) => {
                let known = self.knows();
                self.facts.ask(&question, known);
            }
            Command::Unask(question) => self.facts.unask(&question),
            Command::SaveSession(name) => {
                if let Some(session) = self.session() {
                    self.store.save_session(name, session);
                }
            }
            Command::UpdateSession(id) => {
                if let Some(session) = self.session() {
                    self.store.update_session(id, session);
                }
            }
            Command::OpenSession(id) => self.open_session(id),
            Command::RenameSession(id, name) => self.store.rename_session(id, name),
            Command::DeleteSession(id) => self.store.delete_session(id),
            Command::Export(file) => {
                self.store.export(file, Arc::clone(&self.view.settings));
            }
            Command::Import(file) => {
                self.store.import(file, Arc::clone(&self.view.settings));
            }
            Command::ExportPlaylist { id, file } => self.export_playlist(&id, file),
            Command::ImportPlaylist(file) => self.errands.read_list(file, self.pages.songs()),
            Command::ImportOld(directory) => self.store.import_old(directory),
            Command::Renew => {
                let begun = self.renewal.begin();
                self.refuse(begun);
            }
            Command::PlayLink(id) => self.play_link(&id, false),
            Command::PlayFound { words, queue } => self.play_found(&words, queue),
            Command::AddFolder(path) => self.local.add(vec![path]),
            Command::AddFiles(paths) => self.local.add(paths),
            Command::RemoveFolder(path) => {
                self.local.let_go();
                self.store.remove_folder(path);
                self.local.go_on();
            }
            Command::Rescan => self.local.look(true),
            Command::StopScan => self.local.stop(),
            Command::Locate { id, file } => self.local.locate(id, file),
            Command::ForgetFiles(ids) => self.forget_files(ids),
            Command::ConnectServer {
                source,
                address,
                user,
                password,
            } => self
                .server
                .choose(source, &address, &user, password.as_ref()),
            Command::DisconnectServer => {
                self.server.forget();
                self.server_went();
            }
            Command::ChooseServerFolder(folder) => {
                if self.server.choose_folder(folder) {
                    self.server_went();
                }
            }
            Command::SendQueue => self.send_queue(),
            Command::TakeQueue => self.server.work(Work::TakeQueue),
            Command::ConnectListens { address, token } => {
                self.listens.choose(address.as_deref(), token.as_ref());
            }
            Command::DisconnectListens => self.listens.forget(&self.store),
            Command::SendListens => self.listens.send_now(),
            Command::UseCookies(file) => self.errands.read_cookies(file),
            Command::ForgetCookies => {
                let done = self.cookies.forget();
                self.refuse(done);
            }
            Command::MoveCover(track, choice) => {
                let done = self.films.choose(track, choice, &self.store);
                self.refuse(done);
            }
            Command::UseLyrics { track, file } => {
                let done = self.words.choose(track, file);
                self.refuse(done);
            }
            Command::TakeLyrics(track, text) => {
                let online = self.view.settings.online_lyrics;
                self.words.take(&track.id, &text, online, &self.store);
            }
            Command::ForgetLyrics(id) => {
                let online = self.view.settings.online_lyrics;
                self.words.forget(&id, online, &self.store);
            }
            Command::ShiftLyrics(id, by) => self.words.set_shift(id, by, &self.store),
            Command::RetryLyrics => {
                let online = self.view.settings.online_lyrics;
                self.words.retry(online, &self.store);
            }
            command => debug_assert!(false, "nobody does {command:?}"),
        }
    }

    /// Shows songs as they are described now, wherever they are.
    fn describe(&mut self, songs: &Renewed) {
        self.queue.renew(songs);
        self.undo.renew(songs);
        self.player.renew(songs);
        self.pages.renew(songs);
    }

    /// Shows a song with a better cover, if one was found.
    pub(super) fn renew(&mut self, song: Option<Arc<Track>>) {
        if let Some(song) = song {
            self.describe(&Renewed::from([(song.id.clone(), song)]));
        }
    }

    /// Says why something was not done.
    pub(super) fn refuse(&mut self, done: Result<(), String>) {
        if let Err(why) = done {
            self.notices.say(NoticeKind::Problem, why);
        }
    }

    fn clear(&mut self, what: Clearing) {
        match what {
            Clearing::History => self.store.clear_history(),
            Clearing::Statistics => self.store.clear_statistics(),
            Clearing::Songs => {
                let songs = Arc::clone(self.player.songs().cache());
                self.errands.empty(songs);
            }
            Clearing::Pictures => {
                let pictures = Arc::clone(self.art.cache());
                self.errands.empty(pictures);
                self.errands.empty(Arc::clone(self.films.cache()));
            }
        }
    }

    // Queues that were put away.

    /// The queue as it is now, to be put away. `None` for an empty one.
    fn session(&self) -> Option<SavedSession> {
        let queue = self.queue.view();
        queue.current?;
        Some(SavedSession {
            queue,
            player: self.saved_player(),
            speed: self.view.settings.speed,
            autoplay: self.view.settings.autoplay,
        })
    }

    fn open_session(&mut self, id: u64) {
        let session = match self.store.session(id) {
            Ok(Some(session)) if session.queue.current.is_some() => session,
            Ok(_) => return,
            Err(error) => {
                self.notices.say(NoticeKind::Problem, error.to_string());
                return;
            }
        };
        let at = session.player.position;
        self.replace_queue(|queue| {
            queue.take_over(
                &session.queue,
                session.player.unshuffled.as_deref(),
                session.player.repeat,
            );
        });
        self.set(Setting::Speed(session.speed));
        self.set(Setting::Autoplay(session.autoplay));
        self.begin(true, at);
    }

    // Files.

    /// Takes what is said by the search for music files.
    pub(super) fn files(&mut self, event: local::Event) {
        match event {
            local::Event::Step(number, step) => {
                let songs = self.local.step(number, step);
                if !songs.is_empty() {
                    self.store.keep_files(songs);
                }
            }
            local::Event::Done(number, outcome) => {
                let ended = self.local.done(number, *outcome);
                for folder in ended.folders {
                    self.store.add_folder(folder);
                }
                if let Some(marks) = ended.marks.filter(|marks| self.is_news(marks)) {
                    self.store.mark_files(marks);
                }
                if let Some((text, is_problem)) = ended.text {
                    let kind = if is_problem {
                        NoticeKind::Problem
                    } else {
                        NoticeKind::Done
                    };
                    self.notices.say(kind, text);
                }
            }
            local::Event::Changed => self.local.look(false),
        }
    }

    /// Whether the library does not know this yet. Mostly nothing has happened.
    fn is_news(&self, marks: &Marks) -> bool {
        let absent = self.view.sources.files.folders.iter();
        let mut absent: Vec<_> = absent.filter(|folder| !folder.is_there).collect();
        absent.retain(|folder| !marks.absent.iter().any(|path| *path == *folder.path));
        let is_absent = |path: &PathBuf| {
            let mut folders = self.view.sources.files.folders.iter();
            folders.any(|folder| *folder.path == **path && !folder.is_there)
        };
        !marks.gone.is_empty()
            || !marks.back.is_empty()
            || !absent.is_empty()
            || !marks.absent.iter().all(is_absent)
    }

    fn forget_files(&mut self, ids: Vec<TrackId>) {
        if ids.is_empty() {
            return;
        }
        let text = trn!(
            ids.len(),
            "Removed 1 song from your files",
            "Removed {count} songs from your files"
        );
        let notice = self.notices.say(NoticeKind::Undoable, text);
        self.undo.push(Change::Files(ids.clone()), Some(notice));
        self.store.hide_files(ids, true);
    }

    fn export_playlist(&mut self, id: &CollectionId, file: PathBuf) {
        let page = self.pages.group(id, &self.store);
        let songs = page.as_deref().and_then(|page| match page {
            Loadable::Ready(body) => pages::songs(body),
            _ => None,
        });
        if let Some((summary, songs)) = songs {
            self.errands
                .write_list(file, Arc::clone(&summary.title), Arc::clone(songs));
        }
    }

    /// Takes what came of an errand.
    pub(super) fn errand(&mut self, done: Done) {
        match done {
            Done::Cover(id, Ok(file)) => self.store.edit(Edit::SetCover {
                id,
                file,
                crop: sung_model::Crop::default(),
            }),
            Done::Cover(_, Err(text)) | Done::Failed(text) => {
                self.notices.say(NoticeKind::Problem, text);
            }
            Done::Cookies(text) => {
                let done = self.cookies.take(&text);
                self.refuse(done);
            }
            Done::Emptied => {
                self.facts_changed(|question| {
                    matches!(question, Question::Storage | Question::Details(_))
                });
            }
            Done::Trimmed => self.facts_changed(|question| *question == Question::Storage),
            Done::Written { file, left_out } => {
                let mut text = tr!("Playlist saved as “{file}”", file = file_name(&file));
                if left_out > 0 {
                    text.push_str(". ");
                    text.push_str(&trn!(
                        left_out,
                        "1 song is not a file on this computer",
                        "{count} songs are not files on this computer"
                    ));
                }
                self.notices.say(NoticeKind::Done, text);
            }
            Done::Read(list) => {
                if list.songs.is_empty() {
                    let text = tr!("There are no music files of this computer in it");
                    self.notices.say(NoticeKind::Problem, text);
                    return;
                }
                let mut text = trn!(
                    list.songs.len(),
                    "Added “{title}” with 1 song",
                    "Added “{title}” with {count} songs",
                    title = list.title
                );
                if list.left_out > 0 {
                    text.push_str(". ");
                    text.push_str(&trn!(
                        list.left_out,
                        "1 song could not be found",
                        "{count} songs could not be found"
                    ));
                }
                self.keep_tags(list.tags);
                self.store.edit(Edit::CreatePlaylist {
                    title: list.title,
                    tracks: list.songs,
                });
                self.notices.say(NoticeKind::Done, text);
            }
        }
    }

    /// Takes what came of looking for newer libraries.
    pub(super) fn renewed(&mut self, done: Result<renew::Renewed, String>) {
        let (fetched, kind, text) = match done {
            Ok(renew::Renewed::Newest(version)) => {
                let text = tr!("yt-dlp {version} is the newest there is", version);
                (None, NoticeKind::Done, text)
            }
            Ok(renew::Renewed::Fetched { folder, version }) => {
                let text = tr!("yt-dlp {version} is ready", version);
                (Some(folder), NoticeKind::Done, text)
            }
            Err(why) => {
                let text = tr!("The newest yt-dlp could not be fetched: {why}", why);
                (None, NoticeKind::Problem, text)
            }
        };
        self.renewal.done(fetched.as_deref());
        if let Some(fetched) = fetched {
            self.facts.renewed(fetched);
            self.facts_changed(|question| *question == Question::Needs);
        }
        self.notices.say(kind, text);
    }

    pub(super) fn keep_tags(&self, tags: Vec<(TrackId, Tags)>) {
        if !tags.is_empty() {
            self.store.keep_tags(tags);
        }
    }

    /// Plays a song between the current one and what follows it.
    pub(super) fn play_now(&mut self, track: Arc<Track>) {
        self.keep_search();
        let (before, at) = (self.queue.save(), self.player.position());
        self.queue.play_now(track);
        self.undo.push(Change::Queue { before, at }, None);
        self.play_current(true);
    }

    // Answers.

    /// Answers again what may be different now.
    pub(super) fn facts_changed(&mut self, is_changed: impl Fn(&Question) -> bool) {
        if self.facts.is_empty() {
            return;
        }
        let known = self.knows();
        self.facts.changed(is_changed, known);
    }

    /// Takes an answer of [`Facts`](crate::facts::Facts).
    pub(super) fn fact(&mut self, number: u64, answer: Result<Fact, Problem>) {
        let known = self.knows();
        self.facts.arrived(number, answer, known);
    }

    /// What is known here about a song: by the queue, a page or the library, whichever has it.
    fn knows(&mut self) -> impl Fn(&TrackId) -> Known + use<> {
        let queue = self.queue.view().items;
        let pages = self.pages.view();
        let songs = self.pages.songs();
        let played = self.player.track().cloned();
        let trims = self.player.trims();
        let stars = Arc::clone(&self.view.library.stars);
        let cache = Arc::clone(self.player.songs().cache());
        move |id| {
            let is_it = |track: &&Arc<Track>| track.id == *id;
            let open = pages.values().filter_map(|page| match &**page {
                Loadable::Ready(body) => Some(pages::rows(body)),
                _ => None,
            });
            let track = played
                .iter()
                .find(is_it)
                .or_else(|| queue.iter().map(|item| &item.track).find(is_it))
                .or_else(|| songs.iter().find(is_it))
                .or_else(|| open.flatten().find(is_it));
            let trim = trims.iter().find(|(other, _)| other == id);
            Known {
                track: track.cloned(),
                stars: stars.get(id).copied(),
                trim: trim.map_or(0.0, |(_, trim)| *trim),
                kept: crate::fetch::kept(&cache, id),
            }
        }
    }
}

/// Says that so many songs were added to a playlist.
pub(super) fn added_to(songs: usize, title: &str) -> String {
    trn!(
        songs,
        "Added 1 song to “{title}”",
        "Added {count} songs to “{title}”",
        title
    )
}

/// Says that so many songs were taken out of one.
pub(super) fn removed_from(songs: usize, title: &str) -> String {
    trn!(
        songs,
        "Removed 1 song from “{title}”",
        "Removed {count} songs from “{title}”",
        title
    )
}

/// Says that so many songs were liked.
pub(super) fn liked(songs: usize) -> String {
    trn!(songs, "Liked 1 song", "Liked {count} songs")
}

/// Says that so many songs are not liked any more.
pub(super) fn unliked(songs: usize) -> String {
    trn!(
        songs,
        "Removed 1 song from Liked songs",
        "Removed {count} songs from Liked songs"
    )
}

/// The button that adds songs a playlist has already.
pub(super) fn again(songs: usize) -> Arc<str> {
    match songs {
        1 => tr!("Add again").into(),
        songs => tr!("Add {count} again", count = songs).into(),
    }
}

fn file_name(file: &Path) -> String {
    let name = file.file_name().unwrap_or(file.as_os_str());
    name.to_string_lossy().into_owned()
}
