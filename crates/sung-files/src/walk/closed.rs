//! What a person does not see as a folder or a file of theirs.

use std::fs::DirEntry;

/// Whether the system hides it, by other means than its name. On Windows the rubbish bin of a disk
/// is hidden like that, and a folder on every disk that nobody may read.
/// <https://learn.microsoft.com/windows/win32/fileio/file-attribute-constants>
#[cfg(windows)]
pub(super) fn is_closed(entry: &DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt as _;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 2;
    // It came with the name and costs nothing.
    let about = entry.metadata();
    about.is_ok_and(|about| about.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0)
}

/// Whether the system hides it, by other means than its name, or shows it as one thing: the songs
/// in a program belong to that.
#[cfg(target_os = "macos")]
pub(super) fn is_closed(entry: &DirEntry) -> bool {
    use std::os::macos::fs::MetadataExt as _;
    /// From `sys/stat.h`.
    const UF_HIDDEN: u32 = 0x8000;
    let about = entry.metadata();
    let is_hidden = |about: &std::fs::Metadata| about.st_flags() & UF_HIDDEN != 0;
    let path = entry.path();
    about.is_ok_and(|about| {
        is_hidden(&about)
            || about.is_dir()
                && path.extension().is_some()
                && sung_native::folders::is_package(&path)
    })
}

/// Here only a name can hide something.
#[cfg(not(any(windows, target_os = "macos")))]
pub(super) fn is_closed(_: &DirEntry) -> bool {
    false
}
