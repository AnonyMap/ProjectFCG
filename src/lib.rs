//! ProjectFCG: a Gantt-chart project scheduler modelled on Microsoft Project.
//!
//! The library holds the scheduling engine and the document model; the
//! `app` module is the egui desktop front end.

pub mod analysis;
pub mod reports;
pub mod scenarios;
pub mod simulation;
pub mod app;
pub mod board;
pub mod calendar;
pub mod calendars;
pub mod custom_fields;
pub mod duration;
pub mod earned_value;
pub mod exchange;
pub mod format;
pub mod history;
pub mod io;
pub mod jira;
pub mod leveling;
pub mod model;
pub mod mspdi;
pub mod mpp;
pub mod ops;
pub mod pdf;
pub mod portfolio;
pub mod recovery;
pub mod recurring;
pub mod releases;
pub mod resources;
pub mod risks;
pub mod sanitize;
pub mod schedule;
pub mod system;
pub mod tracking;
pub mod views;
pub mod work;

pub use model::{Project, Task};
pub use schedule::schedule;
