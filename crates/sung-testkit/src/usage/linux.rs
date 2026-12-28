//! From `/proc`.

use std::fs;
use std::path::{Path, PathBuf};

fn about(process: u32) -> PathBuf {
    Path::new("/proc").join(process.to_string())
}

fn tasks(process: u32) -> std::io::Result<impl Iterator<Item = PathBuf>> {
    let tasks = fs::read_dir(about(process).join("task"))?;
    Ok(tasks.flatten().map(|task| task.path()))
}

fn name(task: &Path) -> String {
    let name = fs::read_to_string(task.join("comm")).unwrap_or_default();
    name.trim_end().to_owned()
}

/// The names of the threads that run now.
pub(super) fn threads(process: u32) -> std::io::Result<Vec<String>> {
    // One that has ended is listed until somebody has heard of it.
    let runs = |task: &PathBuf| {
        fs::read_to_string(task.join("stat")).is_ok_and(|stat| !stat.contains(") Z "))
    };
    let threads = tasks(process)?.filter(runs);
    Ok(threads.map(|task| name(&task)).collect())
}

/// How many files, sockets and pipes it has open.
pub(super) fn files(process: u32) -> std::io::Result<usize> {
    let files = fs::read_dir(about(process).join("fd"))?.count();
    // Listing its own opens one.
    Ok(files - usize::from(process == std::process::id()))
}

/// The programs it started and did not wait for yet, by number and name.
pub(super) fn children(process: u32) -> std::io::Result<Vec<(u32, String)>> {
    let mut children = Vec::new();
    for task in tasks(process)? {
        // A thread that has ended meanwhile has none.
        let list = fs::read_to_string(task.join("children")).unwrap_or_default();
        let list = list.split_whitespace().filter_map(|id| id.parse().ok());
        children.extend(list.map(|id| (id, name(&about(id)))));
    }
    Ok(children)
}

/// Its memory in bytes.
pub(super) fn memory(process: u32) -> std::io::Result<u64> {
    let status = fs::read_to_string(about(process).join("status"))?;
    Ok(held(&status) * 1024)
}

/// The memory in kilobytes that is not backed by files, from the text of `/proc/PID/status`.
///
/// A machine that is short of memory swaps out what was not touched lately. That is still held, so
/// it is counted: without it a leak could shrink and plain work could grow.
fn held(status: &str) -> u64 {
    ["RssAnon:", "VmSwap:"]
        .iter()
        .filter_map(|part| {
            let line = status.lines().find_map(|line| line.strip_prefix(part))?;
            line.split_whitespace().next()?.parse::<u64>().ok()
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a busy machine swaps out is held as before.
    #[test]
    fn memory_that_is_swapped_out_still_counts() {
        let status = |here: usize, out: usize| {
            format!(
                "Name:\tit\nVmRSS:\t  200000 kB\nRssAnon:\t  {here} kB\nRssFile:\t  9000 kB\nVmSwap:\t  {out} kB\n"
            )
        };
        assert_eq!(held(&status(102_812, 0)), 102_812);
        assert_eq!(held(&status(40_828, 61_984)), 102_812);
        // A kernel without swap has no such line, and what cannot be read is 0.
        assert_eq!(held("RssAnon:\t 12 kB\n"), 12);
        assert_eq!(held("RssAnon:\t kB\nVmSwap:"), 0);
        assert_eq!(held(""), 0);
    }
}
