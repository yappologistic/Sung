//! What the graphics driver is told as it is loaded: where to keep the shaders it has compiled, how
//! to keep memory, and that nobody else's driver has to be loaded beside it.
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
//! NVIDIA's driver opens EGL to show pictures on Wayland, and EGL then loads the driver of every
//! vendor to ask whether the screen is its own. Mesa's brings LLVM along: 28 MB that nothing here
//! ever calls. Where all graphics cards are NVIDIA's, its own is the only one that can answer.
//!
//! Mesa's drivers need none of this: with them the toolkit keeps the shaders itself.

use std::ffi::OsString;
use std::fs::{self, DirBuilder};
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

/// Says how the C library keeps memory.
const HEAP: &str = "GLIBC_TUNABLES";
/// Two places instead of eight for each processor, and what is free goes back to the system. The
/// driver holds on to 30 MB more without it once the window is closed.
const TIDY_HEAP: &str = "glibc.malloc.arena_max=2:glibc.malloc.trim_threshold=131072";

/// Names the only files that say which drivers EGL has, as libglvnd's `icd_enumeration.md` has it.
const EGL: &str = "__EGL_VENDOR_LIBRARY_FILENAMES";
/// Names the directories with such files. Whoever sets it has said something about them too.
const EGL_PLACES: &str = "__EGL_VENDOR_LIBRARY_DIRS";
/// NVIDIA, as the kernel writes down who made a card.
const NVIDIA: &str = "0x10de";
/// Who else makes cards that have a driver: AMD and Intel. In a virtual machine it is somebody else
/// and a program draws.
const OTHERS: [&str; 2] = ["0x1002", "0x8086"];

/// Where the system says what there is to draw with.
#[derive(Clone, Copy, Debug)]
pub struct Drawing<'a> {
    /// Is there where NVIDIA's driver is.
    pub driver: &'a Path,
    /// Holds a directory for each graphics card, `card0` and so on, among others.
    pub cards: &'a Path,
    /// Tells EGL about NVIDIA's driver.
    pub egl: &'a Path,
}

impl Drawing<'static> {
    /// This computer's.
    pub fn here() -> Self {
        Self {
            driver: Path::new("/proc/driver/nvidia/version"),
            cards: Path::new("/sys/class/drm"),
            egl: Path::new("/usr/share/glvnd/egl_vendor.d/10_nvidia.json"),
        }
    }
}

impl Drawing<'_> {
    /// Whether every card is NVIDIA's. One that does not say whose it is counts as another's.
    fn is_nvidia_alone(&self) -> bool {
        let makers = self.makers();
        !makers.is_empty() && makers.iter().all(|maker| maker == NVIDIA)
    }

    /// Whether there is a card that draws by itself.
    pub fn has_card(&self) -> bool {
        let makers = self.makers();
        makers
            .iter()
            .any(|maker| maker == NVIDIA || OTHERS.contains(&maker.as_str()))
    }

    /// Who made each card, and nothing for one that does not say.
    fn makers(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.cards) else {
            return Vec::new();
        };
        let mut makers = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            // Beside `card0` stand its plugs, `card0-DP-1`, and what draws without a screen.
            let number = name.to_str().and_then(|name| name.strip_prefix("card"));
            if number.is_some_and(|number| !number.contains('-')) {
                let maker = fs::read_to_string(entry.path().join("device/vendor"));
                makers.push(maker.unwrap_or_default().trim().to_owned());
            }
        }
        makers
    }
}

/// What to add to the environment for the graphics driver, which reads it as it is loaded. `var`
/// looks up a variable, and `cache` is where the program may keep things. Nothing when it has begun
/// with it already, when the person has said something about it themselves, or without NVIDIA's
/// driver.
pub fn for_the_driver(
    var: impl Fn(&str) -> Option<OsString>,
    drawing: &Drawing<'_>,
    cache: &Path,
) -> Vec<(&'static str, OsString)> {
    let is_unsaid = |names: &[&str]| names.iter().all(|name| var(name).is_none());
    let mut added = Vec::new();
    if !drawing.driver.exists() {
        return added;
    }
    // The driver takes a relative one from wherever the program happens to be.
    if is_unsaid(&[PLACE, SIZE, SWITCH]) && cache.is_absolute() {
        let place = cache.join("shaders");
        let mut maker = DirBuilder::new();
        if maker.recursive(true).mode(0o700).create(&place).is_ok() {
            added.push((PLACE, place.into_os_string()));
            added.push((SIZE, MOST.to_string().into()));
            added.push((HEAP, var(HEAP).unwrap_or_else(|| TIDY_HEAP.into())));
        }
    }
    if is_unsaid(&[EGL, EGL_PLACES]) && drawing.egl.exists() && drawing.is_nvidia_alone() {
        added.push((EGL, drawing.egl.into()));
    }
    added
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A computer with cards made by `makers`, in `home`.
    struct Computer {
        driver: PathBuf,
        cards: PathBuf,
        egl: PathBuf,
        cache: PathBuf,
    }

    impl Computer {
        fn new(home: &Path, makers: &[&str]) -> Self {
            let computer = Self {
                driver: home.join("version"),
                cards: home.join("drm"),
                egl: home.join("10_nvidia.json"),
                cache: home.join("a/cache"),
            };
            for (number, maker) in makers.iter().enumerate() {
                let device = computer.cards.join(format!("card{number}/device"));
                fs::create_dir_all(&device).unwrap();
                fs::write(device.join("vendor"), format!("{maker}\n")).unwrap();
                // What stands beside the cards and is none.
                fs::create_dir_all(computer.cards.join(format!("card{number}-DP-1"))).unwrap();
                fs::create_dir_all(computer.cards.join("renderD128")).unwrap();
            }
            fs::write(&computer.driver, "").unwrap();
            fs::write(&computer.egl, "").unwrap();
            computer
        }

        fn drawing(&self) -> Drawing<'_> {
            Drawing {
                driver: &self.driver,
                cards: &self.cards,
                egl: &self.egl,
            }
        }

        fn asks(&self, var: impl Fn(&str) -> Option<OsString>) -> Vec<(&'static str, OsString)> {
            for_the_driver(var, &self.drawing(), &self.cache)
        }

        fn names(&self, var: impl Fn(&str) -> Option<OsString>) -> Vec<&'static str> {
            self.asks(var).into_iter().map(|(name, _)| name).collect()
        }
    }

    fn nothing(_: &str) -> Option<OsString> {
        None
    }

    #[test]
    fn the_driver_gets_a_place_once_and_only_where_it_is_wanted() {
        let home = tempfile::tempdir().unwrap();
        let mut computer = Computer::new(home.path(), &["0x8086"]);
        fs::remove_file(&computer.driver).unwrap();
        assert!(computer.asks(nothing).is_empty(), "no driver");
        assert!(!computer.cache.exists());
        fs::write(&computer.driver, "").unwrap();
        let added = computer.asks(nothing);
        assert_eq!(added.len(), 3);
        assert!(Path::new(&added[0].1).is_dir());
        assert!(Path::new(&added[0].1).starts_with(&computer.cache));
        // The program that begins with them does not begin once more.
        for (name, value) in &added[..2] {
            let var = |asked: &str| (asked == *name).then(|| value.clone());
            assert!(computer.asks(var).is_empty(), "{name}");
        }
        // What somebody says about the heap themselves stands.
        let own = |name: &str| (name == HEAP).then(|| "glibc.malloc.check=3".into());
        assert_eq!(computer.asks(own)[2], (HEAP, "glibc.malloc.check=3".into()));
        // Nor does one whose person wants no shaders kept.
        let off = |name: &str| (name == SWITCH).then(|| "0".into());
        assert_eq!(computer.names(off), [""; 0]);
        computer.cache = "cache".into();
        assert_eq!(computer.names(nothing), [""; 0]);
        // A place that cannot be made is no reason not to start.
        computer.cache = computer.driver.clone();
        assert_eq!(computer.names(nothing), [""; 0]);
    }

    #[test]
    fn what_a_virtual_machine_draws_with_is_no_card() {
        let is_card = |makers: &[&str]| {
            let home = tempfile::tempdir().unwrap();
            Computer::new(home.path(), makers).drawing().has_card()
        };
        assert!(is_card(&[NVIDIA]));
        assert!(is_card(&["0x1002"]));
        assert!(is_card(&["0x1af4", "0x8086"]));
        assert!(!is_card(&["0x1af4"]));
        assert!(!is_card(&["0x15ad", "0x1234"]));
        assert!(!is_card(&[]));
    }

    #[test]
    fn other_drivers_stay_out_only_where_no_card_is_theirs() {
        let of = |makers: &[&str]| {
            let home = tempfile::tempdir().unwrap();
            Computer::new(home.path(), makers).names(nothing)
        };
        assert_eq!(of(&[NVIDIA]), [PLACE, SIZE, HEAP, EGL]);
        assert_eq!(of(&[NVIDIA, NVIDIA]), [PLACE, SIZE, HEAP, EGL]);
        // A laptop that shows its pictures with the card of the processor.
        assert_eq!(of(&[NVIDIA, "0x8086"]), [PLACE, SIZE, HEAP]);
        assert_eq!(of(&["0x1002", NVIDIA]), [PLACE, SIZE, HEAP]);
        assert_eq!(of(&[]), [PLACE, SIZE, HEAP]);

        let home = tempfile::tempdir().unwrap();
        let computer = Computer::new(home.path(), &[NVIDIA]);
        for name in [EGL, EGL_PLACES] {
            let said = |asked: &str| (asked == name).then(|| "x".into());
            assert_eq!(computer.names(said), [PLACE, SIZE, HEAP], "{name}");
        }
        // One that does not say who made it.
        fs::create_dir_all(computer.cards.join("card7")).unwrap();
        assert_eq!(computer.names(nothing), [PLACE, SIZE, HEAP]);
        fs::remove_dir(computer.cards.join("card7")).unwrap();
        // Without the file EGL would find no driver at all.
        fs::remove_file(&computer.egl).unwrap();
        assert_eq!(computer.names(nothing), [PLACE, SIZE, HEAP]);
    }
}
