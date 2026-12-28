#![doc = include_str!("../README.md")]

mod ahead;
mod colour;
mod compositor;
mod cpu;
mod edge;
mod env;
mod group;
pub mod material;
mod motion;
mod piece;
mod render;
mod selection;
pub mod shape;
mod stage;

pub use compositor::{GlassCompositor, GlassPass, Warming, warm};
pub use edge::{Edge, scroll_edge};
pub use env::Env;
pub use group::{Group, Piece};
pub use material::{BODY_CONTRAST, Glass, SYMBOL_CONTRAST, Variant};
pub use render::MAX_PIECES;
pub use selection::Selection;
pub use stage::Stage;
