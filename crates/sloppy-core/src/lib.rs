//! owner: P0 (frozen wiring; INT after W1) — 02 §2
//! What every domain builds against: shared types, errors, env, paths, prefs, cache, process helpers.
//! No Rune here.

pub mod cache;
pub mod chunk;
pub mod env;
pub mod error;
pub mod fixtures;
pub mod js;
pub mod json;
pub mod linkify;
pub mod log;
pub mod paths;
pub mod prefs;
pub mod process;
pub mod runtime;
pub mod serde_util;
pub mod timing;
pub mod types;

pub use chunk::chunk;
pub use env::init_for_tests;
pub use error::{Error, Failure, GitError, ProcessError, Result, error_message};
pub use log::{log, logged};
pub use prefs::prefs;
pub use runtime::{Live, init, live_result, spawn};
pub use timing::Timing;
