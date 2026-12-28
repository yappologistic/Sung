//! Covers and other pictures: from disk when they were seen before, else from the network.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sung_model::Art;
use sung_net::{Cancel, Client, Limits, Method, Question};
use sung_process::Stop;
use sung_server::Connection;

use crate::cache::DiskCache;
use crate::later::Later;
use crate::{covers, reading};

/// The most disk space pictures take.
const LIMIT: u64 = 256 * 1024 * 1024;
const TIME: Duration = Duration::from_secs(20);
/// How many are fetched at a time: four by Rune's threads and twelve before their turn, by
/// `sung-ui`.
pub(crate) const PICTURES: usize = 16;
/// How many connections are opened before there is anything to fetch. More than these are opened
/// when they are needed, in 60 ms.
pub(crate) const GREETED: usize = 8;
/// How long those connections stay open. The servers close them after four minutes.
pub(crate) const IDLE: Duration = Duration::from_secs(200);
/// Widths asked for. A few steps mean that a tile and a row of nearly the same size share a file.
/// 544 is what the catalogue's own page asks for.
const WIDTHS: [u32; 7] = [60, 120, 226, 360, 544, 800, 1200];

/// Width of the picture given to the desktop, which shows it small but wants it sharp.
const DESKTOP: u32 = 544;
/// The most bytes for that one.
const LARGEST: usize = 8 * 1024 * 1024;

/// Why there is no picture.
#[derive(Debug, thiserror::Error)]
pub enum ArtError {
    /// Fetching it did not work.
    #[error(transparent)]
    Net(#[from] sung_net::Error),
    /// Reading or keeping the file did not work.
    #[error("could not read or keep a picture: {0}")]
    File(#[from] std::io::Error),
    /// The file it was in has none any more, or is not there.
    #[error("there is no picture in the file")]
    None,
    /// The music server did not give it.
    #[error(transparent)]
    Server(#[from] sung_server::Trouble),
    /// It is larger than the caller allows.
    #[error("the picture is larger than {0} bytes")]
    TooLarge(usize),
}

/// Finds the bytes of a picture. Clones share the cache and the connections. Once the engine is
/// dropped nothing is fetched any more, and what was being fetched is given up.
#[derive(Clone, Debug)]
pub struct Artwork {
    client: Client,
    /// Where most pictures of the online catalogue are.
    host: Option<Arc<str>>,
    /// When the network was asked for one last.
    last: Arc<Mutex<Option<Instant>>>,
    /// Has the pictures of its songs.
    server: Connection,
    cache: Arc<DiskCache>,
    /// Puts there what came over the network.
    later: Arc<Later>,
    cancel: Cancel,
    /// Ends the program that puts four together.
    stop: Stop,
}

impl Artwork {
    /// `cancel` ends every request and `stop` every program.
    pub(crate) fn open(
        client: Client,
        host: Option<String>,
        server: Connection,
        directory: PathBuf,
        cancel: Cancel,
        stop: Stop,
    ) -> std::io::Result<Self> {
        let cache = Arc::new(DiskCache::open(directory, LIMIT)?);
        Ok(Self {
            client,
            host: host.map(Into::into),
            last: Arc::default(),
            server,
            later: Arc::new(Later::new(Arc::clone(&cache))),
            cache,
            cancel,
            stop,
        })
    }

    /// The pictures that were kept.
    pub(crate) fn cache(&self) -> &Arc<DiskCache> {
        &self.cache
    }

    /// The encoded picture, wide enough for `pixels` when its source offers a choice. Blocks on
    /// the disk and then on the network, so call it from a worker thread.
    pub fn bytes(&self, art: &Art, pixels: u32, max_bytes: usize) -> Result<Arc<[u8]>, ArtError> {
        if let Some(path) = local(&art.0) {
            return read(path, max_bytes);
        }
        if let Some(parts) = art.parts() {
            return self.four(art, &parts, pixels, max_bytes);
        }
        if let Some(file) = art.own_file() {
            return self.own(art, file, pixels, max_bytes);
        }
        if Connection::is_cover(art) {
            return self.of_server(art, pixels, max_bytes);
        }
        let url = sized(&art.0, pixels);
        if let Some(path) = self.cache.get(&url) {
            return read(&path, max_bytes);
        }
        if let Some(bytes) = self.later.get(&url) {
            return Ok(bytes);
        }
        let bytes: Arc<[u8]> = self.fetch(&url, &[], max_bytes)?.into();
        self.later.keep(url, Arc::clone(&bytes));
        Ok(bytes)
    }

    /// Asked when somebody begins to search. Whether the connections for the pictures of what is
    /// found are closed by now, or were never open. Whoever is told so opens them, and the next to
    /// ask need not.
    pub(crate) fn is_cold(&self) -> bool {
        let last = self.last.lock().replace(Instant::now());
        self.host.is_some() && last.is_none_or(|last| last.elapsed() > IDLE)
    }

    /// Opens a connection for a picture that is likely soon. Blocks.
    pub(crate) fn greet(&self) {
        if let Some(host) = &self.host {
            // If it does not work, the picture will say so.
            let _ = self.fetch(&format!("{host}/generate_204"), &[], 1024);
        }
    }

    fn fetch(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        max_bytes: usize,
    ) -> Result<Vec<u8>, ArtError> {
        let limits = Limits {
            bytes: max_bytes as u64,
            time: TIME,
        };
        let question = Question {
            url,
            headers,
            method: Method::Get,
        };
        *self.last.lock() = Some(Instant::now());
        match self.client.ask(&question, limits, &self.cancel) {
            Err(sung_net::Error::TooLarge(_)) => Err(ArtError::TooLarge(max_bytes)),
            other => Ok(other?),
        }
    }

    /// A picture of the music server. It is kept under a name of our own: its address holds what
    /// lets us in, and with Subsonic is another one each time.
    fn of_server(&self, art: &Art, pixels: u32, max_bytes: usize) -> Result<Arc<[u8]>, ArtError> {
        let width = step(pixels);
        let name = made(art, width);
        if let Some(path) = self.cache.get(&name) {
            return read(&path, max_bytes);
        }
        if let Some(bytes) = self.later.get(&name) {
            return Ok(bytes);
        }
        let place = self.server.cover(art, width, &self.cancel)?;
        let headers = place.headers.iter();
        let headers: Vec<(&str, &str)> = headers.map(|(name, value)| (&**name, &**value)).collect();
        let bytes = self.fetch(&place.url, &headers, max_bytes)?;
        if !is_picture(&bytes) {
            // Subsonic answers with words, and a 200, when it has none.
            return Err(ArtError::None);
        }
        let bytes: Arc<[u8]> = bytes.into();
        self.later.keep(name, Arc::clone(&bytes));
        Ok(bytes)
    }

    /// The picture in a file, as small as it is needed: many songs carry one of several megabytes.
    fn own(
        &self,
        art: &Art,
        file: &Path,
        pixels: u32,
        max_bytes: usize,
    ) -> Result<Arc<[u8]>, ArtError> {
        let width = step(pixels);
        let name = made(art, width);
        if let Some(path) = self.cache.get(&name) {
            return read(&path, max_bytes);
        }
        let bytes = covers::own(file, width, &self.stop).ok_or(ArtError::None)?;
        self.cache.put(&name, &bytes);
        if bytes.len() > max_bytes {
            return Err(ArtError::TooLarge(max_bytes));
        }
        Ok(bytes.into())
    }

    /// Four pictures as one. The first alone if they cannot all be had now.
    fn four(
        &self,
        art: &Art,
        parts: &[Art; 4],
        pixels: u32,
        max_bytes: usize,
    ) -> Result<Arc<[u8]>, ArtError> {
        let width = step(pixels);
        let name = made(art, width);
        if let Some(path) = self.cache.get(&name) {
            return read(&path, max_bytes);
        }
        let files = parts.each_ref().map(|part| self.file_of(part, width / 2));
        if let [Some(a), Some(b), Some(c), Some(d)] = files
            && let Some(bytes) = covers::four(&[a, b, c, d], width, &self.stop)
        {
            self.cache.put(&name, &bytes);
            if bytes.len() > max_bytes {
                return Err(ArtError::TooLarge(max_bytes));
            }
            return Ok(bytes.into());
        }
        let [first, ..] = parts;
        self.bytes(first, pixels, max_bytes)
    }

    /// A file holding the picture, large enough for a desktop's player controls. Blocks like
    /// [`Self::bytes`]. `None` when it cannot be had.
    pub fn file(&self, art: &Art) -> Option<PathBuf> {
        self.file_of(art, DESKTOP)
    }

    fn file_of(&self, art: &Art, pixels: u32) -> Option<PathBuf> {
        if let Some(path) = local(&art.0) {
            return path.exists().then(|| path.to_owned());
        }
        let is_made = art.own_file().is_some() || art.parts().is_some();
        let name = if is_made || Connection::is_cover(art) {
            made(art, step(pixels))
        } else {
            sized(&art.0, pixels)
        };
        if let Some(path) = self.cache.get(&name) {
            return Some(path);
        }
        let bytes = self.bytes(art, pixels, LARGEST).ok()?;
        if !is_made && self.cache.peek(&name).is_none() {
            // It has only just arrived.
            self.cache.put(&name, &bytes);
        }
        self.cache.get(&name)
    }
}

/// Whether these are the first bytes of something else than text. Which kinds of pictures can be
/// drawn is known to whoever draws them.
fn is_picture(bytes: &[u8]) -> bool {
    let first = bytes.iter().find(|byte| !byte.is_ascii_whitespace());
    !matches!(first, None | Some(b'<' | b'{'))
}

/// What a picture that was made here is kept as.
fn made(art: &Art, width: u32) -> String {
    format!("{width} {}", art.0)
}

/// The width that is asked for when so many pixels are needed.
fn step(pixels: u32) -> u32 {
    let mut widths = WIDTHS.into_iter();
    widths.find(|width| *width >= pixels).unwrap_or(1200)
}

/// What the address of a file begins with, before a whole path. Where that begins with the letter of
/// a disk there is one more stroke.
const FILE: &str = if cfg!(windows) { "file:///" } else { "file://" };

fn local(art: &str) -> Option<&Path> {
    let path = Path::new(art.strip_prefix(FILE).unwrap_or(art));
    path.is_absolute().then_some(path)
}

fn read(path: &Path, max_bytes: usize) -> Result<Arc<[u8]>, ArtError> {
    let bytes = reading::read(path, max_bytes as u64)?;
    Ok(bytes.ok_or(ArtError::TooLarge(max_bytes))?.into())
}

/// Google's picture servers scale a picture to the size written after the last `=` of its
/// address: `w` and `h` in pixels, `l90` for quality 90, `rj` for JPEG. Apple's have it as the
/// last part, as in `600x600bb.jpg`. Other servers have one size.
fn sized(url: &str, pixels: u32) -> String {
    let host = url
        .strip_prefix("https://")
        .and_then(|rest| rest.split('/').next())
        .unwrap_or_default();
    if host.ends_with(".mzstatic.com")
        && let Some((place, size)) = url.rsplit_once('/')
        && let Some(form) = square(size)
    {
        let width = step(pixels);
        return format!("{place}/{width}x{width}{form}");
    }
    if !host.ends_with(".googleusercontent.com") && !host.ends_with(".ggpht.com") {
        return url.to_owned();
    }
    let width = step(pixels);
    // The options never contain a slash, the path before them may contain a `=`.
    let plain = match url.rsplit_once('=') {
        Some((plain, options)) if !options.contains('/') => plain,
        _ => url,
    };
    format!("{plain}=w{width}-h{width}-l90-rj")
}

/// What follows the size in `600x600bb.jpg`, if it is a square.
fn square(name: &str) -> Option<&str> {
    let (width, rest) = name.split_once('x')?;
    let form = rest.strip_prefix(width)?;
    let is_size = !width.is_empty() && width.bytes().all(|byte| byte.is_ascii_digit());
    (is_size && form.starts_with(|first: char| !first.is_ascii_digit())).then_some(form)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn google_pictures_are_asked_for_in_the_size_needed() {
        let want = "https://lh3.googleusercontent.com/abc=w226-h226-l90-rj";
        for url in [
            "https://lh3.googleusercontent.com/abc=w60-h60-l90-rj",
            "https://lh3.googleusercontent.com/abc=s0",
            "https://lh3.googleusercontent.com/abc",
        ] {
            assert_eq!(sized(url, 200), want);
        }
        assert!(sized("https://yt3.ggpht.com/abc=s88", 9000).ends_with("abc=w1200-h1200-l90-rj"));
    }

    #[test]
    fn covers_of_the_shop_are_asked_for_in_the_size_needed() {
        let place = "https://is1-ssl.mzstatic.com/image/thumb/a/b.jpg";
        for (size, want) in [
            ("100x100bb.jpg", "226x226bb.jpg"),
            ("600x600bb.webp", "226x226bb.webp"),
            ("600x400bb.jpg", "600x400bb.jpg"),
            ("10x100bb.jpg", "10x100bb.jpg"),
            ("xbb.jpg", "xbb.jpg"),
        ] {
            assert_eq!(
                sized(&format!("{place}/{size}"), 200),
                format!("{place}/{want}")
            );
        }
    }

    #[test]
    fn other_pictures_are_left_alone() {
        for url in [
            "https://mzstatic.com.example.org/100x100bb.jpg",
            "https://i.ytimg.com/vi/a/hqdefault.jpg?sqp=-oay",
            "https://googleusercontent.com.example.org/a=w60",
        ] {
            assert_eq!(sized(url, 200), url);
        }
    }

    /// The disk may be busy for seconds, and the cache puts away one file at a time.
    #[test]
    fn a_picture_that_came_does_not_wait_for_the_disk() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            let (mut line, _) = listener.accept().unwrap();
            let mut question = [0; 1024];
            let _ = line.read(&mut question).unwrap();
            line.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\ncover")
                .unwrap();
            // Nobody asks a second time: the listener is gone.
        });
        let dir = tempfile::tempdir().unwrap();
        let artwork = Artwork::open(
            Client::new("test"),
            None,
            Connection::new(Client::new("test"), |_| {}),
            dir.path().to_owned(),
            Cancel::new(),
            Stop::new(),
        )
        .unwrap();
        let art = Art(format!("{address}/a.jpg").into());
        artwork.cache.while_busy(|| {
            let (tell, told) = std::sync::mpsc::channel();
            for _ in 0..2 {
                let (artwork, art, tell) = (artwork.clone(), art.clone(), tell.clone());
                std::thread::spawn(move || tell.send(artwork.bytes(&art, 48, 100).unwrap()));
                let bytes = told.recv_timeout(Duration::from_secs(10));
                assert_eq!(bytes.as_deref(), Ok(b"cover".as_slice()));
            }
        });
        asked.join().unwrap();
        // For the desktop, which reads files, it is there at once.
        assert!(artwork.file(&art).is_some_and(|path| path.is_file()));
    }

    #[test]
    fn a_picture_on_disk_is_read_and_measured() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cover.jpg");
        fs::write(&path, [7; 100]).unwrap();
        let artwork = Artwork::open(
            Client::new("test"),
            None,
            Connection::new(Client::new("test"), |_| {}),
            dir.path().join("cache"),
            Cancel::new(),
            Stop::new(),
        )
        .unwrap();
        for name in [
            format!("{FILE}{}", path.display()),
            path.display().to_string(),
        ] {
            let art = Art(name.into());
            assert_eq!(artwork.file(&art).as_ref(), Some(&path));
            assert_eq!(&*artwork.bytes(&art, 10, 100).unwrap(), [7; 100]);
            assert!(matches!(
                artwork.bytes(&art, 10, 99),
                Err(ArtError::TooLarge(99))
            ));
        }
    }
}
