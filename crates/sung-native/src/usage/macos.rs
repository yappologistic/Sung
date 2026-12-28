//! From the calls in `libproc.h` and what `sys/proc_info.h` says about them.

use std::ffi::{CStr, c_int};
use std::io;

use libc::{
    MAXTHREADNAMESIZE, PROC_PIDLISTFDS, PROC_PIDTHREADINFO, RUSAGE_INFO_V0, proc_fdinfo,
    proc_listchildpids, proc_name, proc_pid_rusage, proc_pidinfo, proc_threadinfo, rusage_info_v0,
};

/// Asks for the numbers of all threads.
const PROC_PIDLISTTHREADS: c_int = 6;
/// Places for things that came between asking how many there are and asking for them.
const SPARE: usize = 16;

fn id(process: u32) -> c_int {
    process.cast_signed()
}

/// All that a process has of one kind, each as a `T`.
fn list<T: Copy + Default>(process: u32, kind: c_int, enough: usize) -> io::Result<Vec<T>> {
    let mut room = enough;
    loop {
        let mut all = vec![T::default(); room];
        let size = c_int::try_from(size_of_val(&*all)).map_err(io::Error::other)?;
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: it writes no more than `size` bytes, and only numbers.
        let written = unsafe { proc_pidinfo(id(process), kind, 0, all.as_mut_ptr().cast(), size) };
        let written = usize::try_from(written).unwrap_or(0) / size_of::<T>();
        if written == 0 {
            return Err(io::Error::last_os_error());
        }
        if written < room {
            all.truncate(written);
            return Ok(all);
        }
        room *= 2;
    }
}

/// The names of the threads that run now.
pub fn threads(process: u32) -> io::Result<Vec<String>> {
    let threads: Vec<u64> = list(process, PROC_PIDLISTTHREADS, 64)?;
    let name = |thread: &u64| {
        let mut about = proc_threadinfo {
            pth_user_time: 0,
            pth_system_time: 0,
            pth_cpu_usage: 0,
            pth_policy: 0,
            pth_run_state: 0,
            pth_flags: 0,
            pth_sleep_time: 0,
            pth_curpri: 0,
            pth_priority: 0,
            pth_maxpriority: 0,
            pth_name: [0; MAXTHREADNAMESIZE],
        };
        let size = c_int::try_from(size_of_val(&about)).unwrap_or(0);
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: it writes no more than `size` bytes, and only numbers.
        unsafe {
            let about = (&raw mut about).cast();
            proc_pidinfo(id(process), PROC_PIDTHREADINFO, *thread, about, size);
        }
        text(&about.pth_name.map(i8::cast_unsigned))
    };
    Ok(threads.iter().map(name).collect())
}

/// How many files, sockets and pipes it has open.
pub fn files(process: u32) -> io::Result<usize> {
    /// The two numbers of a [`proc_fdinfo`].
    type File = [u32; 2];
    const { assert!(size_of::<File>() == size_of::<proc_fdinfo>()) };
    Ok(list::<File>(process, PROC_PIDLISTFDS, 256)?.len())
}

/// The programs it started, by number and name.
pub fn children(process: u32) -> io::Result<Vec<(u32, String)>> {
    let mut all = vec![0; SPARE];
    loop {
        let size = c_int::try_from(size_of_val(&*all)).map_err(io::Error::other)?;
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: it writes no more than `size` bytes, and only numbers.
        let count = unsafe { proc_listchildpids(id(process), all.as_mut_ptr().cast(), size) };
        let count = usize::try_from(count).map_err(|_| io::Error::last_os_error())?;
        if count < all.len() {
            all.truncate(count);
            break;
        }
        all.resize(all.len() * 2, 0);
    }
    Ok(all
        .into_iter()
        .map(|child: u32| (child, name(child)))
        .collect())
}

fn name(process: u32) -> String {
    let mut name = [0_u8; 256];
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: it writes no more than there is room for.
    unsafe {
        proc_name(id(process), name.as_mut_ptr().cast(), 256);
    }
    text(&name)
}

/// Text that ends with a zero.
fn text(bytes: &[u8]) -> String {
    let text = CStr::from_bytes_until_nul(bytes).unwrap_or_default();
    text.to_string_lossy().into_owned()
}

/// Its memory in bytes, as the Activity Monitor shows it: also what was swapped out, and without
/// what is backed by files.
pub fn memory(process: u32) -> io::Result<u64> {
    let mut usage = rusage_info_v0 {
        ri_uuid: [0; 16],
        ri_user_time: 0,
        ri_system_time: 0,
        ri_pkg_idle_wkups: 0,
        ri_interrupt_wkups: 0,
        ri_pageins: 0,
        ri_wired_size: 0,
        ri_resident_size: 0,
        ri_phys_footprint: 0,
        ri_proc_start_abstime: 0,
        ri_proc_exit_abstime: 0,
    };
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: what is written is of the kind that is asked for.
    let done = unsafe { proc_pid_rusage(id(process), RUSAGE_INFO_V0, (&raw mut usage).cast()) };
    if done == 0 {
        Ok(usage.ri_phys_footprint)
    } else {
        Err(io::Error::last_os_error())
    }
}
