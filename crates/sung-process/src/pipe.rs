//! The pipe from a program's output, with as much room as somebody asks for.

use std::io::{self, PipeReader, PipeWriter};

/// What a pipe of Linux and macOS holds by itself.
pub(crate) const USUAL: usize = 64 * 1024;

/// A pipe that takes about this many bytes before somebody has to read them.
#[cfg(target_os = "linux")]
pub(crate) fn with_room(bytes: usize) -> io::Result<(PipeReader, PipeWriter)> {
    let (reader, writer) = io::pipe()?;
    if bytes != USUAL {
        // Refused where a person has very many pipes open. Then the program waits more often.
        let _ = rustix::pipe::fcntl_setpipe_size(&writer, bytes);
    }
    Ok((reader, writer))
}

/// A pipe of macOS never holds more than usual. Two sockets that are joined do the same, and hold what
/// they are told to.
#[cfg(all(unix, not(target_os = "linux")))]
pub(crate) fn with_room(bytes: usize) -> io::Result<(PipeReader, PipeWriter)> {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;

    use rustix::net::sockopt::{set_socket_recv_buffer_size, set_socket_send_buffer_size};

    if bytes <= USUAL {
        return io::pipe();
    }
    let (reader, writer) = UnixStream::pair()?;
    // What was written lies on the side that reads.
    set_socket_recv_buffer_size(&reader, bytes)?;
    set_socket_send_buffer_size(&writer, bytes)?;
    Ok((OwnedFd::from(reader).into(), OwnedFd::from(writer).into()))
}

#[cfg(windows)]
pub(crate) fn with_room(bytes: usize) -> io::Result<(PipeReader, PipeWriter)> {
    sung_native::room::pipe(bytes)
}
