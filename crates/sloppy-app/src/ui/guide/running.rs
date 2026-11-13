//! owner: D4-WP6 — 40 §7.3: GuideRunning
//! The rain blob over the status (1548510; the morph orb's shapes are not ported, so the blob
//! stands for every stage and the status is the agent's own).

use rune::{Color, El, LiveRegion, TextStyle, col, el, text};

use crate::AppState;
use crate::ui::visual::primitives::tool_text::tool_text_in;
use crate::ui::visual::theme::{Radius, alpha};
use crate::ui::visual::{RainOrbProps, rain_orb, t, ty};

/// The orb, status, range line and last tools of `s.guide.job` (40 §7.3).
/// `_plate`: what the old sorter figure stood on; the orb needs none.
// GAP(orb-theme-1): drop `_plate` once shell/page.rs (ui-round's) is free to edit.
pub fn guide_running(s: &AppState, _plate: Color) -> El {
    let t = t();
    let job = &s.guide.job;
    let status = job
        .progress
        .as_ref()
        .and_then(|p| p.status.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Starting the agent…".into());
    let orb = rain_orb(RainOrbProps {
        size: 96.0,
        label: status.clone(),
        color: t.fg,
        ..Default::default()
    })
    .mt(16.0)
    .mb(16.0);
    let status = text(status)
        .font(TextStyle::new(13.0, 500.0))
        .color(t.fg)
        .role("status")
        .live_region(LiveRegion::Polite);

    let n = job.commits;
    let range = format!(
        "{}..{} · {n} {}",
        short(&job.start),
        short(&job.stop),
        if n == 1 { "commit" } else { "commits" }
    );
    let mut out = col().gap(4.0).w_full().items_center().child(orb).child(status).child(
        el().w_full()
            .center()
            .child(text(range).font(ty::META.mono()).color(t.faint)),
    );

    let tools = job.progress.as_ref().map_or(&[][..], |p| &p.tools[..]);
    if !tools.is_empty() {
        let last = &tools[tools.len().saturating_sub(6)..];
        let r = t.radius(Radius::Xxl);
        let mut list = col()
            .mt(8.0)
            .w_full()
            .h(144.0)
            .justify_end()
            .gap(2.0)
            .radius(r)
            .clip_rounded(r)
            .border(1.0, t.line)
            .fill(alpha(t.subtle, 60.0))
            .px(12.0)
            .py(10.0);
        for (i, tool) in last.iter().enumerate() {
            let color = if i + 1 == last.len() { t.fg } else { t.muted };
            list = list.child(tool_text_in(tool, ty::META.mono(), Some(color)));
        }
        out = out.child(list);
    }
    out
}

fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}
