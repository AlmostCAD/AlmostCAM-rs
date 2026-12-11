//! AlmostCAM's page in Rust: the classic HTML page rebuilt with egui over the engine and
//! labels crates (called in-process, no server). Desktop through `apps/almostcam`; the
//! crate keeps to what builds for wasm32 too.
//!
//! What the classic page has and what this page has so far: docs/page-parity.md.

pub mod announce;
pub mod catalog;
mod catalog_find;
mod catalog_g2;
pub mod cut;
pub mod engine;
pub mod estimate;
pub mod files;
pub mod computed;
pub mod estflat;
pub mod flat;
pub mod hand;
pub mod import;
pub mod item;
pub mod library;
pub mod jobfile;
pub mod jobtable;
pub mod labeldesign;
pub mod model3d;
pub mod licence;
pub mod scenedraw;
pub mod nest;
pub mod preview3d;
pub mod nestdraw;
pub mod nestopts;
pub mod pick;
pub mod printpdf;
pub mod segcut;
pub mod shell;
pub mod skip;
pub mod firstrun;
pub mod speclib;
pub mod standards;
pub mod stockask;
pub mod takeoff;
pub mod thumbs;
pub mod ui;
pub mod tips;
pub mod units;

pub use takeoff::Takeoff;
pub use ui::{AskWhat, Page, PageSetup, Tab, Then};
