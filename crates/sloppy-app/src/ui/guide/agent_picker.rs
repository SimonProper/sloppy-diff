//! owner: D4-WP6 — 40 §7.1: AgentPicker
//! `get_agent_provider` is synchronous, so loading never shows past the first frame. The save runs off the
//! UI thread (it writes prefs), so `Saving AI provider…` shows while it does.

use std::rc::Rc;

use rune::{El, LiveRegion, TextStyle, Tx, col, row, text};
use sloppy_core::types::{AGENT_PROVIDERS, AgentProvider};

use crate::AppState;
use crate::bridge::Bridge;
use crate::ui::visual::primitives::depth;
use crate::ui::visual::theme::{Depth, Radius};
use crate::ui::visual::{Opt, PillSelect, pill_select, t, ty};

const TIP: &str = "AI provider for new questions and guides. Existing conversations keep their agent.";

/// `AppState.guide.picker`: loading, saving, failure, retry value (40 §7.1).
#[derive(Default)]
pub struct PickerState {
    /// `get_agent_provider` ran (on mount)
    pub loaded: bool,
    pub selected: Option<AgentProvider>,
    pub saving: bool,
    pub failure: String,
    /// what `Try again` saves; None reloads
    pub retry: Option<AgentProvider>,
}

fn load(s: &mut AppState) {
    let st = &mut s.guide.picker;
    st.loaded = true;
    st.failure.clear();
    st.retry = None;
    match sloppy_ai::get_agent_provider() {
        Ok(p) => st.selected = Some(p),
        Err(e) => st.failure = format!("Could not load the AI provider: {e}"),
    }
}

/// Save on change (40 §7.1): ignored while saving; optimistic, reverted on Err.
pub fn save(s: &mut AppState, b: &Bridge<AppState>, p: AgentProvider) {
    let st = &mut s.guide.picker;
    if !st.loaded || st.saving {
        return;
    }
    let previous = st.selected.replace(p);
    st.saving = true;
    st.failure.clear();
    st.retry = None;
    b.command(async move { sloppy_ai::set_agent_provider(p) }, move |s, _, r| {
        let st = &mut s.guide.picker;
        st.saving = false;
        match r {
            Ok(saved) => st.selected = Some(saved),
            Err(e) => {
                st.selected = previous;
                st.retry = Some(p);
                st.failure = format!("Could not save the AI provider: {e}");
            }
        }
    });
}

/// The `AI` pill select in D1's mode bar (40 §7.1).
pub fn agent_picker(s: &AppState, b: &Bridge<AppState>) -> El {
    let t = t();
    let st = &s.guide.picker;
    let loading = !st.loaded;

    let mut options: Vec<Opt<Option<AgentProvider>>> = AGENT_PROVIDERS
        .iter()
        .map(|&(p, label)| Opt {
            value: Some(p),
            label: label.into(),
            title: None,
        })
        .collect();
    if st.selected.is_none() {
        let label = if loading { "Loading…" } else { "Choose AI…" };
        options.insert(
            0,
            Opt {
                value: None,
                label: label.into(),
                title: None,
            },
        );
    }
    let on_change = {
        let b = b.clone();
        Rc::new(move |s: &mut AppState, _: &mut Tx, p: Option<AgentProvider>| {
            if let Some(p) = p {
                save(s, &b, p);
            }
        })
    };
    let select = pill_select(PillSelect {
        options,
        value: st.selected,
        on_change,
        label: "AI provider".into(),
        disabled: loading || st.saving,
    })
    .key("agent-picker/select")
    .help(TIP)
    .h(28.0)
    .max_w(128.0)
    .pl(8.0)
    .pr(28.0);

    let mut out = row()
        .key("agent-picker")
        .gap(6.0)
        .items_center()
        .child(text("AI").font(ty::META).color(t.faint).label("AI provider"))
        .child(depth(select, Depth::Raised))
        // the first layout is the mount: load the provider
        .on_layout(|s: &mut AppState, _| {
            if !s.guide.picker.loaded {
                load(s);
            }
        });
    if st.saving {
        out = out.child(
            text("Saving AI provider…")
                .font(ty::META)
                .role("status")
                .live_region(LiveRegion::Polite)
                .absolute(0.0, 0.0)
                .opacity(0.0),
        );
    }
    if !st.failure.is_empty() {
        out = out.child(failure(st, b));
    }
    out
}

/// The failure popover below-right of the picker, with `Try again` and `Dismiss`.
fn failure(st: &PickerState, b: &Bridge<AppState>) -> El {
    let t = t();
    let action = |key: &str, label: &str, weight: f32| {
        text(label)
            .key(format!("agent-picker/{key}"))
            .role("button")
            .focusable(true)
            .font(TextStyle { weight, ..ty::SMALL })
            .color(t.muted)
            .hover_group()
            .group_color(t.fg)
    };
    let retry = {
        let (b, again) = (b.clone(), st.retry);
        action("retry", "Try again", 500.0).on_press(move |s: &mut AppState| match again {
            Some(p) => save(s, &b, p),
            None => load(s),
        })
    };
    let dismiss = action("dismiss", "Dismiss", 400.0).on_press(|s: &mut AppState| s.guide.picker.failure.clear());
    let panel = col()
        .pin(None, Some(36.0), Some(0.0), None)
        .w(288.0)
        .radius(t.radius(Radius::Xxl))
        .border(1.0, t.line)
        .fill(t.surface)
        .px(12.0)
        .py(10.0)
        .role("alert")
        .live_region(LiveRegion::Assertive)
        .raise()
        .child(text(st.failure.clone()).font(ty::SMALL).color(t.del).wrap_anywhere())
        .child(row().mt(8.0).gap(12.0).items_center().child(retry).child(dismiss));
    depth(panel, Depth::Float)
}
