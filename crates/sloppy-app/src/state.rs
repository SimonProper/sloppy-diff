//! owner: P0 (frozen wiring; INT after W1) — 04 §2.6
//! The window state: one sub-struct per domain. Domains add fields only to their own sub-struct.

use crate::ui::agents::AgentsUi;
use crate::ui::chats::Threads;
use crate::ui::diff::{DiffViewState, FileListState};
use crate::ui::guide::GuideUi;
use crate::ui::pr::PrUi;
use crate::ui::shell::{PageState, Shell};
use crate::ui::visual::ThemeStore;

#[derive(Default)]
pub struct AppState {
    /// the window's actions and layers, as its last view pass attached them
    pub actions: crate::actions::Actions,
    pub shell: Shell,
    pub page: PageState,
    pub theme: ThemeStore,
    pub diff: DiffViewState,
    pub file_list: FileListState,
    pub guide: GuideUi,
    pub threads: Threads,
    pub pr: PrUi,
    pub agents: AgentsUi,
    /// the images waiting in the agents' and chats' fields
    pub images: crate::ui::chat::images::Pending,
    /// the `vim` pref, read at start (02 §4.4)
    pub vim_keys: bool,
}
