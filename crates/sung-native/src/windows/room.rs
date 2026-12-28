//! Pipes that hold as much as somebody asks for.

use std::io::{self, PipeReader, PipeWriter};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Pipes::CreatePipe;

use super::handle::own;

/// A pipe that takes about this many bytes before somebody has to read them. The system decides,
/// and takes the number for advice.
/// <https://learn.microsoft.com/windows/win32/api/namedpipeapi/nf-namedpipeapi-createpipe>
pub fn pipe(bytes: usize) -> io::Result<(PipeReader, PipeWriter)> {
    let (mut reader, mut writer) = (HANDLE::default(), HANDLE::default());
    let bytes = u32::try_from(bytes).unwrap_or(u32::MAX);
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: both places outlive the call.
    unsafe { CreatePipe(&raw mut reader, &raw mut writer, None, bytes) }?;
    Ok((own(Ok(reader))?.into(), own(Ok(writer))?.into()))
}
