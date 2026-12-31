//! What the crate promises, checked through its public API.

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "helpers here are only called by tests, where a failure should stop the test"
)]

mod adapts;
mod audit;
mod audit_gaps;
mod audit_gpu;
mod audit_life;
mod audit_sight;
mod choices;
mod components;
mod conditions;
mod connected;
mod controls;
mod dialog;
mod every;
mod feel;
mod hands;
mod history;
mod large;
mod material;
mod material3;
mod menus;
mod models;
mod notes;
mod odd;
mod opening;
mod optics;
mod outline;
mod progress;
mod readme;
mod resources;
mod rig;
mod screens;
mod sliders;
mod smooth;
mod soak;
mod start;
mod yields;
