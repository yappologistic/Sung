//! Fonts of macOS.

use std::fs::File;
use std::io;
use std::os::fd::AsRawFd as _;
use std::path::Path;
use std::ptr::null_mut;

use libc::{MAP_FAILED, MAP_PRIVATE, PROT_READ, mmap};
use rustix::fs::{StatVfsMountFlags, fstatvfs};

/// The bytes of a font that is part of the system, for as long as the program runs. They stay in
/// the file: what is looked at is read, and the system takes that back when it needs the room.
///
/// Only for a file that nobody can change, which is one on the sealed disk of the system.
/// <https://support.apple.com/guide/security/signed-system-volume-security-secd698747c9/web>
pub fn mapped(font: &Path) -> io::Result<&'static [u8]> {
    let file = File::open(font)?;
    if !fstatvfs(&file)?.f_flag.contains(StatVfsMountFlags::RDONLY) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let length = usize::try_from(file.metadata()?.len()).map_err(io::Error::other)?;
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: the system chooses the place, so nothing of ours is there.
    let begin = unsafe {
        mmap(
            null_mut(),
            length,
            PROT_READ,
            MAP_PRIVATE,
            file.as_raw_fd(),
            0,
        )
    };
    if begin == MAP_FAILED {
        return Err(io::Error::last_os_error());
    }
    #[expect(unsafe_code, reason = "a file in memory")]
    // SAFETY: that many bytes are there to be read. Nothing takes them away again, and nobody
    // writes to a disk that is only for reading.
    Ok(unsafe { std::slice::from_raw_parts(begin.cast(), length) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_of_the_system_is_there_as_it_is_in_its_file() {
        let path = Path::new("/System/Library/Fonts/SFNS.ttf");
        assert_eq!(mapped(path).unwrap(), std::fs::read(path).unwrap());
    }

    /// The program would crash if somebody made it shorter.
    #[test]
    fn a_file_that_can_change_is_not_taken() {
        let error = mapped(&std::env::current_exe().unwrap()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    }
}
