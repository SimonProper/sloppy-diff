//! owner: D8-WP10 — 80 §7.4: AgentPickers
//! `get_models` is a process-wide query in `s.agents.models`; the first mounted pickers start it.

use rune::{Cx, El, Tx, el, row, text};
use sloppy_core::types::{AgentProvider, EFFORTS, Effort, MODES, Mode, ModelOption, provider_label};

use super::On;
use crate::AppState;
use crate::ui::visual::primitives::pill_select::{Opt, PillSelect, pill_select};
use crate::ui::visual::theme::Radius;
use crate::ui::visual::{t, ty};

/// 80 §3.5, R104. D5 passes `mode: None, on_mode: None` (no mode picker).
pub struct PickersProps {
    pub repo: String,
    /// with `on_mode`: the permission-mode picker
    pub mode: Option<Mode>,
    pub model: String,
    pub effort: Effort,
    pub on_mode: Option<On<Mode>>,
    pub on_model: On<String>,
    pub on_effort: On<Effort>,
    /// the mode label mentions ⇧⇥
    pub shortcut: bool,
    /// `Codex` replaces the model and effort pickers with a name pill
    pub provider: AgentProvider,
}

/// The picked model stays a choice while the list loads, or when Claude Code no longer offers it.
pub fn model_options(listed: &[ModelOption], model: &str) -> Vec<Opt<String>> {
    let mut out: Vec<Opt<String>> = listed
        .iter()
        .map(|m| Opt {
            value: m.value.clone(),
            label: m.label.clone(),
            title: m.title.clone(),
        })
        .collect();
    if !listed.iter().any(|m| m.value == model) {
        let label = if model == "default" { "Default model" } else { model };
        out.insert(
            0,
            Opt {
                value: model.into(),
                label: label.into(),
                title: None,
            },
        );
    }
    out
}

/// `default`, the picked one, and the levels the picked model takes.
pub fn effort_options(levels: &[Effort], effort: Effort) -> Vec<Opt<Effort>> {
    EFFORTS
        .iter()
        .filter(|e| e.value == Effort::Default || e.value == effort || levels.contains(&e.value))
        .map(|e| Opt {
            value: e.value,
            label: e.label.into(),
            title: Some(e.title.into()),
        })
        .collect()
}

/// Starts `get_models(repo)` once per process (R30's cache), unless it is loaded, loading or failed.
fn load_models(s: &mut AppState, repo: &str) {
    let q = &s.agents.models;
    if q.current.is_some() || q.loading || q.error.is_some() {
        return;
    }
    let b = s.shell.bridge().clone();
    let repo = repo.to_string();
    let asked = repo.clone();
    b.query(s, |s| &mut s.agents.models, async move {
        sloppy_agents::get_models(&asked).await
    });
    // the same probe's other half
    b.query(s, |s| &mut s.agents.commands, async move {
        sloppy_agents::get_commands(&repo).await
    });
}

/// R104. The models come from `s.agents.models` (`get_models(repo)`).
pub fn agent_pickers(s: &AppState, cx: &mut Cx<AppState>, props: PickersProps) -> El {
    let t = t();
    // wraps where the field is narrow, the model's and effort's pills under the mode's
    let mut out = row().gap(6.0).items_center().flex_wrap().min_w(0.0);
    if let (Some(mode), Some(on_mode)) = (props.mode, props.on_mode) {
        let label = format!("Permission mode{}", if props.shortcut { ", ⇧⇥ to switch" } else { "" });
        out = out.child(pill_select(PillSelect {
            options: MODES
                .iter()
                .map(|m| Opt {
                    value: m.value,
                    label: m.label.into(),
                    title: Some(m.title.into()),
                })
                .collect(),
            value: mode,
            on_change: on_mode,
            label,
            disabled: false,
        }));
    }
    if props.provider == AgentProvider::Codex {
        let name = provider_label(props.provider);
        return out.child(
            row()
                .h(24.0)
                .px(10.0)
                .items_center()
                .radius(t.radius(Radius::Full))
                .border(1.0, t.line)
                .help(format!("Asked of {name} as it's set up"))
                .child(text(name).font(ty::SMALL).color(t.muted)),
        );
    }
    let listed = s.agents.models.current.as_deref().unwrap_or_default();
    let levels = listed
        .iter()
        .find(|m| m.value == props.model)
        .map(|m| m.efforts.as_slice())
        .unwrap_or_default();
    let mut pickers = row()
        .gap(6.0)
        .items_center()
        .flex_wrap()
        .shrink()
        .child(pill_select(PillSelect {
            options: model_options(listed, &props.model),
            value: props.model.clone(),
            on_change: props.on_model,
            label: "Model".into(),
            disabled: false,
        }));
    if !levels.is_empty() {
        pickers = pickers.child(pill_select(PillSelect {
            options: effort_options(levels, props.effort),
            value: props.effort,
            on_change: props.on_effort,
            label: "Effort".into(),
            disabled: false,
        }));
    }
    let repo = props.repo;
    let feed = el()
        .key("agent-pickers/models")
        .size(0.0, 0.0)
        .absolute(0.0, 0.0)
        .a11y_hidden()
        .on_layout_tx(move |s: &mut AppState, _, tx: &mut Tx| {
            let before = s.agents.models.loading;
            load_models(s, &repo);
            if before == s.agents.models.loading {
                tx.live_only();
            }
        });
    out.child(pickers).child(feed)
}
