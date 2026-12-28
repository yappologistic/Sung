//! The person this program runs for, as Windows knows them.

use std::ffi::c_void;
use std::io;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PWSTR};

/// Room for one of these with the longest number there is.
/// <https://learn.microsoft.com/windows/win32/api/winnt/ns-winnt-sid>
#[repr(C)]
struct Room {
    user: TOKEN_USER,
    number: [u32; 17],
}

/// Their number, which nobody else has: `S-1-5-21-…`.
pub(super) fn number() -> io::Result<String> {
    let mut room = Room {
        user: TOKEN_USER::default(),
        number: [0; 17],
    };
    let size = u32::try_from(size_of::<Room>()).map_err(io::Error::other)?;
    let mut token = HANDLE::default();
    let mut used = 0;
    #[expect(unsafe_code, reason = "calls of the system")]
    // SAFETY: the handle is closed once and not used after it. `room` begins with what this kind of
    // information is, is as large as `size` says, and stays where it is, because what is written
    // points into it.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token)?;
        let room = (&raw mut room).cast::<c_void>();
        let told = GetTokenInformation(token, TokenUser, Some(room), size, &raw mut used);
        let _ = CloseHandle(token);
        told
    }?;
    let mut text = PWSTR::null();
    #[expect(unsafe_code, reason = "calls of the system")]
    // SAFETY: the call before has written a number and where it is. The text ends with a zero, is
    // copied, and is then given back the way the documentation asks for.
    unsafe {
        ConvertSidToStringSidW(room.user.User.Sid, &raw mut text)?;
        let copy = text.to_string();
        LocalFree(Some(HLOCAL(text.0.cast())));
        copy.map_err(io::Error::other)
    }
}

/// Lets them do everything with a thing and nobody else anything.
#[derive(Debug)]
pub(super) struct Only(PSECURITY_DESCRIPTOR);

#[expect(unsafe_code, reason = "what it points to belongs to it alone")]
// SAFETY: it is memory of the process that no thread is bound to and that nobody changes.
unsafe impl Send for Only {}

impl Only {
    pub(super) fn me() -> io::Result<Self> {
        let me = number()?;
        // The owner, and all rights for them:
        // https://learn.microsoft.com/windows/win32/secauthz/security-descriptor-string-format
        let text = HSTRING::from(format!("O:{me}D:P(A;;GA;;;{me})"));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the text ends with a zero and outlives the call.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &text,
                SDDL_REVISION_1,
                &raw mut descriptor,
                None,
            )
        }?;
        Ok(Self(descriptor))
    }

    /// For making a thing. It points into `self`.
    pub(super) fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
            lpSecurityDescriptor: self.0.0,
            bInheritHandle: false.into(),
        }
    }
}

impl Drop for Only {
    fn drop(&mut self) {
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the call that made it asks for it to be given back this way, and nobody has it
        // any more.
        unsafe {
            LocalFree(Some(HLOCAL(self.0.0)))
        };
    }
}
