//! AlmostCAM's page in Rust: the classic HTML page rebuilt with egui over the engine and
//! labels crates (called in-process, no server). Desktop through `apps/almostcam`; the
//! crate keeps to what builds for wasm32 too.
//!
//! What the classic page has and what this page has so far: docs/page-parity.md.

pub mod catalog;
mod catalog_g2;
pub mod engine;
pub mod item;
pub mod takeoff;
pub mod ui;
pub mod units;

pub use takeoff::Takeoff;
pub use ui::{Page, PageSetup, Tab};
