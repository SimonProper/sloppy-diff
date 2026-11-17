//! owner: D5-WP6 — 50 §7.10: Working, worked_for

use rune::{El, LiveRegion, Spring, SpringPair, Transition, el, row, text};

use crate::ui::visual::type_ as ty;
use crate::ui::visual::{RainOrbProps, rain_orb, t};

#[derive(Default)]
pub struct Working {
    pub label: String,
    /// None = `Waiting for you`
    pub activity: Option<String>,
    pub children: Vec<El>,
}

pub fn working(p: Working) -> El {
    let t = t();
    // keyed: it's the last of its turn, and what comes in before it (a run of steps, the answer's text) would
    // otherwise take its place in the turn and it would be taken out and put back, its orb starting over
    let out = row()
        .key("working")
        .mt(2.0)
        .h(24.0)
        .gap(8.0)
        .items_center()
        .min_w(0.0)
        .live_region(LiveRegion::Polite);
    let Some(a) = p.activity else {
        return out
            .child(el().size(6.0, 6.0).radius(3.0).fill(t.r#mod))
            .child(text("Waiting for you").font(ty::UI).color(t.muted));
    };
    // the old one up and out as the new one comes up from below, in the same place (180 ms fly;
    // Rune lands it at once under reduced motion)
    let fly = |y: f32| Transition::offset(0.0, y).combined(Transition::opacity());
    let swap = Transition::asymmetric(fly(8.0), fly(-8.0))
        .springs(SpringPair::new(Spring::smooth(0.18, 0.0), Spring::smooth(0.18, 0.0)));
    let detail = if a.is_empty() { String::new() } else { format!("· {a}") };
    // the blob fills only about half its canvas, so the canvas is bigger than the row and the
    // margins keep the row's height and the label where it was
    out.child(
        rain_orb(RainOrbProps {
            size: 28.0,
            label: if a.is_empty() {
                "Working".into()
            } else {
                format!("Working: {a}")
            },
            color: t.fg,
            ..Default::default()
        })
        .mt(-2.0)
        .mb(-2.0)
        .mr(-4.0)
        .ml(-8.0),
    )
    .child(text(p.label).font(ty::UI.features(ty::TNUM)).color(t.muted))
    .child(
        row().min_w(0.0).shrink().child(
            text(detail)
                .key(format!("working/{a}"))
                .font(ty::UI)
                .color(t.faint)
                .truncate()
                .min_w(0.0)
                .shrink()
                .transition(swap),
        ),
    )
    .children(p.children)
}

/// `s = max(1, floor(ms/1000))`; `{s}s`, or `{m}m {s%60}s` from 60 s.
pub fn worked_for(ms: u64) -> String {
    let s = (ms / 1000).max(1);
    if s < 60 {
        format!("{s}s")
    } else {
        format!("{}m {}s", s / 60, s % 60)
    }
}
