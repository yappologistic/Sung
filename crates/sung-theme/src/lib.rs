//! Design tokens: colour roles, type, spacing, shape, layout measurements and springs.
//!
//! Every literal colour, size, radius and spring in the interface is here, each with the page or
//! token it comes from. "M" is a path on m3.material.io, "T" a generated token file of
//! `androidx.compose.material3`, "S" a source file beside them. One dp is one logical pixel.
//!
//! Colour is computed off the interface thread when the source changes and handed over whole.
//! Nothing here holds state.

pub mod accents;
pub mod contrast;
pub mod fields;
pub mod forms;
pub mod glow;
pub mod hct;
pub mod metrics;
pub mod motion;
mod own;
pub mod scheme;
pub mod shape;
pub mod space;
pub mod state;
mod theme;
pub mod tint;
pub mod type_scale;
pub mod wash;
pub mod weather;

pub use accents::ACCENTS;
pub use forms::{FORMS, Form, SQUARE};
pub use metrics::WindowClass;
pub use scheme::{Scheme, Theme, Variant};
pub use tint::Tint;
