//! Crash test for package-install settings.
//!
//! [`cases`] describes the attacks and the normal installs, [`package`] turns them into harmless
//! packages, [`registry`] serves those from this machine, [`settings`] lists the configurations to
//! try, [`runner`] lets the real package managers install, and [`report`] prints what happened.

pub mod archive;
pub mod cases;
pub mod package;
pub mod registry;
pub mod report;
pub mod runner;
pub mod settings;
pub mod time;
