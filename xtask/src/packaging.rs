//! What the desktop reads about the program, looked over by the tools that know its rules.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::report;

/// The name the desktop knows the program by. A test of the application compares it with its own.
pub(crate) const ID: &str = "io.github.yappologistic.sung-next";

/// Asks each tool that is installed. Returns whether none had anything to say against the files.
pub(crate) fn check(root: &Path) -> anyhow::Result<bool> {
    let folder = root.join("packaging");
    let entry = format!("{ID}.desktop");
    let about = format!("{ID}.metainfo.xml");
    let questions: [(&str, &[&str]); 2] = [
        ("desktop-file-validate", &[&entry]),
        ("appstreamcli", &["validate", "--no-net", &about]),
    ];
    let mut passed = true;
    for (tool, arguments) in questions {
        let asked = Command::new(tool)
            .current_dir(&folder)
            .args(arguments)
            .stdin(Stdio::null())
            .status();
        match asked {
            Ok(status) => {
                report(&format!("packaging: {tool} {}", arguments.join(" ")));
                passed &= status.success();
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                report(&format!(
                    "packaging: {tool} is not installed, so it was not asked"
                ));
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(passed)
}
