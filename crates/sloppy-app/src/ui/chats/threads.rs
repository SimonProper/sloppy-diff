//! owner: D5-WP3 — 50 §5.3, §6.6 R50–R71: the Threads state struct + ChatMsg
//! Mutating methods are sync and end in `settle()` (R65–R68, R70 + the typed persist). The effects that need
//! the rest of the window (R69 `?ask`, R71 `threads_changed`) run in `sync(s, b, tx)`, which every async
//! result handler here calls and D1 calls after its own writes (gaps/D5-WP3.md).

use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use futures::StreamExt;
use rune::Tx;
use serde::{Deserialize, Serialize};
use sloppy_chat::{Answer, ChatRequest, ChatResponse, Mentionable};
use sloppy_core::Error;
use sloppy_core::prefs::{Prefs, keys, prefs};
use sloppy_core::types::{
    Anchor, ContextRef, DiffFile, Effort, Elsewhere, LineSpan, Message, Question, Replying, ReviewTarget, Role, Scope,
    Side, Suggestion, Thread, find_hunk, lines_of, span_label,
};

use crate::AppState;
use crate::bridge::{Bridge, LiveHandle};
use crate::ui::chat::editor::field::EditorState;
use crate::ui::chat::stream_text::StreamTextState;
use crate::ui::shell::Nav;

mod asking;
mod drafting;

/// An answer streaming now.
#[derive(Debug, Clone)]
pub struct Live {
    pub answer: Answer,
    /// + wall ms for display
    pub started_at: Instant,
}

/// `Anchor & { section? }`: lines or a whole file added to a chat.
#[derive(Debug, Clone, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    #[serde(flatten)]
    pub anchor: Anchor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
}

/// A PR comment being composed, or put away at its lines.
#[derive(Debug, Clone, PartialEq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<LineSpan>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// element key of the button it floats under, e.g. `chat-{anchor}` (was a DOM id; same string)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(default)]
    pub text: String,
}

/// The keyboard line pick (D3b reads it for row styling, D3b-R35).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub hunk: String,
    pub head: usize,
    pub anchor: usize,
    pub side: Option<Side>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Live,
    Error,
    Unread,
    Seen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Intent {
    #[default]
    Ask,
    Comment,
}

/// What D1 feeds `configure` (50 §5.2).
#[derive(Debug, Clone)]
pub struct ThreadsConfig {
    pub repo: String,
    pub from: String,
    pub to: String,
    pub scope: Scope,
    pub threads: Arc<Vec<Thread>>,
    /// bumped only when the page re-loads threads (D5-R60)
    pub threads_version: u64,
    pub files: Arc<Vec<DiffFile>>,
    pub pr: Option<u64>,
    pub branch: Option<String>,
    pub pr_id: Option<String>,
    pub pending: bool,
    pub avatar: String,
}

impl Default for ThreadsConfig {
    fn default() -> Self {
        ThreadsConfig {
            repo: String::new(),
            from: String::new(),
            to: String::new(),
            scope: Scope::worktree(),
            threads: Arc::default(),
            threads_version: 0,
            files: Arc::default(),
            pr: None,
            branch: None,
            pr_id: None,
            pending: false,
            avatar: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    pub repo: String,
    pub number: u64,
    pub pr: String,
    pub commit: String,
    pub pending: bool,
    pub avatar: String,
}

/// The hovered marker (D3b sets it 300 ms after hover).
#[derive(Debug, Clone, PartialEq)]
pub struct Peek {
    pub id: String,
    pub x: f32,
    pub y: f32,
}

/// Model/effort picked in a chat since its last question.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tuned {
    pub model: Option<String>,
    pub effort: Option<Effort>,
}

/// `add({span?, path?, section?, text = "", fresh = false})` (D5-R55).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AddOpts {
    pub span: Option<LineSpan>,
    pub path: Option<String>,
    pub section: Option<String>,
    pub text: String,
    pub fresh: bool,
}

/// `ask(.., {retry})` (D5-R59).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChatOpts {
    pub retry: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FollowError {
    /// the job is gone → `lost`
    NotFound,
    /// → `fail(id, msg)`
    Other(String),
}

/// What `comment_on_review` did (D7-R41).
pub type CommentResult = sloppy_gh::Added;

/// Async results, delivered through `AppHandle::update` (50 §6.6.3).
#[derive(Debug, Clone)]
pub enum ChatMsg {
    /// ask() completion → upsert/clear/follow
    Asked {
        req: u64,
        result: Result<ChatResponse, String>,
    },
    /// a follow stream item
    Answer {
        id: String,
        answer: Answer,
    },
    /// NotFound → lost, Other(msg) → fail
    FollowEnded {
        id: String,
        result: Result<(), FollowError>,
    },
    Removed {
        id: String,
        result: Result<(), String>,
    },
    /// suggestion cards / composer
    Commented {
        key: String,
        result: Result<CommentResult, String>,
    },
    Elsewhere {
        scope: Scope,
        result: Result<Vec<Elsewhere>, String>,
    },
}

/// `AppState.threads` (50 §5.3, 1:1 with the TS class).
#[derive(Default)]
pub struct Threads {
    pub config: ThreadsConfig,
    /// saved threads; replaced only when `threads_version` changes
    pub list: Vec<Thread>,
    pub live: HashMap<String, Live>,
    pub draft: Option<Draft>,
    pub drafts: Vec<Draft>,
    pub composing: bool,
    pub cursor: Option<Cursor>,
    pub replies: BTreeMap<String, String>,
    /// key "" = the new chat, "session:<id>" = an agent session
    pub attached: BTreeMap<String, Vec<Added>>,
    pub lost: HashMap<String, bool>,
    pub panel: bool,
    /// pref `sloppy-code:chat-model` ‖ "default"
    pub model: String,
    pub effort: Effort,
    pub tuned: HashMap<String, Tuned>,
    /// "session:<id>" while the panel shows an agent session (D1)
    pub into: Option<String>,
    pub open: Option<String>,
    pub new_chat: String,
    pub expanded: bool,
    pub opening: Option<String>,
    pub peek: Option<Peek>,
    pub seen: HashMap<String, u32>,
    pub trail_open: bool,
    pub intent: Intent,
    /// The page's `@` candidates (D1-R89; replaces the Svelte `setMentions` context). Rich fields read it.
    pub mentionable: Mentionable,
    /// D5-R55 step 9 (the old `FocusRequest::ChatField`): the visible composer field takes the focus and clears it.
    pub focus_field: bool,
    /// `ask()` outcomes by request id: the thread id, or the error text. The caller takes its entry (§6.6.3).
    pub asked: HashMap<u64, Result<String, String>>,
    /// `comment()` outcomes by the caller's key.
    pub commented: HashMap<String, Result<CommentResult, String>>,
    /// `remove()` outcomes by thread id.
    pub removed: HashMap<String, Result<(), String>>,
    /// The last `other_threads` result the lens asked for, with the scope it was for.
    pub elsewhere: Option<(Scope, Result<Vec<Elsewhere>, String>)>,
    /// The panel's rich fields (D5-WP7): "" = the new chat, a thread id = its follow-up, "composer" = the PR
    /// comment. Their text is mirrored in `new_chat` / `replies` / `draft`, which is what persists.
    pub fields: HashMap<String, EditorState>,
    /// The answers' StreamTexts (D5-WP7), by `{thread}/{message index}`.
    pub streams: HashMap<String, StreamTextState>,
    /// the answers' refs opened, and the files read for them (refs-svg)
    pub refs: crate::ui::chat::refs::RefsUi,

    /// None = the app's `prefs()`
    prefs: Option<&'static Prefs>,
    /// the typed key last restored (D5-R65); None before the first settle
    restored: Option<String>,
    /// `config.threads_version` the list was last taken from (D5-R60)
    list_from: Option<u64>,
    /// bumped whenever this file changes `list` (D5-R71)
    list_version: u64,
    /// the fingerprint last told to the diff viewer (D5-R71)
    notified: Option<u64>,
    /// the `?ask` value last mirrored (D5-R69); None before the first `sync`
    chat_param: Option<Option<String>>,
    next_req: u64,
    /// in-flight asks: (thread, retry)
    requests: HashMap<u64, (Option<String>, bool)>,
    /// open follow streams; dropping one stops it
    follows: HashMap<String, LiveHandle>,
}

/// What was typed and not sent yet, kept per diff (50 §5.2).
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Typed {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    draft: Option<Draft>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    drafts: Option<Vec<Draft>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    replies: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    new_chat: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attached: Option<BTreeMap<String, Vec<Added>>>,
}

/// Whether two comments are about the same lines, or the same whole file.
fn same_about(a: &Draft, b: &Draft) -> bool {
    a.path == b.path && a.span == b.span
}

/// What the server is sent of lines added to a chat.
fn context_ref(a: &Added) -> ContextRef {
    match lines_of(&a.anchor) {
        Some(span) => ContextRef::Span(span),
        None => ContextRef::Path {
            path: a.anchor.path.clone(),
        },
    }
}

/// Answers that came back, failed ones not counted.
fn answers(t: &Thread) -> u32 {
    t.messages
        .iter()
        .filter(|m| m.role == Role::Assistant && m.error.is_none())
        .count() as u32
}

impl Threads {
    /// A store over another `Prefs` (tests); `Default` uses the app's `prefs()`.
    pub fn with_prefs(prefs: &'static Prefs) -> Self {
        Threads {
            prefs: Some(prefs),
            ..Default::default()
        }
    }

    fn prefs(&self) -> &'static Prefs {
        self.prefs.unwrap_or_else(prefs)
    }

    /// Applies the page's config; `list` is replaced only when `threads_version` changed (D5-R60).
    pub fn configure(&mut self, cfg: ThreadsConfig) {
        if self.list_from != Some(cfg.threads_version) {
            self.list_from = Some(cfg.threads_version);
            self.list = cfg.threads.to_vec();
            self.list_version += 1;
            // the panel's state of chats no longer listed goes with them
            let listed = |id: &str| self.list.iter().any(|t| t.id == id);
            self.fields.retain(|k, _| k.is_empty() || k == "composer" || listed(k));
            self.streams
                .retain(|k, _| listed(k.split('/').next().unwrap_or_default()));
        }
        self.config = cfg;
        self.settle();
    }

    /// The derived effects of 50 §6.6.2 (D5-R65..R68, R70) and the typed persist; the old `flushSync`.
    pub fn settle(&mut self) {
        let p = self.prefs();
        let (repo, scope) = (&self.config.repo, self.config.scope.as_str());
        let key = keys::chat_typed(repo, scope);
        // R65: another diff, or the page loaded: what was being typed on it comes back, open
        if self.restored.as_deref() != Some(key.as_str()) {
            if self.restored.is_none() {
                // the TS constructor's reads
                self.model = p.get_or(keys::CHAT_MODEL, "default".to_string());
                self.effort = p.get_or(keys::CHAT_EFFORT, Effort::Default);
                self.trail_open = p.get_or(keys::CHAT_TRAIL, false);
                self.intent = p.get_or(keys::COMPOSE_INTENT, Intent::Ask);
            }
            self.seen = p.get(&keys::chat_seen(repo, scope)).unwrap_or_default();
            let typed: Typed = p.get(&key).unwrap_or_default();
            self.composing = typed.draft.is_some();
            self.draft = typed.draft;
            self.drafts = typed.drafts.unwrap_or_default();
            self.replies = typed.replies.unwrap_or_default();
            self.new_chat = typed.new_chat.unwrap_or_default();
            self.attached = typed.attached.unwrap_or_default();
            self.restored = Some(key.clone());
        }
        // R70: lines picked in a diff that's no longer on screen can't be asked about
        if let Some(hunk) = self.draft.as_ref().and_then(|d| d.span.as_ref()).map(|s| &s.hunk)
            && find_hunk(&self.config.files, hunk).is_none()
        {
            self.draft = None;
        }
        // R67
        if let Some(id) = self.opening.clone()
            && self.get(Some(&id)).is_some()
        {
            self.open_lens_(&id);
            self.opening = None;
        }
        // R68: a chat that's gone, deleted or from another diff, goes back to the list
        if self.open.is_some() && self.get(self.open.as_deref()).is_none() {
            self.back_();
        }
        // R66
        // ponytail: builds the JSON on every settle; cache a dirty flag if typed text gets large
        let typed = Typed {
            draft: self.draft.clone().filter(|d| !d.text.trim().is_empty()),
            drafts: Some(self.drafts.clone()).filter(|d| !d.is_empty()),
            replies: Some(
                self.replies
                    .iter()
                    .filter(|(_, v)| !v.trim().is_empty())
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect::<BTreeMap<_, _>>(),
            )
            .filter(|r| !r.is_empty()),
            new_chat: Some(self.new_chat.trim().to_string()).filter(|t| !t.is_empty()),
            attached: Some(
                self.attached
                    .iter()
                    .filter(|(_, v)| !v.is_empty())
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect::<BTreeMap<_, _>>(),
            )
            .filter(|a| !a.is_empty()),
        };
        let empty = typed.draft.is_none()
            && typed.drafts.is_none()
            && typed.replies.is_none()
            && typed.new_chat.is_none()
            && typed.attached.is_none();
        if empty {
            p.remove(&key);
        } else if let Ok(value) = serde_json::to_value(&typed)
            && p.get::<serde_json::Value>(&key).as_ref() != Some(&value)
        {
            p.set(&key, &value);
        }
    }

    /// Applies an async result (§6.6.3).
    pub fn update(&mut self, b: &Bridge<AppState>, msg: ChatMsg, _tx: &mut Tx) {
        match msg {
            ChatMsg::Asked { req, result } => {
                let (thread, retry) = self.requests.remove(&req).unwrap_or_default();
                match result {
                    Ok(ChatResponse { scope, thread: saved }) => {
                        let id = self.asked_success(saved, thread.as_deref(), retry);
                        self.follow(b, &id, Some(scope));
                        self.asked.insert(req, Ok(id));
                    }
                    Err(e) => {
                        self.asked.insert(req, Err(e));
                    }
                }
            }
            ChatMsg::Answer { id, answer } => {
                let started_at = self.live.get(&id).map_or_else(Instant::now, |l| l.started_at);
                let (thread, error) = (answer.thread.clone(), answer.error.clone());
                self.live.insert(id.clone(), Live { answer, started_at });
                if let Some(t) = thread {
                    self.upsert(t);
                }
                if let Some(e) = error {
                    self.fail(&id, e);
                }
            }
            ChatMsg::FollowEnded { id, result } => {
                match result {
                    Ok(()) => {}
                    Err(FollowError::NotFound) => {
                        self.lost.insert(id.clone(), true);
                    }
                    Err(FollowError::Other(e)) => self.fail(&id, e),
                }
                self.live.remove(&id);
                self.follows.remove(&id);
            }
            ChatMsg::Removed { id, result } => {
                if result.is_ok() {
                    self.list.retain(|t| t.id != id);
                    self.list_version += 1;
                    self.replies.remove(&id);
                    self.attached.remove(&id);
                    if self.open.as_deref() == Some(id.as_str()) {
                        self.back_();
                    }
                }
                self.removed.insert(id, result);
            }
            ChatMsg::Commented { key, result } => {
                self.commented.insert(key, result);
            }
            ChatMsg::Elsewhere { scope, result } => self.elsewhere = Some((scope, result)),
        }
        self.settle();
    }

    /// D5-R50: not outdated and `anchor.hunk ∈ hunks`.
    pub fn in_(&self, hunks: &[&str]) -> Vec<&Thread> {
        self.list
            .iter()
            .filter(|t| !t.outdated && t.anchor.hunk.as_deref().is_some_and(|h| hunks.contains(&h)))
            .collect()
    }

    /// D5-R51.
    pub fn get(&self, id: Option<&str>) -> Option<&Thread> {
        let id = id?;
        self.list.iter().find(|t| t.id == id)
    }

    /// D5-R51.
    pub fn status(&self, t: &Thread) -> Status {
        if self.live.contains_key(&t.id) {
            return Status::Live;
        }
        let failed = t
            .messages
            .last()
            .and_then(|m| m.error.as_deref())
            .is_some_and(|e| e != "Cancelled");
        if self.lost.get(&t.id).copied().unwrap_or(false) || failed {
            Status::Error
        } else if answers(t) > self.seen.get(&t.id).copied().unwrap_or(0) {
            Status::Unread
        } else {
            Status::Seen
        }
    }

    /// D5-R52.
    pub fn mark_seen(&mut self, id: &str) {
        let Some(count) = self.get(Some(id)).map(answers) else {
            return;
        };
        if self.seen.get(id).copied().unwrap_or(0) >= count {
            return;
        }
        self.seen.insert(id.to_string(), count);
        let key = keys::chat_seen(&self.config.repo, self.config.scope.as_str());
        self.prefs().set(&key, &self.seen);
    }

    /// D5-R53.
    pub fn set_intent(&mut self, i: Intent) {
        self.intent = i;
        self.prefs().set(keys::COMPOSE_INTENT, &i);
    }

    pub fn toggle_trail(&mut self) {
        self.trail_open = !self.trail_open;
        self.prefs().set(keys::CHAT_TRAIL, &self.trail_open);
    }

    pub fn pick_new(&mut self, model: Option<String>, effort: Option<Effort>) {
        if let Some(m) = model {
            self.prefs().set(keys::CHAT_MODEL, &m);
            self.model = m;
        }
        if let Some(e) = effort {
            self.effort = e;
            self.prefs().set(keys::CHAT_EFFORT, &e);
        }
    }

    /// D5-R64; the result arrives as `ChatMsg::Commented { key, .. }`.
    pub fn comment(&mut self, b: &Bridge<AppState>, key: &str, suggestion: Suggestion, post: bool) {
        let key = key.to_string();
        let Some(r) = self.review() else {
            self.commented.insert(key, Err("Comments go on a pull request".into()));
            return;
        };
        let fut = async move {
            sloppy_gh::comment_on_review(Path::new(&r.repo), r.number, &r.pr, &r.commit, suggestion, post).await
        };
        let b2 = b.clone();
        b.command(fut, move |s, tx, res| match res {
            // the old `await refresh()`: it shows on its lines (D7-R60) before the caller hears back
            Ok(added) => {
                let reload = crate::ui::pr::fresh::refresh(s, &b2);
                let b3 = b2.clone();
                let fut = async move {
                    let _ = reload.await;
                    Ok::<_, Error>(added)
                };
                b2.command(fut, move |s, tx, r| commented(s, &b3, tx, key, r));
            }
            Err(e) => commented(s, &b2, tx, key, Err(e)),
        });
    }

    /// `live.len()`
    pub fn running(&self) -> usize {
        self.live.len()
    }

    /// `{repo, scope}`
    pub fn where_(&self) -> (&str, &Scope) {
        (&self.config.repo, &self.config.scope)
    }

    /// Some iff `config.pr` and `config.pr_id`, with `commit = config.to`.
    pub fn review(&self) -> Option<Review> {
        let c = &self.config;
        let (number, pr) = (c.pr?, c.pr_id.clone()?);
        Some(Review {
            repo: c.repo.clone(),
            number,
            pr,
            commit: c.to.clone(),
            pending: c.pending,
            avatar: c.avatar.clone(),
        })
    }

    /// D7's reply target (02 `Replying`); D7 sends through `comment`.
    pub fn replying(&self) -> Option<Replying> {
        self.review().map(|r| Replying {
            pending: r.pending,
            target: ReviewTarget {
                repo: r.repo,
                number: r.number,
                pr: r.pr,
                commit: r.commit,
                avatar: r.avatar,
            },
        })
    }

    /// `attached[into ‖ (get(open) ? open : "")] ‖ []`
    pub fn adding(&self) -> &[Added] {
        let key = match (&self.into, &self.open) {
            (Some(into), _) => into.as_str(),
            (None, Some(open)) if self.get(Some(open)).is_some() => open.as_str(),
            _ => "",
        };
        self.attached.get(key).map_or(&[], Vec::as_slice)
    }

    /// D5-R71: what the diff viewer's rows depend on (list, the open draft's lines, drafts with their text for
    /// the Draft button, adding()); not statuses, and not the open draft's text, which only the composer shows.
    fn rows_fingerprint(&self) -> u64 {
        let mut h = DefaultHasher::new();
        (self.list_version, self.list.len()).hash(&mut h);
        self.draft.as_ref().map(|d| (&d.span, &d.path)).hash(&mut h);
        self.drafts.hash(&mut h);
        self.adding().hash(&mut h);
        h.finish()
    }
}

fn commented(s: &mut AppState, b: &Bridge<AppState>, tx: &mut Tx, key: String, r: sloppy_core::Result<CommentResult>) {
    let result = r.map_err(|e| e.to_string());
    s.threads.update(b, ChatMsg::Commented { key, result }, tx);
    sync(s, b, tx);
}

/// `every`'s apply: the follow stream's messages, in order.
fn apply_follow(s: &mut AppState, tx: &mut Tx, items: Vec<sloppy_core::Result<(Bridge<AppState>, ChatMsg)>>) {
    let mut last = None;
    for (b, msg) in items.into_iter().flatten() {
        s.threads.update(&b, msg, tx);
        last = Some(b);
    }
    if let Some(b) = last {
        sync(s, &b, tx);
    }
}

/// The effects that reach past `Threads`: `settle()`, then D5-R69 (the `?ask` route param mirrors the panel)
/// and D5-R71 (`DiffViewState::threads_changed()` once per change of list, drafts or `adding()`).
/// Every async result here calls it; D1 calls it after each event it handles and after setting `into`.
pub fn sync(s: &mut AppState, b: &Bridge<AppState>, tx: &mut Tx) {
    s.threads.settle();
    // R69: on the first settle after D1 restored a route with `ask`, open what it names
    if let Some(asked) = s.shell.restored_chat() {
        if asked.is_empty() {
            s.threads.show();
        } else {
            s.threads.open_lens(&asked);
        }
        s.threads.chat_param = None;
    }
    let t = &mut s.threads;
    let want = t.panel.then(|| t.open.clone().unwrap_or_default());
    match &t.chat_param {
        // the first run only takes note: a restored `?ask` stays until the panel next changes
        None => t.chat_param = Some(want),
        Some(last) if *last != want => {
            t.chat_param = Some(want.clone());
            // `?ask` on the list is written as no param, as the old `url.searchParams.delete`
            let value = want.filter(|v| !v.is_empty());
            if s.shell.location().get("ask").filter(|v| !v.is_empty()) != value.as_deref() {
                let nav = Nav {
                    replace: true,
                    no_scroll: true,
                };
                // GAP(D5-WP3-3): D1-WP4's body
                s.shell.navigate_params(&[("ask", value.as_deref())], false, nav, b, tx);
            }
        }
        Some(_) => {}
    }
    // R71
    let fp = s.threads.rows_fingerprint();
    if s.threads.notified != Some(fp) {
        s.threads.notified = Some(fp);
        s.diff.threads_changed();
    }
}

#[cfg(test)]
mod tests;
