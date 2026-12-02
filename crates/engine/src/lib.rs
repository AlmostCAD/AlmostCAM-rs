//! AlmostCAM's duct engine: a job of duct fittings in, flat patterns out.
//!
//! Inside, every size is inches (the shop's own unit); what a person reads is feet and
//! inches. Every shop number - allowances, notches, reliefs, the nest - comes from the
//! standards file (`standards`), never from a pattern.
//!
//! The pipeline: [`job::Job`] reads the items file, [`pipeline::blanks_for_item`] turns
//! each item into cut-ready [`blank::Blank`]s (outlines with true arcs, bend lines).

pub mod accessories;
pub mod blank;
pub mod development;
pub mod drive_side;
pub mod dxf_import;
pub mod filler;
pub mod fittings;
pub mod geometry;
pub mod job;
pub mod machines;
pub mod mesh3d;
pub mod nest;
pub mod nest_picture;
pub mod notch;
pub mod notch_designer;
pub mod outline_check;
pub mod overkill;
pub mod params;
pub mod patterns;
pub mod pipeline;
pub mod pyjson;
pub mod rod_holes;
pub mod run;
pub mod scopes;
pub mod seam_map;
pub mod segmenting;
pub mod specs;
pub mod split;
pub mod standards;
pub mod stock_1d;

pub use blank::{Blank, PatternResult};
pub use job::{Item, Job, JobError};
pub use pipeline::{ItemOutput, blanks_for_item};
pub use run::{JobRun, run_job};
pub use standards::Standards;
