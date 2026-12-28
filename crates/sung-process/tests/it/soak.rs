//! Nothing is left behind, however many programs were started.

use sung_process::Program;
use sung_testkit::assert_no_leak;

#[test]
fn soak_started_and_dropped() {
    assert_no_leak(100, 512, |_| {
        drop(Program::new("cat").with_input().spawn().unwrap());
    });
}
