//! Pure domain logic. This crate performs no I/O so every rule is unit-testable.

pub mod detection;
pub mod director;
pub mod model;
pub mod naming;
pub mod planning;
pub mod stats;

pub use detection::{detect_sequences, Classification, Provenance, Sequence, SequenceKind};
pub use model::*;
pub use planning::{plan_clips, ClipMode, ClipPlan, PlanSettings, PlannedClip, PovKind, PovSelection};
