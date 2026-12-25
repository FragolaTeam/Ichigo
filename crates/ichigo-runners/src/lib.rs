//! Wine/Proton runner catalogue and installation.

pub mod model;
pub mod service;
pub mod states;

pub use model::{prefix_name, Runner, RunnerProvider, RunnerStage};
pub use service::{is_cancelled, InstallCancelled, RunnerService};
pub use states::{RunnerRowState, RunnerUpdateState};
