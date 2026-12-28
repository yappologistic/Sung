//! Everything that runs now.
//! <https://learn.microsoft.com/windows/win32/toolhelp/tool-help-functions>

use std::os::windows::io::OwnedHandle;

use windows::Win32::System::Diagnostics::ToolHelp::{
    CREATE_TOOLHELP_SNAPSHOT_FLAGS, CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW,
    Process32NextW, TH32CS_SNAPPROCESS, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First,
    Thread32Next,
};
use windows::core::Result;

use super::handle::{own, raw};

fn all(kind: CREATE_TOOLHELP_SNAPSHOT_FLAGS) -> Result<OwnedHandle> {
    #[expect(unsafe_code, reason = "a call of the system without pointers")]
    // SAFETY: it has no conditions.
    Ok(own(unsafe { CreateToolhelp32Snapshot(kind, 0) }?))
}

/// The size of a structure as the system wants to be told.
pub(crate) fn size<T>() -> u32 {
    u32::try_from(size_of::<T>()).unwrap_or(0)
}

/// The numbers of a process's threads.
pub(crate) fn threads(process: u32) -> Result<Vec<u32>> {
    let list = all(TH32CS_SNAPTHREAD)?;
    let mut entry = THREADENTRY32 {
        dwSize: size::<THREADENTRY32>(),
        ..THREADENTRY32::default()
    };
    let mut threads = Vec::new();
    #[expect(unsafe_code, reason = "calls of the system")]
    // SAFETY: the entry outlives the calls and says how large it is.
    unsafe {
        let mut more = Thread32First(raw(&list), &raw mut entry);
        while more.is_ok() {
            if entry.th32OwnerProcessID == process {
                threads.push(entry.th32ThreadID);
            }
            more = Thread32Next(raw(&list), &raw mut entry);
        }
    }
    Ok(threads)
}

/// The programs a process started that still run, by number and name without the ending.
pub(crate) fn children(process: u32) -> Result<Vec<(u32, String)>> {
    let list = all(TH32CS_SNAPPROCESS)?;
    let mut entry = PROCESSENTRY32W {
        dwSize: size::<PROCESSENTRY32W>(),
        ..PROCESSENTRY32W::default()
    };
    let mut children = Vec::new();
    #[expect(unsafe_code, reason = "calls of the system")]
    // SAFETY: the entry outlives the calls and says how large it is.
    unsafe {
        let mut more = Process32FirstW(raw(&list), &raw mut entry);
        while more.is_ok() {
            if entry.th32ParentProcessID == process {
                let name = entry.szExeFile.split(|unit| *unit == 0).next();
                let name = String::from_utf16_lossy(name.unwrap_or_default());
                let name = name.strip_suffix(".exe").unwrap_or(&name);
                children.push((entry.th32ProcessID, name.to_owned()));
            }
            more = Process32NextW(raw(&list), &raw mut entry);
        }
    }
    Ok(children)
}
