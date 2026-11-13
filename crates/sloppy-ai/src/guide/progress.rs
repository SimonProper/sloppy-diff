//! owner: D4-WP4 — 40 §6.9: GuideProgress, apply_guide_event

use sloppy_core::types::GuideEvent;

/// The `follow_guide` item (40 §5, D4-R49 fold).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuideProgress {
    pub status: Option<String>,
    pub tools: Vec<String>,
    /// (start, stop)
    pub done: Option<(String, String)>,
    pub error: Option<String>,
}

pub fn start_progress() -> GuideProgress {
    GuideProgress::default()
}

/// Folds one event into the progress (D4-R49); `watch_job`'s fold.
pub fn apply_guide_event(mut p: GuideProgress, event: &GuideEvent) -> GuideProgress {
    match event {
        GuideEvent::Status { text } => p.status = Some(text.clone()),
        GuideEvent::Tool { text } => p.tools.push(text.clone()),
        GuideEvent::Done { start, stop } => p.done = Some((start.clone(), stop.clone())),
        GuideEvent::Error { message } => p.error = Some(message.clone()),
    }
    p
}
