//! Where the graphics driver keeps the shaders it has compiled.
//!
//! NVIDIA's driver keeps those of all programs in one directory and, once that is full, throws old
//! ones out to make room for others. A start after that compiles everything again: ten seconds of
//! processor time in place of three. With a directory of its own the program loses its shaders only
//! to an update of the driver or of itself.
//!
//! The driver is told by variables of the environment, which it reads as it is loaded, and a program
//! cannot safely change its own. So the program begins once more with them, before it has done
//! anything else. That takes a few milliseconds.
//!
//! Mesa's drivers need none of this: with them the toolkit keeps the shaders itself.

use std::ffi::OsString;
use std::fs::DirBuilder;
use std::os::unix::fs::DirBuilderExt as _;
use std::path::Path;

/// Names the directory, as chapter 11 of the driver's README has it.
const PLACE: &str = "__GL_SHADER_DISK_CACHE_PATH";
/// Says how many bytes it may hold.
const SIZE: &str = "__GL_SHADER_DISK_CACHE_SIZE";
/// Turns it off, with a 0.
const SWITCH: &str = "__GL_SHADER_DISK_CACHE";

/// The most it holds. One version of the program takes 2 MiB.
const MOST: u32 = 64 << 20;

/// What to add to the environment so that the driver keeps its shaders in a directory under
/// `cache`, which is made. `var` looks up a variable. `None` when there is nothing to add: the
/// program has begun with it already, the person has said something about it themselves, `driver`,
/// which is there where NVIDIA's driver is, is not, or the directory cannot be made.
pub fn shader_place(
    var: impl Fn(&str) -> Option<OsString>,
    driver: &Path,
    cache: &Path,
) -> Option<[(&'static str, OsString); 2]> {
    let is_settled = [PLACE, SIZE, SWITCH].iter().any(|name| var(name).is_some());
    // The driver takes a relative one from wherever the program happens to be.
    if is_settled || !cache.is_absolute() || !driver.exists() {
        return None;
    }
    let place = cache.join("shaders");
    let mut maker = DirBuilder::new();
    maker.recursive(true).mode(0o700).create(&place).ok()?;
    Some([
        (PLACE, place.into_os_string()),
        (SIZE, MOST.to_string().into()),
    ])
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn the_driver_gets_a_place_once_and_only_where_it_is_wanted() {
        let home = tempfile::tempdir().unwrap();
        let (driver, cache) = (home.path().join("version"), home.path().join("a/cache"));
        let nothing = |_: &str| None;
        assert_eq!(shader_place(nothing, &driver, &cache), None, "no driver");
        assert!(!cache.exists());
        fs::write(&driver, "").unwrap();
        let added = shader_place(nothing, &driver, &cache).unwrap();
        assert!(Path::new(&added[0].1).is_dir());
        assert!(Path::new(&added[0].1).starts_with(&cache));
        // The program that begins with them does not begin once more.
        for name in added.each_ref().map(|(name, _)| *name) {
            let var = |asked: &str| {
                let found = added.iter().find(|(name, _)| *name == asked);
                found
                    .filter(|(one, _)| *one == name)
                    .map(|(_, value)| value.clone())
            };
            assert_eq!(shader_place(var, &driver, &cache), None, "{name}");
        }
        // Nor does one whose person wants no shaders kept.
        let off = |name: &str| (name == SWITCH).then(|| "0".into());
        assert_eq!(shader_place(off, &driver, &cache), None);
        assert_eq!(shader_place(nothing, &driver, Path::new("cache")), None);
        // A place that cannot be made is no reason not to start.
        assert_eq!(shader_place(nothing, &driver, &driver), None);
    }
}
