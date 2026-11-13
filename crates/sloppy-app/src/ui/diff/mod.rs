//! owner: P0 (frozen wiring; INT after W1) — 31 §2: FileDiff, FileList, FindBar, toolbars, folds, find

pub mod column;
pub mod diff_rows;
pub mod file_diff;
pub mod file_list;
pub mod find;
pub mod find_bar;
pub mod folds;
pub mod model;
pub mod rows;
pub mod select;
pub mod skeleton;
pub mod toolbar;
pub mod view_state;

// the 31 §3 `ui::diff` surface (D3b-WP0)
pub use column::{Cap, page_column};
pub use diff_rows::diff_rows;
pub use file_diff::FileDiff;
pub use file_list::{FileListState, ListView, file_list};
pub use find::{FindSource, FindState, Match};
pub use find_bar::{find_actions, find_bar};
pub use folds::Folds;
pub use model::{Msg, RowItem};
pub use select::{Align, DiffCopy, DiffHost, Rect, RowIndex, RowRef};
pub use skeleton::diff_skeleton;
pub use toolbar::{changes_toolbar, layout_toggle};
pub use view_state::{DiffViewState, Drag, FileKey, FileViewState, Lens, Offer, RowAddr, WholeLoad};
