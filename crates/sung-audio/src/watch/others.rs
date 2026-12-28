//! Windows and macOS say that something changed and not what, or in an order of their own. So this
//! looks at all outputs each time and compares. It sleeps in between.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use sung_native::sound::News;

use super::sight::{Seen, Sight};
use super::{Change, Watch};

/// What wakes the thread.
enum Word {
    Look,
    Stop,
}

/// Calls `changed` on a thread of its own when something happened to an output. `None` when the
/// thread cannot be started.
pub(super) fn start(changed: impl Fn(Change) + Send + 'static) -> Option<Watch> {
    let (say, said) = channel();
    let stop = say.clone();
    let thread = std::thread::Builder::new()
        .name("devices".into())
        .spawn(move || watch(say, &said, changed))
        .ok()?;
    Some(Watch::new(move || {
        // Fails when it has ended already.
        let _ = stop.send(Word::Stop);
        let _ = thread.join();
    }))
}

fn watch(say: Sender<Word>, said: &Receiver<Word>, changed: impl Fn(Change)) {
    let look = move || {
        let _ = say.send(Word::Look);
    };
    let Ok(mut news) = News::new(look) else {
        return;
    };
    let mut sight = Sight::default();
    loop {
        // One that cannot be had now is asked for again with the next news.
        if let Ok(outputs) = news.outputs() {
            let seen = outputs.into_iter().map(|output| Seen {
                id: output.id,
                name: output.name,
                is_ears: output.is_ears,
                is_chosen: output.is_chosen,
            });
            for change in sight.look(seen.collect(), Instant::now()) {
                changed(change);
            }
        }
        // Several words that came together are answered once.
        let first = said.recv().unwrap_or(Word::Stop);
        if std::iter::once(first)
            .chain(said.try_iter())
            .any(|word| matches!(word, Word::Stop))
        {
            return;
        }
    }
}
