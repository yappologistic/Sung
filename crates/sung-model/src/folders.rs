//! Folders for playlists. One level deep: a folder holds playlists and no other folder.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// A folder of playlists kept in the library.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    /// Tells it from the others.
    pub id: u64,
    /// Its name.
    pub name: Arc<str>,
    /// Whether what is in it is shown.
    #[serde(default)]
    pub open: bool,
    /// The ids of its playlists. One that is not in the library any more is passed over.
    #[serde(default)]
    pub lists: Vec<Arc<str>>,
}

/// A change to the folders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderEdit {
    /// Make one, and put this playlist in it if there is one.
    New(Arc<str>, Option<Arc<str>>),
    /// Give one another name.
    Rename(u64, Arc<str>),
    /// Show what is in one, or no longer.
    Open(u64, bool),
    /// Take one away. Its playlists stay and are in none then.
    Delete(u64),
    /// Put a playlist in a folder, or in none. It is in one at most.
    Put(Arc<str>, Option<u64>),
}

impl Folder {
    /// The most folders there are.
    pub const MOST: usize = 100;
    /// The most playlists in one.
    pub const LISTS: usize = 1_000;
    /// The most letters of a name.
    const NAME: usize = 60;

    /// Makes a change to all of them. Returns whether there was room for it.
    pub fn apply(all: &mut Vec<Self>, edit: &FolderEdit) -> bool {
        match edit {
            FolderEdit::New(name, list) => {
                let Some(name) = Self::name(name) else {
                    return true;
                };
                if all.len() >= Self::MOST {
                    return false;
                }
                let last = all.iter().map(|folder| folder.id).max();
                let id = last.unwrap_or_default().saturating_add(1);
                all.push(Self {
                    id,
                    name,
                    open: true,
                    lists: Vec::new(),
                });
                if let Some(list) = list {
                    return Self::apply(all, &FolderEdit::Put(Arc::clone(list), Some(id)));
                }
            }
            FolderEdit::Rename(id, name) => {
                if let (Some(folder), Some(name)) = (Self::find(all, *id), Self::name(name)) {
                    folder.name = name;
                }
            }
            FolderEdit::Open(id, open) => {
                if let Some(folder) = Self::find(all, *id) {
                    folder.open = *open;
                }
            }
            FolderEdit::Delete(id) => all.retain(|folder| folder.id != *id),
            FolderEdit::Put(list, to) => {
                let there = to.and_then(|id| Self::find(all, id));
                if there.is_some_and(|to| to.lists.len() >= Self::LISTS && !to.lists.contains(list))
                {
                    return false;
                }
                for folder in &mut *all {
                    folder
                        .lists
                        .retain(|other| Some(folder.id) == *to || other != list);
                }
                if let Some(folder) = to.and_then(|id| Self::find(all, id))
                    && !folder.lists.contains(list)
                {
                    folder.lists.push(Arc::clone(list));
                }
            }
        }
        true
    }

    /// Brings what was read within its limits: each number once, each playlist in one folder.
    pub fn bounded(mut all: Vec<Self>) -> Vec<Self> {
        let mut known = std::collections::HashSet::new();
        all.retain(|folder| Self::name(&folder.name).is_some() && known.insert(folder.id));
        all.truncate(Self::MOST);
        let mut known = std::collections::HashSet::new();
        for folder in &mut all {
            folder.name = Self::name(&folder.name).unwrap_or_default();
            folder.lists.retain(|list| known.insert(Arc::clone(list)));
            folder.lists.truncate(Self::LISTS);
        }
        all
    }

    fn find(all: &mut [Self], id: u64) -> Option<&mut Self> {
        all.iter_mut().find(|folder| folder.id == id)
    }

    fn name(name: &str) -> Option<Arc<str>> {
        let name: String = name.trim().chars().take(Self::NAME).collect();
        let name = name.trim_end();
        (!name.is_empty()).then(|| name.into())
    }
}
