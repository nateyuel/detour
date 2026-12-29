//! Repairs a day of field visits after something goes wrong.
//!
//! The crate does no input or output. It takes a [`Day`], hears what happened to
//! it, and proposes repairs. Nothing changes until one is applied, so it can be
//! tested and measured on its own.

mod day;
mod explain;
mod repair;
mod schedule;
pub mod search;

pub use day::{Away, Cause, Day, Disruption, Engineer, Job, JobId, Stop, Time, Travel, at};
pub use explain::Reason;
pub use repair::{Plan, Search};
