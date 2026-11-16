//! owner: D8-WP10 — 80 §7.2: SessionView
//! Element keys. What's a session's own sits under the prefix `agents/<id>` (docked: `chat-dock/agents/<id>`,
//! 02 §4.4): what scrolls (the prefix itself), `{p}/transcript`, `{p}/steps/<first step>`, `{p}/turn/<item>`,
//! `{p}/approval/<id>/{allow,always,deny}`, `{p}/stop/<task>`, `{p}/busy/{fork,force,cancel}`, `{p}/queued`,
//! `{p}/review`, `{p}/feed/…` (the marker whose layout runs the old `$effect`s) and the field's text. The frame
//! around it is keyed without the id (`agents/frame`, `agents/foot`, the Composer's `agents/composer…`), so
//! another session keeps it: the card and its pickers don't come in again, only what they show changes.
//!
//! Wiring for the mounters (gaps/D8-WP10.md): `poll` belongs in `router::poll` (the 1 s clock and the 10 s
//! outgoing timeout). ⌘. is the `session.stop` action on the agents page, and `session_key` while focus is
//! under `chat-dock/agents/` when docked.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::time::Duration;

use futures::StreamExt;
use rune::{Color, Cx, El, Key, KeyEvent, ScrollSpec, TextStyle, Tx, col, el, row, text};
use sloppy_agents::steps::{Shown, Step, fold_steps, summarize};
use sloppy_core::Result;
use sloppy_core::js::{js_round, to_fixed};
use sloppy_core::json::now_ms;
use sloppy_core::prefs::{keys, prefs};
use sloppy_core::types::{
    AgentProvider, Anchor, Decision, Effort, Item, Mode, Session, SessionStatus, Task, cycles_mode, next_mode,
};

use super::On;
use super::band::band;
use super::pickers::{PickersProps, agent_pickers};
use super::subagent::subagent;
use crate::AppState;
use crate::bridge::{Bridge, LiveHandle, LiveQuery};
use crate::nav::Location;
use crate::ui::chat::editor::field::{ChatFieldOpts, EditorState, chat_field};
use crate::ui::chat::{AnswerRefs, StreamText, StreamTextState, stream_text};
use crate::ui::chat::{
    Composer, MarkdownOpts, StepKind, StepProps, Steps, TurnMeta, UserMessage, Working, composer, markdown,
    model_markdown, step, steps, turn_meta, user_message, worked_for, working,
};
use crate::ui::shell::Nav;
use crate::ui::visual::primitives::button::disabled;
use crate::ui::visual::{Look, Size, Variant, alpha, button, button_look, t, ty};

mod actions;
mod body;
mod notices;

pub use self::actions::*;
use self::{body::*, notices::*};

/// Rewrites the text before it is sent. GAP(D8-WP0-1): takes the state, because D1's reads `threads.attached`.
pub type Attach = Rc<dyn Fn(&mut AppState, &str) -> String>;

/// 80 §3.5. Mounted by the agents page and, docked, by D1's chat panel.
pub struct SessionViewProps {
    /// main checkout
    pub repo: String,
    pub id: String,
    pub branch: String,
    /// href of "Review changes"; "" when docked
    pub review: String,
    /// with the fork's id
    pub on_fork: On<String>,
    /// scrolls by itself, ⌘. only inside it, no Band
    pub docked: bool,
    /// shown above the field
    pub attached: Option<El>,
    pub attach: Option<Attach>,
    pub on_jump: On<Anchor>,
}

/// D8-WP10's view state (R96–R98: the `follow_session` slot, outgoing, sending, busy, stopping, open agents…).
/// One per window: showing another session resets it (the drafts live in `AgentsUi.drafts`).
#[derive(Default)]
pub struct SessionViewState {
    /// (repo, id) the slot follows
    pub following: Option<(String, String)>,
    pub live: LiveQuery<Session>,
    pub failure: String,
    pub sending: bool,
    /// ms since another Claude Code wrote to the session, when a message waits on that
    pub busy: Option<u64>,
    /// a message sent, shown at once rather than when the server has it
    pub outgoing: Option<String>,
    /// ms
    pub sent_at: f64,
    /// ms; ticks every 1 s while working (`poll`)
    pub now: f64,
    /// the item count when the session first arrived
    pub opened: Option<usize>,
    /// the `done_at` last acted on
    pub seen_done: f64,
    /// the agents asked to stop
    pub stopping: HashSet<String>,
    /// the tool steps opened (an Agent/Task one follows its subagent while open)
    pub open_steps: HashSet<String>,
    /// per open Agent/Task tool: what `follow_subagent` last gave (absent: nothing yet)
    pub subagents: HashMap<String, Option<Vec<Item>>>,
    subagent_feeds: HashMap<String, LiveHandle>,
    /// the field; its text is `drafts[id]`
    pub field: EditorState,
    /// the scroller's height, so the column fills it (the old `min-h: 100dvh - 92px`)
    pub viewport: f32,
    /// what the pickers last showed (mode, model, effort), kept from one session to the next: they stay up
    /// while the next one is read
    pub pickers: Option<(Mode, Option<String>, Option<Effort>)>,
    /// one StreamText state per text item index. A RefCell so the view can add the missing ones before it
    /// lends them out: StreamText keys its frames by the state's address.
    texts: RefCell<HashMap<usize, StreamTextState>>,
    /// the `on_fork` of the fork in flight (a command's `done` must be Send)
    on_fork: Option<On<String>>,
}

// ---------------------------------------------------------------------------------------------
// Formatting (R99, R101)

/// `max(1, round(ms/1000))s`
pub fn seconds(ms: Option<f64>) -> String {
    format!("{}s", js_round(ms.unwrap_or(0.0) / 1000.0).max(1.0))
}

pub fn money(usd: f64) -> String {
    if usd < 0.001 {
        "<$0.001".into()
    } else {
        format!("${}", to_fixed(usd, if usd < 0.1 { 3 } else { 2 }))
    }
}

pub fn tokens(n: u64) -> String {
    if n < 1000 {
        n.to_string()
    } else {
        format!("{}k", to_fixed(n as f64 / 1000.0, if n < 10_000 { 1 } else { 0 }))
    }
}

/// R101's busy banner text.
pub fn busy_text(busy: u64) -> String {
    let minutes = js_round(busy as f64 / 60_000.0);
    let ago = if minutes < 1.0 {
        "less than a minute".to_string()
    } else {
        format!("{minutes} min")
    };
    format!(
        "This session was used in another Claude Code {ago} ago and may still be open there. Sending from both would make them lose track of each other."
    )
}

fn doing(task: &Task) -> String {
    match &task.doing {
        Some(d) => format!("{}: {d}", task.description),
        None => task.description.clone(),
    }
}

/// ms since the epoch for Claude Code's `…T…Z` timestamps; None for anything else.
// ponytail: only the UTC `Z` form the app writes (sloppy-app has no date crate); Date.parse takes more
fn iso_ms(iso: &str) -> Option<f64> {
    let s = iso.strip_suffix('Z')?;
    let (date, time) = s.split_once('T')?;
    let mut d = date.splitn(3, '-').map(|x| x.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let (hms, frac) = time.split_once('.').unwrap_or((time, "0"));
    let mut t = hms.splitn(3, ':').map(|x| x.parse::<i64>().ok());
    let (h, min, sec) = (t.next()??, t.next()??, t.next()??);
    let fraction: f64 = format!("0.{frac}").parse().ok()?;
    // days from civil (Howard Hinnant)
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 86_400 + h * 3600 + min * 60 + sec) as f64 + fraction) * 1000.0)
}

/// R99 `step_text`
fn step_text(name: &str, title: &str, id: &str, tasks: &[Task]) -> String {
    let verb = match name {
        "Read" => "Reading",
        "Grep" | "Glob" => "Searching",
        other => other,
    };
    let mut out = format!("{verb} {title}").trim().to_string();
    if let Some(d) = task_of(tasks, id).and_then(|t| t.doing.as_deref()) {
        out.push_str(&format!(" · {d}"));
    }
    out
}

fn task_of<'a>(tasks: &'a [Task], tool: &str) -> Option<&'a Task> {
    tasks.iter().find(|t| t.tool_use_id.as_deref() == Some(tool))
}

fn is_queued(i: &Item) -> bool {
    matches!(i, Item::User { queued: true, .. })
}

// ---------------------------------------------------------------------------------------------
// Derived values (R96, R98)

struct View<'a> {
    session: Option<&'a Session>,
    running: bool,
    open: bool,
    last: Option<&'a Item>,
    tasks: &'a [Task],
    working: bool,
    background: bool,
}

fn derive<'a>(sv: &'a SessionViewState, repo: &str, id: &str) -> View<'a> {
    let mine = sv.following.as_ref().is_some_and(|(r, i)| r == repo && i == id);
    let session = sv.live.q.current.as_ref().filter(|_| mine);
    let status = session.map(|x| x.status);
    let running = matches!(status, Some(SessionStatus::Running | SessionStatus::Starting));
    let tasks = session.and_then(|x| x.tasks.as_deref()).unwrap_or_default();
    let outgoing = sv.outgoing.is_some() && mine;
    View {
        session,
        running,
        open: status.is_some_and(|s| s != SessionStatus::Closed),
        last: session.and_then(|x| x.items.iter().rfind(|i| !is_queued(i))),
        tasks,
        working: running || outgoing || !tasks.is_empty(),
        background: !running && !outgoing && !tasks.is_empty(),
    }
}

fn started_at(v: &View, sv: &SessionViewState) -> f64 {
    let asked = v.session.and_then(|x| {
        x.items.iter().rev().find_map(|i| match i {
            Item::User { at, queued: false, .. } if !at.is_empty() => Some(at.as_str()),
            _ => None,
        })
    });
    match asked.and_then(iso_ms) {
        Some(at) if v.running => at,
        _ => sv.sent_at,
    }
}

/// R98: what it is on, after "Working for 12s"; None when it waits on you.
fn activity(v: &View, sv: &SessionViewState) -> Option<String> {
    if !v.running && !v.tasks.is_empty() {
        return Some(if v.tasks.len() == 1 {
            doing(&v.tasks[0])
        } else {
            String::new()
        });
    }
    let starting = v.session.is_some_and(|x| x.status == SessionStatus::Starting);
    if starting || !v.running {
        let slow = sv.now - started_at(v, sv) > 3000.0;
        return Some(if slow {
            "starting Claude Code".into()
        } else {
            String::new()
        });
    }
    Some(match v.last {
        Some(Item::Approval { decision: None, .. }) => return None,
        Some(Item::Tool {
            done: false,
            id,
            name,
            title,
            ..
        }) => {
            // several at once would swap too fast to read
            let waited_on = v.tasks.iter().filter(|t| !t.background).count();
            if waited_on > 1 {
                format!("{waited_on} agents running")
            } else {
                match task_of(v.tasks, id) {
                    Some(task) => doing(task),
                    None => format!("{name} {title}").trim().to_string(),
                }
            }
        }
        Some(Item::Thinking { .. }) => "Thinking".into(),
        Some(Item::Text { .. }) => "Writing".into(),
        _ => String::new(),
    })
}

fn label(v: &View, sv: &SessionViewState) -> String {
    if v.running || sv.outgoing.is_some() {
        format!(
            "Working for {}",
            worked_for((sv.now - started_at(v, sv)).max(0.0) as u64)
        )
    } else if v.tasks.len() == 1 {
        "An agent in the background".into()
    } else {
        format!("{} agents in the background", v.tasks.len())
    }
}

/// R96–R102. The draft is `s.agents.drafts[id]`.
pub fn session_view(s: &AppState, cx: &mut Cx<AppState>, mut props: SessionViewProps) -> El {
    let t = t();
    // what's the session's own (its transcript, what scrolls, its field's text) is keyed by its id and starts
    // over with another session; the frame around it (the composer's card, its pickers, the foot) is keyed
    // alike for every session, so Rune keeps it from one to the next and only what it shows changes
    let chrome = if props.docked { "chat-dock/agents" } else { "agents" };
    let prefix = format!("{chrome}/{}", props.id);
    BUILDING.set((prefix.clone(), props.repo.clone(), props.id.clone()));
    let sv = &s.agents.session_view;
    let v = derive(sv, &props.repo, &props.id);

    let column = col()
        .key(format!("{prefix}/transcript"))
        .w_full()
        .max_w(768.0)
        .px(12.0)
        .pt(16.0)
        .pb(24.0)
        .gap(8.0)
        .children(transcript(s, cx, &props, &prefix, &v));
    let column = row().w_full().justify_center().child(column);
    let field = field(s, cx, &mut props, chrome, &prefix, &v);

    // the marker re-keys on what its `sync` reads, and every second while working
    let mut h = DefaultHasher::new();
    (
        &props.repo,
        &props.id,
        v.session
            .map(|x| (x.items.len(), x.status as u8, x.done_at.map(f64::to_bits))),
        sv.outgoing.is_some(),
        v.working,
        (sv.now / 1000.0) as u64,
    )
        .hash(&mut h);
    let (repo, id) = (props.repo.clone(), props.id.clone());
    let feed = el()
        .key(format!("{prefix}/feed/{:x}", h.finish()))
        .size(0.0, 0.0)
        .absolute(0.0, 0.0)
        .a11y_hidden()
        .on_layout_tx(move |s: &mut AppState, _, tx: &mut Tx| sync(s, tx, &repo, &id));

    if props.docked {
        // as tall as the panel, scrolling by itself; ⌘. only from in here
        return col()
            .key(format!("{chrome}/frame"))
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .on_key(session_key)
            .child(
                col()
                    .key(prefix.clone())
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll(ScrollSpec { stick_bottom: true })
                    .child(column),
            )
            .child(field)
            .child(feed);
    }

    let title = v.session.map_or("…".to_string(), |x| x.title.clone());
    let mut bar = vec![
        col()
            .min_w(0.0)
            .shrink()
            .child(
                text(title)
                    .font(
                        TextStyle {
                            weight: 500.0,
                            ..ty::UI
                        }
                        .lh(16.0),
                    )
                    .color(t.fg)
                    .truncate(),
            )
            .child(
                text(props.branch.clone())
                    .font(TextStyle::new(11.0, 400.0).mono().lh(16.0))
                    .color(t.muted)
                    .truncate(),
            ),
        el().grow(1.0),
    ];
    if v.session.is_some() {
        let look = Look {
            size: Size::Sm,
            ..Look::default()
        };
        let review = props.review.clone();
        bar.push(
            button_look(look, row())
                .key(format!("{prefix}/review"))
                .role("link")
                .focusable(true)
                .help("Review what the agent changed in this worktree")
                .child(look.label("Review changes"))
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
                    if let Some(to) = Location::parse_href(&review) {
                        let b = bridge(s);
                        s.shell.navigate(to, Nav::default(), &b, tx);
                    }
                }),
        );
    }
    // the field floats at the foot, what scrolls under it fading out above it. Pinned to the view's foot, not
    // stuck inside what scrolls: a sticky footer is placed from the height it will have, so while lines added
    // above the field ease in its foot left the view's and came back down. Pinned, it grows upwards.
    let foot_key = format!("{chrome}/foot");
    let foot_h = cx.layout_size(&foot_key).map_or(0.0, |r| r[1]);
    let footer = col()
        .key(foot_key)
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .pt(24.0)
        .linear_gradient(0.0, [(0.0, t.canvas), (0.7, t.canvas), (1.0, alpha(t.canvas, 0.0))])
        .child(
            row()
                .w_full()
                .justify_center()
                .child(col().w_full().max_w(768.0).px(12.0).pb(8.0).child(field)),
        );
    // R102 ⌘. on the page (docked, the dock's own keys)
    s.actions
        .attach([crate::actions::Action::new("session.stop", "Stop", |s, _| stop(s))
            .keys(&["super+period"])
            .when(is_running)]);
    // as tall as the page under its header; what scrolls ends above the field, by the field's height
    let scroller = col()
        .key(prefix.clone())
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: true })
        .on_layout_tx(|s: &mut AppState, r: [f32; 4], tx: &mut Tx| {
            let sv = &mut s.agents.session_view;
            if (sv.viewport - r[3]).abs() < 0.5 {
                return tx.live_only();
            }
            sv.viewport = r[3];
        })
        .child(
            col()
                .w_full()
                .min_h(sv.viewport)
                .child(band(bar))
                .child(column.grow(1.0).items_start())
                .child(el().key(format!("{prefix}/foot-room")).h(foot_h)),
        )
        .child(feed);
    col()
        .key(format!("{chrome}/frame"))
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(scroller)
        .child(footer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(seconds(Some(2400.0)), "2s");
        assert_eq!(seconds(Some(200.0)), "1s");
        assert_eq!(seconds(None), "1s");
        assert_eq!(seconds(Some(2500.0)), "3s");
        assert_eq!(money(0.0004), "<$0.001");
        assert_eq!(money(0.0125), "$0.013");
        assert_eq!(money(0.1), "$0.10");
        assert_eq!(money(1.234), "$1.23");
        assert_eq!(tokens(999), "999");
        assert_eq!(tokens(1234), "1.2k");
        assert_eq!(tokens(12_345), "12k");
        assert_eq!(tokens(12_500), "13k");
    }

    #[test]
    fn busy_banner() {
        assert!(busy_text(20_000).starts_with("This session was used in another Claude Code less than a minute ago"));
        assert!(busy_text(150_000).contains(" 3 min ago and may still be open there. Sending from both"));
    }

    #[test]
    fn iso() {
        assert_eq!(iso_ms("2026-01-01T00:00:00.000Z"), Some(1_767_225_600_000.0));
        assert_eq!(iso_ms("1970-01-01T00:00:01.5Z"), Some(1500.0));
        assert_eq!(iso_ms("nope"), None);
    }

    #[test]
    fn step_texts() {
        let task = Task {
            id: "k".into(),
            tool_use_id: Some("t".into()),
            description: "Audit".into(),
            background: false,
            doing: Some("Reading a.ts".into()),
        };
        assert_eq!(step_text("Read", "a.ts", "x", &[]), "Reading a.ts");
        assert_eq!(step_text("Glob", "*.ts", "x", &[]), "Searching *.ts");
        assert_eq!(step_text("TodoWrite", "", "x", &[]), "TodoWrite");
        assert_eq!(step_text("Agent", "Audit", "t", &[task]), "Agent Audit · Reading a.ts");
    }
}
