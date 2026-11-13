//! owner: P0 (frozen wiring; INT after W1) — 20 §2: themes, tokens, primitives, animations, theme editor
//! `t()` / `begin_frame` live in current.rs (04 §1 rule 3). The re-exports are the 20 §3 surface (D2-WP0).

pub mod anim;
pub mod css;
pub mod current;
pub mod editor;
pub mod icons;
pub mod motion;
pub mod primitives;
pub mod space;
pub mod store;
pub mod theme;
pub mod toggle;
pub mod type_;

/// Text roles (20 §7.13).
pub use type_ as ty;

pub use anim::rain_orb::{RainOrbProps, rain_orb};
pub use current::{begin_frame, t};
pub use editor::{ThemeEditorState, theme_editor};
pub use icons::{Icon, icon};
pub use motion::flash_overlay;
pub use primitives::bone::bone;
pub use primitives::button::{Look, Size, Variant, button, button_look};
pub use primitives::change_bar::change_bar;
pub use primitives::file_icon::file_icon;
pub use primitives::logo::logo;
pub use primitives::path_text::{path_text, path_text_split};
pub use primitives::pill_select::{PillSelect, pill_select};
pub use primitives::popover::{
    PopoverAlign, PopoverProps, PopoverSide, PopoverStack, TriggerProps, popover, popover_panel,
};
pub use primitives::search_field;
pub use primitives::segmented::{Opt, Segmented, segmented};
pub use primitives::spinner::{Spinner, spinner};
pub use primitives::status_badge::{FileStatus, status_badge};
pub use primitives::step_chip::{StepChip, step_chip};
pub use primitives::tool_text::tool_text;
pub use store::{CustomTheme, ThemeMode, ThemeSide, ThemeStore};
pub use theme::{
    Depth, FontStack, Radius, ScrollbarStyle, Shadow, TITLE_BAR_INSET_MAC, Theme, TokenStyle, alpha, mix, mix_oklab,
};
pub use toggle::{ToggleState, theme_toggle};
