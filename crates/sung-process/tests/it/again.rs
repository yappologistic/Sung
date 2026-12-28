//! A program that begins once more is the same one, with more in its environment.

use std::process::Command;

use sung_process::begin_again;

/// Set in the program this test starts, and the one that program adds.
const FIRST: &str = "SUNG_TEST_FIRST";
const SECOND: &str = "SUNG_TEST_SECOND";

#[expect(
    clippy::disallowed_methods,
    reason = "the environment is what this is about"
)]
fn has(name: &str) -> bool {
    std::env::var_os(name).is_some()
}

#[test]
fn it_is_the_same_process_with_the_same_arguments_and_more_in_its_environment() {
    if has(FIRST) && !has(SECOND) {
        let begun = begin_again([(SECOND, "yes".into())]);
        // Only Windows lets it go on.
        assert!(cfg!(windows) && begun.is_ok(), "{begun:?}");
    }
    if has(SECOND) {
        assert!(has(FIRST), "what was there stays");
        println!("again {}", std::process::id());
        return;
    }
    // Only this test, by the arguments: without them all the others would run as well.
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--nocapture", "--test-threads", "1"])
        .arg("again::it_is_the_same_process_with_the_same_arguments_and_more_in_its_environment")
        .env(FIRST, "yes")
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let began = format!("again {}", child.id());
    let output = child.wait_with_output().unwrap();
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success(), "{said}");
    assert!(said.contains(&began), "{said}");
    assert!(said.contains("1 passed"), "{said}");
}
