//! The main thread, which has to do what belongs to windows and the menu bar.

use dispatch2::DispatchQueue;

/// Has the main thread do something, after what it was asked before. It does so while its loop runs.
pub fn main(work: impl FnOnce() + Send + 'static) {
    DispatchQueue::main().exec_async(work);
}
