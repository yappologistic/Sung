//! The README, against what it speaks of.

/// Whoever copies the quick start gets what `cargo run --example hello` shows.
#[test]
fn the_quick_start_is_the_example() {
    let example = include_str!("../../examples/hello/main.rs");
    let code = example.split_once("\n\n").unwrap().1;
    let readme = include_str!("../../README.md");
    assert!(readme.contains(&format!("```rust,no_run\n{code}```\n")));
}
