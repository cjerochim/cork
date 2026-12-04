//! Worker fleets for Cork (HANDOFF 16).
//!
//! A fleet is a plain client. Models, pools and keywords live only here and
//! in the CLI: the board stores and filters ordinary labels, as in
//! Milestone 1, and knows nothing of models.

pub mod catalog;
pub mod config;
pub mod escalation;
pub mod routing;
pub mod say;
pub mod slots;
pub mod supervisor;
pub mod team;

pub use catalog::{Catalog, Model, Needs, Price, UnknownKeyword};
pub use config::{Fleet, Pool};
pub use routing::{Overlap, TaskFacts, Verdict};
pub use team::Teams;
