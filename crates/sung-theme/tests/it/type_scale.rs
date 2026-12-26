//! The type scale.

use sung_theme::type_scale::ALL;

/// The window gets the fonts of these ready before a page needs them; one that is missing would
/// hold up the first page that shows it.
#[test]
fn the_list_of_styles_has_all_of_them() {
    let source = include_str!("../../src/type_scale.rs");
    let named: Vec<&str> = source
        .lines()
        .filter_map(|line| line.strip_prefix("pub const ")?.split_once(": TextStyle ="))
        .map(|(name, _)| name)
        .collect();
    let list = source
        .split_once("pub const ALL")
        .map_or("", |(_, rest)| rest);
    for name in &named {
        assert!(
            list.contains(&format!("    {name},")),
            "{name} is not in it"
        );
    }
    assert!(named.len() > 10 && ALL.len() > named.len(), "{named:?}");
}
