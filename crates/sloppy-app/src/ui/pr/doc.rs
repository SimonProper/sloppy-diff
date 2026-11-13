//! owner: D7-WP5 — 70 §3.4: gh_markdown() (§7.19)

use std::rc::Rc;

use rune::{Cx, El, Image};

use crate::AppState;
use crate::ui::chat::markdown::{GH_SCHEMES, MarkdownOpts, markdown};

/// The one rune-kit Markdown config for GitHub text: `md` is already sanitised (`body_md`), so D5's
/// `model_markdown` pre-pass is skipped. `size_px`: 13 for a PR body, 12.5 for a comment. Images come from the
/// GitHub allowlist through `Images` (R52); fences are highlighted, tasks read-only, the text one selection.
// ponytail: no memo (§7.19 keys it on the comment id, which this signature doesn't take), so it is rebuilt each
// view pass and picks up a decoded image that way; memo it at the call sites if comments show up in profiles.
// GAP(D7-pr-pages-2): links open through D5's `chat::markdown`, which opens any URL; the sanitiser (R54) has
// already dropped every scheme but http(s)/ftp/mailto/tel, so the second check of §7.19 waits for an opts hook.
// GAP(D7-pr-pages-3): `overflow-wrap: anywhere` isn't reachable on kit Markdown's inner texts.
pub fn gh_markdown(s: &AppState, _cx: &mut Cx<AppState>, md: &str, size_px: f32) -> El {
    let images =
        s.pr.images
            .clone()
            .map(|i| Rc::new(move |src: &str| i.get(src)) as Rc<dyn Fn(&str) -> Option<Image>>);
    markdown(
        md,
        MarkdownOpts {
            streaming: false,
            highlight: true,
            selectable: true,
            images,
            base_size: Some(size_px),
            // 70 §7.19: the second link check
            schemes: Some(GH_SCHEMES),
            on_ref: None,
            diagrams: None,
        },
    )
    .selection_group(true)
}
