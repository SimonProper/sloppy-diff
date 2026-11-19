//! owner: P0 (frozen wiring; INT after W1) — 00 target architecture, 04 §2.6
//! The sloppy-code Rune app: window state, bridge, navigation and every domain's UI.

pub mod actions;
pub mod bridge;
pub mod nav;
pub mod page;
pub mod repos;
pub mod scenes;
pub mod state;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod ui;

pub use state::AppState;
