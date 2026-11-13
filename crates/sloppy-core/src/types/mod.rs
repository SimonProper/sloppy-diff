//! owner: P0 (frozen wiring; INT after W1) — 02 §3
//! Every shared type. A type is defined only here (00 naming rules).

pub mod agents;
pub mod chats;
pub mod diff;
pub mod guide;
pub mod highlight;
pub mod page;
pub mod pr;
pub mod provider;
pub mod refs;
pub mod repos;
pub mod results;
pub mod theme;

pub use agents::*;
pub use chats::*;
pub use diff::*;
pub use guide::*;
pub use highlight::*;
pub use page::*;
pub use pr::*;
pub use provider::*;
pub use refs::*;
pub use repos::*;
pub use results::*;
pub use theme::*;
