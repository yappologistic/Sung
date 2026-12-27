//! Reading the program itself while it begins.

use std::fs::File;
use std::path::Path;

use rustix::fs::{Advice, fadvise};

/// The system takes no more than one request to the disk out of one wish, however large that is, and
/// how much one holds depends on the disk. So a whole file is asked for in large parts first, which
/// is quicker, and then in ones that every disk takes. Those cost next to nothing where all of it is
/// on its way already.
const PARTS: [u64; 2] = [1024 * 1024, 128 * 1024];

/// Asks the system for a whole file, so that it lies in memory before it is needed. Does not wait
/// for it.
///
/// After the computer was started the program is on the disk, and it is read where it is touched:
/// in hundreds of places one after another, each with a wait. Asked for in one go it is there in
/// less time than those take: the window opened after 240 ms and not after 420. What lies in memory
/// already is not read again.
pub fn read_ahead(file: &Path) {
    let Ok(file) = File::open(file) else {
        return;
    };
    let size = file.metadata().map_or(0, |about| about.len());
    for part in PARTS {
        let mut at = 0;
        while at < size {
            // It is a wish. Where it cannot be granted, all goes as it would without.
            if fadvise(&file, at, part.try_into().ok(), Advice::WillNeed).is_err() {
                return;
            }
            at += part;
        }
    }
}
