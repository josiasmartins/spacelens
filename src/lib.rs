//! SpaceLens engine: fast parallel disk scanning, duplicate detection and safe file removal.
//!
//! The GUI (`main.rs` + `app/`) is a thin layer on top of this crate, which keeps the engine
//! testable without opening a window.

pub mod cleanup;
pub mod discard;
pub mod format;
pub mod model;
pub mod protect;
pub mod scan;

pub use model::{DupGroup, ExtStat, FileEntry, FolderEntry, Msg, Progress, ScanData};
