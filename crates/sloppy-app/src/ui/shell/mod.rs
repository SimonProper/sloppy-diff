//! owner: P0 (frozen wiring; INT after W1) — 10 §2, §3.2: app shell, router, page orchestrator, pickers
//! Re-exports the 10 §3.2 surface so callers write `ui::shell::<name>`.

pub mod browse;
pub mod files_host;
pub mod list_nav;
pub mod menu;
pub mod page;
pub mod palette;
pub mod pickers;
pub mod places;
pub mod resize;
pub mod router;
pub mod scroll_spy;
pub mod sidebar;
pub mod slow;
pub mod sticky;
pub mod strip;

pub use sloppy_core::types::page::{HEADER, modes};

pub use crate::page::{COMPARE_KEYS, url};
pub use list_nav::{ListNav, list_nav};
pub use menu::close_tab;
pub use page::{PageState, ShownDiff, View};
pub use pickers::commit_list::{CommitListProps, commit_list};
pub use pickers::ref_picker::{RefPickerProps, RefTab, ref_picker, ref_pill_picker};
pub use pickers::repo_list::{RepoListProps, repo_list};
pub use places::{Glyph, LAST_SESSION_KEY, Place, Signal, Tabs};
pub use resize::{Orientation, ResizeProps, resize_handle, stored_size};
pub use router::{Nav, ReloadDone, Shell, ShellEvent, invalidate_all, invalidate_page, refresh_queries, reload, root};
pub use scroll_spy::{ScrollSpy, current_index, reveal_in_list};
pub use sidebar::{PANEL_DEFAULT, PANEL_KEY, SidebarProps, diff_width, sidebar_layout};
pub use slow::Slow;
pub use strip::worktree_strip;
