//! owner: P0 (frozen wiring; INT after W1) — 50 §2, §7.10: shared chat UI (also used by D8)

pub mod composer;
pub mod diagram;
pub mod diagram_view;
pub mod editor;
pub mod header;
pub mod images;
pub mod lines_chip;
pub mod markdown;
pub mod refs;
pub mod step;
pub mod steps;
pub mod stream_text;
pub mod transcript;
pub mod turn_meta;
pub mod user_message;
pub mod working;

// 50 §3.2: what D1, D4, D7 and D8 mount
pub use composer::{Composer, composer};
pub use editor::field::{ChatFieldOpts, EditorOpts, EditorState, chat_field, editor};
pub use editor::markdown::{extension_of, lossless};
pub use header::{ChatHeader, Expand, chat_header};
pub use markdown::{MarkdownOpts, markdown, model_markdown};
pub use refs::{AnswerRefs, RefsUi};
pub use step::{StepKind, StepProps, step};
pub use steps::{Steps, steps};
pub use stream_text::{StreamText, StreamTextState, stream_text};
pub use transcript::{Transcript, transcript};
pub use turn_meta::{TurnMeta, turn_meta};
pub use user_message::{UserMessage, user_message};
pub use working::{Working, worked_for, working};
