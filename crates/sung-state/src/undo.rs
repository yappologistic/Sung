//! What can be taken back.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use sung_model::{CollectionId, OwnTone, Settings, Smart, Track, TrackId, Unwanted};

use crate::queue::{Before, Renewed};

/// How many changes can be taken back, one after the other. Each holds a list of shared songs.
const DEEPEST: usize = 20;

/// One change, with what is needed to take it back.
#[derive(Debug)]
pub(crate) enum Change {
    /// The queue was edited or replaced.
    Queue {
        /// The queue from before.
        before: Before,
        /// Where the song was that played then, in case it has to go on.
        at: Duration,
    },
    /// A playlist was deleted.
    Playlist(CollectionId),
    /// It was changed, and what it was before is this version.
    Edit(CollectionId, u64),
    /// The title or the rules of one that fills itself were these.
    Smart(Smart),
    /// These songs were liked, each since a time that the library knows how to read.
    Unliked(Vec<(Arc<Track>, i64)>),
    /// This was left out of what plays by itself.
    Avoided(Unwanted),
    /// These were taken out of the person's files.
    Files(Vec<TrackId>),
    /// A tone lost its name.
    Tone(OwnTone),
    /// Every option went back to the usual, and these were the settings.
    Settings(Arc<Settings>),
}

/// The latest changes, each with the notice that offers to take it back, if one does.
#[derive(Debug, Default)]
pub(crate) struct Undo(VecDeque<(Change, Option<u64>)>);

impl Undo {
    pub(crate) fn push(&mut self, change: Change, notice: Option<u64>) {
        self.0.push_back((change, notice));
        if self.0.len() > DEEPEST {
            self.0.pop_front();
        }
    }

    pub(crate) fn pop(&mut self) -> Option<(Change, Option<u64>)> {
        self.0.pop_back()
    }

    /// Describes songs as they are now, so that taking something back does not bring back where
    /// their files were.
    pub(crate) fn renew(&mut self, new: &Renewed) {
        for (change, _) in &mut self.0 {
            if let Change::Queue { before, .. } = change {
                before.renew(new);
            }
        }
    }

    /// Forgets the changes to the queue, because they no longer fit it. Returns their notices.
    pub(crate) fn forget_queue(&mut self) -> Vec<u64> {
        let (queue, others) = std::mem::take(&mut self.0)
            .into_iter()
            .partition(|(change, _)| matches!(change, Change::Queue { .. }));
        self.0 = others;
        let queue: VecDeque<(Change, Option<u64>)> = queue;
        queue.into_iter().filter_map(|(_, notice)| notice).collect()
    }
}
