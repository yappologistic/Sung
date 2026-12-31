//! What the desktop asks of every application. It goes before what was chosen here, and Settings
//! says so where it does.

use rune::Cx;
use sung_language::mark;

/// Under a switch that the desktop has decided.
pub(crate) const DECIDED: &str = mark!("The system asks for this");

/// The wishes that overrule a setting. The size of text and dark are no such: they hold only
/// until something is chosen here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Wishes {
    /// Stronger contrast.
    pub(crate) more_contrast: bool,
    /// Less movement.
    pub(crate) less_motion: bool,
    /// Nothing that can be seen through.
    pub(crate) less_transparency: bool,
}

impl Wishes {
    /// What it asks for now.
    pub(crate) fn of<A>(cx: &Cx<A>) -> Self {
        Self {
            more_contrast: cx.system_increased_contrast(),
            less_motion: cx.system_reduced_motion(),
            less_transparency: cx.system_reduced_transparency(),
        }
    }
}
