//! owner: P0 (frozen wiring; INT after W1) — 50 §2: the diff's chats UI, lens, comment composer

pub mod added_lines;
pub mod comment_composer;
pub mod conversation;
pub mod hunk_excerpt;
pub mod layer;
pub mod lens;
pub mod peek;
pub mod question_list;
pub mod rows;
pub mod threads;
pub mod trail;

// 50 §3.2: what D1, D3b, D4, D7 and D8 use
pub use added_lines::added_lines;
pub use layer::{chats_layer, chats_layer_key};
pub use lens::{ChatsLensOpts, SessionRow, chats_lens};
pub use rows::{reveal, reveal_anchor};
pub use threads::{ChatMsg, Threads, ThreadsConfig};
