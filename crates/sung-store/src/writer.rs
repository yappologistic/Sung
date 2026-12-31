//! The one thread that writes.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime};

use rusqlite::{Connection, params};
use sung_language::tr;
use sung_model::{
    Collection, CollectionId, Edit, Queue, QueueItem, Settings, Smart, Tags, Track, TrackId,
};

use crate::library::Kept;
use crate::settings::{Earlier, SettingsFile};
use crate::{
    Edges, Event, KnownFile, Loudness, Marks, OwnFile, Play, SavedPlayer, SavedSession, StoreError,
    files, import, library, loudness, millis, playlists, schema, sessions, share, tags, tracks,
};

/// Something to write.
#[derive(Debug)]
pub(crate) enum Job {
    Edit(Edit),
    Undelete(CollectionId),
    TakeBack(CollectionId, u64),
    LikeAgain(Vec<(Arc<Track>, i64)>),
    RestoreSmart(Smart),
    SaveSession(Option<u64>, Option<Arc<str>>, Box<SavedSession>),
    RenameSession(u64, Arc<str>),
    DeleteSession(u64),
    Tags(Vec<(TrackId, Tags)>),
    AddFolder(PathBuf),
    RemoveFolder(PathBuf),
    KeepFiles(Vec<OwnFile>),
    MarkFiles(Marks),
    HideFiles(Vec<TrackId>, bool),
    KnownFiles(Sender<Result<Vec<KnownFile>, StoreError>>),
    Export(PathBuf, Arc<Settings>),
    Bring(PathBuf, Arc<Settings>),
    Played(Play),
    Opened(Collection),
    Searched(Arc<str>),
    ForgetSearch(Arc<str>),
    ClearSearches,
    ClearHistory,
    ClearStatistics,
    Queue(Queue, SavedPlayer),
    Player(SavedPlayer),
    Words(TrackId, Option<String>),
    Shift(TrackId, i32),
    /// Something small under this name, which replaces what was there.
    Note(&'static str, serde_json::Value),
    Settings(Settings),
    KeepSettings(Arc<Settings>),
    Import(PathBuf),
    Loudness(TrackId, Loudness),
    Edges(TrackId, Edges),
}

pub(crate) struct Writer {
    pub(crate) connection: Connection,
    pub(crate) settings: SettingsFile,
    pub(crate) earlier: Earlier,
    /// Holds the pictures of the person's own.
    pub(crate) covers: PathBuf,
    pub(crate) kept: Kept,
    /// The queue that is on the disk, if this wrote it.
    pub(crate) saved: Option<SavedQueue>,
    pub(crate) changed: Box<dyn Fn(Event) + Send>,
    /// When the library is to be read again at the latest. See [`REST`].
    pub(crate) owed: Option<Instant>,
    /// How long that took the last time.
    pub(crate) took: Duration,
}

/// What of the queue is known to be on the disk, so that only what is another is written. Its rows
/// are those the engine has as well.
#[derive(Debug)]
pub(crate) struct SavedQueue {
    items: Arc<[QueueItem]>,
    order: Option<Vec<u64>>,
}

/// Songs of files arrive in hundreds of portions. The library is not read again after each of
/// them, but once this many times as long as it took has passed: at most a tenth of the time goes
/// into it, however large it is.
const REST: u32 = 9;
/// The most files that are written in one step. If it fails, none of them is there.
const TOGETHER: usize = 5_000;

impl Writer {
    /// Works until every sender is gone and nothing is waiting.
    pub(crate) fn run(mut self, inbox: &Receiver<Job>) {
        // Not before the library is read, which the window waits for.
        if let Err(error) = self.connection.execute_batch(schema::TIDY) {
            (self.changed)(Event::Failed(StoreError::from(error).unsaved()));
        }
        // Neither is worth a word to anybody if it does not work.
        let _ = playlists::drop_covers(&self.connection, &self.covers);
        loop {
            let first = match self.owed {
                None => inbox.recv().map_err(RecvTimeoutError::from),
                Some(at) => inbox.recv_timeout(at.saturating_duration_since(Instant::now())),
            };
            let first = match first {
                Ok(first) => first,
                Err(RecvTimeoutError::Timeout) => {
                    if let Err(error) = self.publish() {
                        (self.changed)(Event::Failed(error.unsaved()));
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            };
            // Dragging the volume or skipping through a queue sends many states of which only
            // the last matters.
            let mut waiting: Vec<Job> = std::iter::once(first).chain(inbox.try_iter()).collect();
            drop_superseded(&mut waiting);
            for job in waiting {
                if let Err(error) = self.work(job) {
                    (self.changed)(Event::Failed(error.unsaved()));
                }
            }
        }
    }

    fn work(&mut self, job: Job) -> Result<(), StoreError> {
        match job {
            Job::Settings(settings) => return self.settings.save(&settings),
            Job::KeepSettings(settings) => {
                let now = u64::try_from(millis(SystemTime::now())).unwrap_or_default();
                let all = self.earlier.keep(&settings, now)?;
                (self.changed)(Event::KeptSettings(all.into()));
                return Ok(());
            }
            Job::Queue(queue, player) => return self.save_queue(&queue, player),
            Job::Player(player) => return self.save_player(player),
            Job::Words(id, text) => {
                let text = text.as_deref();
                if !self.change(|change| library::put_words(change, &id, text))? {
                    let full =
                        tr!("The lyrics you chose take 8 MB, which is all there is for them");
                    (self.changed)(Event::Failed(full.to_owned()));
                }
                return Ok(());
            }
            Job::Shift(id, by) => return library::put_shift(&self.connection, &id, by),
            Job::Note(name, value) => return set_note(&self.connection, name, &value),
            Job::Loudness(id, value) => return loudness::write(&mut self.connection, &id, value),
            Job::Edges(id, value) => {
                return loudness::write_edges(&mut self.connection, &id, value);
            }
            Job::Import(directory) => {
                // It brings a queue.
                self.saved = None;
                let report = import::run(&mut self.connection, &directory)?;
                self.publish()?;
                (self.changed)(Event::Imported(report));
                self.tell_files()?;
                (self.changed)(Event::Counted);
                return Ok(());
            }
            Job::Export(file, settings) => {
                share::export(&self.connection, &settings, &file)?;
                (self.changed)(Event::Exported(file));
                return Ok(());
            }
            Job::Bring(file, settings) => {
                let brought = share::import(&mut self.connection, &settings, &file)?;
                self.publish()?;
                self.tell_files()?;
                (self.changed)(Event::Brought(brought));
                return Ok(());
            }
            Job::Edit(edit) => self.edit(|change| playlists::apply(change, &edit))?,
            Job::TakeBack(id, version) => {
                self.edit(|change| playlists::take_back(change, &id, version))?;
            }
            Job::Undelete(id) => playlists::set_deleted(&self.connection, &id, false)?,
            Job::LikeAgain(songs) => self.change(|change| playlists::like_again(change, &songs))?,
            Job::RestoreSmart(smart) => {
                self.change(|change| {
                    playlists::save_smart(change, Some(&smart.id), &smart.title, &smart.rules)
                })?;
            }
            Job::SaveSession(replaces, name, session) => {
                self.change(|change| sessions::save(change, replaces, name.as_deref(), &session))?;
            }
            Job::RenameSession(id, name) => sessions::rename(&self.connection, id, &name)?,
            Job::DeleteSession(id) => sessions::delete(&self.connection, id)?,
            Job::Tags(tags) => self.change(|change| tags::put(change, &tags))?,
            Job::AddFolder(path) => {
                self.change(|change| files::add_folder(change, &path))?;
                self.tell_files()?;
            }
            Job::RemoveFolder(path) => {
                self.change(|change| files::remove_folder(change, &path))?;
                self.tell_files()?;
            }
            Job::KeepFiles(found) => {
                let changed = self.change(|change| files::put(change, &found))?;
                if !changed.is_empty() {
                    self.kept.own.lock().fall_behind(&changed);
                    (self.changed)(Event::Renewed(changed));
                }
                self.tell_files()?;
                self.owed.get_or_insert(Instant::now() + self.took * REST);
                return Ok(());
            }
            Job::MarkFiles(marks) => {
                self.change(|change| files::mark(change, &marks))?;
                self.tell_files()?;
            }
            Job::KnownFiles(answer) => {
                let _ = answer.send(files::known(&self.connection));
                return Ok(());
            }
            Job::HideFiles(ids, hide) => {
                self.change(|change| files::hide(change, &ids, hide))?;
                self.tell_files()?;
            }
            Job::Played(play) => {
                let change = self.connection.transaction()?;
                tracks::put(&change, &play.track)?;
                change.execute(
                    "INSERT OR REPLACE INTO play (track_id, at, listened, finished)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![
                        &*play.track.id.0,
                        millis(play.at),
                        i64::try_from(play.listened.as_millis()).unwrap_or(i64::MAX),
                        play.finished
                    ],
                )?;
                change.commit()?;
                (self.changed)(Event::Counted);
            }
            Job::Opened(collection) => {
                self.connection.execute(
                    "INSERT OR REPLACE INTO recent (id, at, body) VALUES (?1, ?2, ?3)",
                    params![
                        import::recent_key(&collection.id),
                        millis(SystemTime::now()),
                        serde_json::to_string(&collection)?
                    ],
                )?;
            }
            Job::Searched(query) => {
                self.connection.execute(
                    "INSERT OR REPLACE INTO search (query, at) VALUES (?1, ?2)",
                    params![&*query, millis(SystemTime::now())],
                )?;
            }
            Job::ForgetSearch(query) => {
                self.connection
                    .execute("DELETE FROM search WHERE query = ?1", [&*query])?;
            }
            Job::ClearSearches => {
                self.connection.execute("DELETE FROM search", [])?;
            }
            Job::ClearHistory => {
                self.change(|change| {
                    change.execute("DELETE FROM recent", [])?;
                    forget(change, library::FORGOTTEN)
                })?;
                (self.changed)(Event::Counted);
            }
            Job::ClearStatistics => {
                self.change(|change| {
                    change.execute("DELETE FROM play_day", [])?;
                    forget(change, library::COUNTED)
                })?;
                (self.changed)(Event::Counted);
            }
        }
        self.publish()
    }

    /// Does several things to the library that only make sense together.
    fn change<T>(
        &mut self,
        work: impl FnOnce(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let change = self.connection.transaction()?;
        let made = work(&change)?;
        change.commit()?;
        Ok(made)
    }

    fn edit(
        &mut self,
        work: impl FnOnce(&Connection) -> Result<playlists::Done, StoreError>,
    ) -> Result<(), StoreError> {
        let done = self.change(work)?;
        // Before the page: who sees the change must be able to take it back.
        if let Some(edited) = done.edited {
            (self.changed)(Event::Edited(edited));
        }
        if let Some(id) = done.playlist
            && let Some(playlist) = library::playlist(&self.connection, &id)?
        {
            (self.changed)(Event::Playlist(playlist));
        }
        Ok(())
    }

    fn tell_files(&self) -> Result<(), StoreError> {
        let files = files::view(&self.connection)?;
        (self.changed)(Event::Files(Box::new(files)));
        Ok(())
    }

    fn publish(&mut self) -> Result<(), StoreError> {
        let begin = Instant::now();
        self.owed = None;
        if self.kept.follow(&self.connection)? {
            (self.changed)(Event::Library(
                Arc::clone(&self.kept.library),
                Arc::clone(&self.kept.own.lock().songs),
            ));
        }
        self.took = begin.elapsed();
        Ok(())
    }

    fn save_queue(&mut self, queue: &Queue, mut player: SavedPlayer) -> Result<(), StoreError> {
        // If this fails, nothing is known about what is there.
        let before = self.saved.take();
        let order = player.unshuffled.take();
        let change = self.connection.transaction()?;
        write_queue(&change, queue, before.as_ref().map(|before| &*before.items))?;
        if before.is_none_or(|before| before.order != order) {
            set_note(&change, library::ORDER, &order)?;
        }
        set_note(&change, library::PLAYER, &player)?;
        change.commit()?;
        self.saved = Some(SavedQueue {
            items: Arc::clone(&queue.items),
            order,
        });
        Ok(())
    }

    fn save_player(&mut self, mut player: SavedPlayer) -> Result<(), StoreError> {
        let order = player.unshuffled.take();
        let is_known = |saved: &SavedQueue| saved.order == order;
        if self.saved.as_ref().is_some_and(is_known) {
            return set_note(&self.connection, library::PLAYER, &player);
        }
        let change = self.connection.transaction()?;
        set_note(&change, library::ORDER, &order)?;
        set_note(&change, library::PLAYER, &player)?;
        change.commit()?;
        if let Some(saved) = &mut self.saved {
            saved.order = order;
        }
        Ok(())
    }
}

/// Forgets the plays until now for one purpose: which songs were played last, or what was
/// counted. A play that neither needs any more is deleted.
fn forget(connection: &Connection, purpose: &str) -> Result<(), StoreError> {
    let now = millis(SystemTime::now());
    // A clock that was ahead dated some later than now. They are of the past all the same, in the
    // order they have, or they would be there again as if nothing had been cleared.
    let ahead = connection
        .prepare("SELECT track_id, at FROM play WHERE at > ?1 ORDER BY at DESC")?
        .query_map([now], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<(String, i64)>, _>>()?;
    for (before, (song, at)) in (0_i64..).zip(ahead) {
        connection.execute(
            "UPDATE OR REPLACE play SET at = ?3 WHERE track_id = ?1 AND at = ?2",
            params![song, at, now.saturating_sub(before)],
        )?;
    }
    set_note(connection, purpose, &now)?;
    let other = |name| Ok::<i64, StoreError>(library::note(connection, name)?.unwrap_or(-1));
    let both = other(library::FORGOTTEN)?.min(other(library::COUNTED)?);
    connection.execute("DELETE FROM play WHERE at <= ?1", [both])?;
    Ok(())
}

/// Replaces the saved queue. Of one whose rows are known only what is another now is written.
pub(crate) fn write_queue(
    connection: &Connection,
    queue: &Queue,
    before: Option<&[QueueItem]>,
) -> Result<(), StoreError> {
    if before.is_none() {
        connection.execute("DELETE FROM queue_item", [])?;
    }
    let before = before.unwrap_or_default();
    // A row that only moved has a song that is there.
    let mut known: HashSet<*const Track> = HashSet::new();
    for (rank, item) in queue.items.iter().enumerate() {
        if before.get(rank) == Some(item) {
            continue;
        }
        if known.is_empty() {
            known.extend(before.iter().map(|item| Arc::as_ptr(&item.track)));
        }
        if known.insert(Arc::as_ptr(&item.track)) {
            tracks::put(connection, &item.track)?;
        }
        connection
            .prepare_cached(
                "INSERT OR REPLACE INTO queue_item (rank, item_key, track_id, origin)
                 VALUES (?1, ?2, ?3, ?4)",
            )?
            .execute(params![
                i64::try_from(rank).unwrap_or(i64::MAX),
                item.key.cast_signed(),
                &*item.track.id.0,
                serde_json::to_string(&item.origin)?
            ])?;
    }
    if queue.items.len() < before.len() {
        connection
            .prepare_cached("DELETE FROM queue_item WHERE rank >= ?1")?
            .execute([i64::try_from(queue.items.len()).unwrap_or(i64::MAX)])?;
    }
    let current = queue.current.and_then(|index| queue.items.get(index));
    set_note(connection, library::CURRENT, &current.map(|item| item.key))
}

/// Keeps a small value under a name.
pub(crate) fn set_note(
    connection: &Connection,
    name: &str,
    value: &impl serde::Serialize,
) -> Result<(), StoreError> {
    connection
        .prepare_cached("INSERT OR REPLACE INTO note (name, value) VALUES (?1, ?2)")?
        .execute(params![name, serde_json::to_string(value)?])?;
    Ok(())
}

/// Removes writes that a later one replaces, and does those of files that follow each other at once.
/// The ids of files are spread over the whole library, so that a few songs change as many pages of
/// it as many do.
fn drop_superseded(jobs: &mut Vec<Job>) {
    let (mut queue, mut player, mut settings) = (false, false, false);
    let (mut notes, mut shifts) = (HashSet::new(), HashSet::new());
    let mut kept: Vec<Job> = Vec::with_capacity(jobs.len());
    for mut job in jobs.drain(..).rev() {
        if let (Job::KeepFiles(files), Some(Job::KeepFiles(later))) = (&mut job, kept.last_mut())
            && files.len() + later.len() <= TOGETHER
        {
            files.append(later);
            kept.pop();
        }
        let replaced = match &job {
            Job::Queue(..) => std::mem::replace(&mut queue, true),
            Job::Player(_) => std::mem::replace(&mut player, true),
            Job::Settings(_) => std::mem::replace(&mut settings, true),
            Job::Note(name, _) => !notes.insert(*name),
            Job::Shift(id, _) => !shifts.insert(id.clone()),
            _ => false,
        };
        if !replaced {
            kept.push(job);
        }
    }
    kept.reverse();
    *jobs = kept;
}
