use std::os::windows::ffi::OsStrExt as _;
use std::path::{Component, Path, Prefix};

use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::WindowsProgramming::DRIVE_REMOVABLE;
use windows::core::PCWSTR;

/// Whether a folder is on a disk that people pull out, such as a memory stick.
/// <https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-getdrivetypew>
pub fn is_removable(folder: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = folder.components().next() else {
        return false;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else {
        return false;
    };
    let root = format!("{}:\\\0", char::from(letter));
    let root: Vec<u16> = Path::new(&root).as_os_str().encode_wide().collect();
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: the text ends with a zero and outlives the call.
    let kind = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
    kind == DRIVE_REMOVABLE
}
