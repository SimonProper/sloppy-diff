//! owner: P0 (frozen wiring; INT after W1) — 80 §2: the Agents tab

pub mod band;
pub mod composer;
pub mod factory;
pub mod page;
pub mod palette;
pub mod pickers;
pub mod session_view;
pub mod settings;
pub mod sidebar;
pub mod subagent;
pub mod terminal_look;
pub mod terminal_panel;
pub mod terminal_shapes;
pub mod terminal_view;

use std::rc::Rc;

use crate::AppState;

/// A component's callback with a value (Rune handlers are `'static` closures over `&mut S`).
pub type On<T> = Rc<dyn Fn(&mut AppState, &mut rune::Tx, T)>;
/// A component's callback without a value.
pub type Handler = Rc<dyn Fn(&mut AppState, &mut rune::Tx)>;

// 02 §10.3: what D1 and D5 mount
pub use band::band;
pub use page::{AgentsUi, agents_page, page_of, refresh_queries};
pub use pickers::{PickersProps, agent_pickers};
pub use session_view::{SessionViewProps, session_view};
