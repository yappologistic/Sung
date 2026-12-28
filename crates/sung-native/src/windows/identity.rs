//! Who Windows takes this program for: its buttons in the taskbar, its place in the player controls
//! and its notifications belong to one name.
//! <https://learn.microsoft.com/windows/win32/shell/appids>

use std::io;

use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::core::{HSTRING, w};

/// Goes by `id` from now on, before any window is there. `name` is what people read on its
/// notifications, also where no installer has put it into the start menu.
pub fn take(id: &str, name: &str) -> io::Result<()> {
    let wide = HSTRING::from(id);
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: the text ends with a zero and outlives the call.
    unsafe { SetCurrentProcessExplicitAppUserModelID(&wide) }?;
    let key = HSTRING::from(format!("Software\\Classes\\AppUserModelId\\{id}"));
    let name = HSTRING::from(name);
    let bytes = u32::try_from((name.len() + 1) * 2).map_err(io::Error::other)?;
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: the texts end with a zero, which `bytes` counts too, and outlive the call.
    let set = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &key,
            w!("DisplayName"),
            REG_SZ.0,
            Some(name.as_ptr().cast()),
            bytes,
        )
    };
    set.ok()?;
    Ok(())
}
