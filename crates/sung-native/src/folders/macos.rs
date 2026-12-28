use std::path::Path;
use std::ptr::{NonNull, null_mut};

use objc2_core_foundation::{CFBoolean, CFRetained, CFURL, kCFURLIsPackageKey};

/// Whether the Finder shows a folder as one thing: a program, or the project of one.
/// <https://developer.apple.com/documentation/corefoundation/kcfurlispackagekey>
pub fn is_package(folder: &Path) -> bool {
    let Some(url) = CFURL::from_directory_path(folder) else {
        return false;
    };
    let mut value: *mut CFBoolean = null_mut();
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: the key is a constant of the system, its value is a boolean, which is written to
    // `value`, and nobody asks for the error.
    let said = unsafe {
        url.resource_property_for_key(kCFURLIsPackageKey, (&raw mut value).cast(), null_mut())
    };
    let Some(value) = NonNull::new(value).filter(|_| said) else {
        return false;
    };
    #[expect(unsafe_code, reason = "the system gives an object away")]
    // SAFETY: it was copied for us, so we have to release it.
    unsafe { CFRetained::from_raw(value) }.as_bool()
}
