//! owner: D8-WP5 — 80 §6.3 R22–R44: live store, send/start/pump/approve/tasks/idle/fork
//! One `Entry` per session looked at or started (TS `Live`). Its state sits behind a std mutex that is
//! never held across an await, so each step between awaits is as atomic as it was on Node's one thread.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use futures::future::{BoxFuture, Shared, join_all};
use futures::{FutureExt, Stream};
use indexmap::{IndexMap, IndexSet};
use serde_json::{Value, json};
use sloppy_core::js::slice_utf16;
use sloppy_core::json::{now_iso, now_ms, to_json_compact};
use sloppy_core::paths::repo_dir;
use sloppy_core::types::{
    AgentSettings, Decision, Effort, Item, Mode, ModelOption, SendResult, Session, SessionStatus, SessionSummary,
    SlashCommand, Task, check_effort,
};
use sloppy_core::{Error, Result};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use crate::claude::argv::Kind;
use crate::claude::control::InitResponse;
use crate::claude::process::{Approval, ClaudeProcess, Event, Spawn};
use crate::describe::{cut, describe, js_string, result_text};
use crate::settings::load_settings;
use crate::sync::notify;
use crate::transcript::{self, ClaudeSessionInfo};

mod controls;
mod pump;
mod streams;

pub(crate) use self::{controls::*, pump::*, streams::*};

/// R37: an idle process stops after this long; the next message resumes it.
const IDLE_MS: u64 = 600_000;
/// R27: Claude Code finishes its transcript a moment after it says a turn is done.
const SYNC_SLACK_MS: f64 = 5000.0;
/// R29: written to elsewhere this recently, the session may still be open there.
const BUSY_MS: f64 = 600_000.0;

/// One session in memory (TS `Live`).
pub(crate) struct Live {
    pub session: Session,
    pub process: Option<ClaudeProcess>,
    /// bumped by each `start`: the pump's "still this process" (R39), which it can't ask with a clone
    pub generation: u64,
    pub approvals: HashMap<String, oneshot::Sender<Decision>>,
    /// what the process has reported spending so far
    pub spent: f64,
    /// ms: when a terminal's Claude Code last wrote to the session
    pub elsewhere_at: Option<f64>,
    /// settings changed mid-turn: stop once the turn ends
    pub restart: bool,
    /// the idle-out or queued-turn watchdog timer
    pub idle: Option<JoinHandle<()>>,
    /// user items sent and not taken up yet, in send order
    pub pending: IndexSet<String>,
    /// ms: the process's last line
    pub heard_at: Option<f64>,
    /// what the sidebar last showed of it (R24)
    pub shown: Option<String>,
}

pub(crate) struct Entry {
    live: Mutex<Live>,
    /// R24: bumped by `changed`, wakes `follow_session` and subagent watchers
    changed: watch::Sender<u64>,
    /// R22: saves go out one at a time, in order
    saving: tokio::sync::Mutex<()>,
}

impl Entry {
    pub(crate) fn lock(&self) -> MutexGuard<'_, Live> {
        lock(&self.live)
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

type Loading<T> = Shared<BoxFuture<'static, Result<T>>>;

static SESSIONS: LazyLock<Mutex<HashMap<String, Arc<Entry>>>> = LazyLock::new(Mutex::default);
static LOADING: LazyLock<Mutex<HashMap<String, Loading<Arc<Entry>>>>> = LazyLock::new(Mutex::default);
static OPENINGS: LazyLock<Mutex<HashMap<String, Loading<String>>>> = LazyLock::new(Mutex::default);
static PROBED: LazyLock<Mutex<Option<Loading<InitResponse>>>> = LazyLock::new(Mutex::default);

/// One `make` in flight per key: callers at once share it, and it's forgotten once done.
async fn once<T: Clone + Send + Sync + 'static>(
    map: &'static Mutex<HashMap<String, Loading<T>>>,
    key: &str,
    make: impl FnOnce() -> BoxFuture<'static, Result<T>>,
) -> Result<T> {
    let running = lock(map)
        .entry(key.to_string())
        .or_insert_with(|| {
            let key = key.to_string();
            make()
                .map(move |r| {
                    lock(map).remove(&key);
                    r
                })
                .boxed()
                .shared()
        })
        .clone();
    running.await
}

pub(crate) fn fresh(session: Session) -> Arc<Entry> {
    Arc::new(Entry {
        live: Mutex::new(Live {
            session,
            process: None,
            generation: 0,
            approvals: HashMap::new(),
            spent: 0.0,
            elsewhere_at: None,
            restart: false,
            idle: None,
            pending: IndexSet::new(),
            heard_at: None,
            shown: None,
        }),
        changed: watch::channel(0).0,
        saving: tokio::sync::Mutex::new(()),
    })
}

fn insert(session: Session) -> Arc<Entry> {
    let id = session.id.clone();
    let entry = fresh(session);
    lock(&SESSIONS).insert(id, entry.clone());
    entry
}

fn entries() -> Vec<Arc<Entry>> {
    lock(&SESSIONS).values().cloned().collect()
}

fn uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

// ---- ids, files (R22)

pub(crate) fn check_session_id(id: &str) -> Result<()> {
    let ok = id.len() == 36 && id.bytes().all(|b| matches!(b, b'a'..=b'f' | b'0'..=b'9' | b'-'));
    if ok {
        Ok(())
    } else {
        Err(Error::bad("Not a session id"))
    }
}

fn sessions_dir(main: &str) -> PathBuf {
    repo_dir(main).join("agent-sessions")
}

async fn save(entry: &Entry) -> Result<()> {
    let _turn = entry.saving.lock().await;
    let (dir, id, json) = {
        let l = entry.lock();
        (
            sessions_dir(&l.session.repo),
            l.session.id.clone(),
            to_json_compact(&l.session),
        )
    };
    tokio::fs::create_dir_all(&dir).await?;
    tokio::fs::write(dir.join(format!("{id}.json")), json?).await?;
    Ok(())
}

/// Every `*.json` in `dir` that reads as a session.
// ponytail: an unreadable file is skipped everywhere; the TS threw on one when opening a terminal's session.
async fn saved_sessions(dir: &Path) -> Vec<Session> {
    let mut out = Vec::new();
    let Ok(mut files) = tokio::fs::read_dir(dir).await else {
        return out;
    };
    while let Ok(Some(f)) = files.next_entry().await {
        if !f.file_name().to_string_lossy().ends_with(".json") {
            continue;
        }
        if let Some(s) = tokio::fs::read(f.path())
            .await
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
        {
            out.push(s);
        }
    }
    out
}

// ---- the store (R23–R27)

/// R23: the session from memory, else read once from its file and caught up.
async fn live(main: &str, id: &str) -> Result<Arc<Entry>> {
    if let Some(e) = lock(&SESSIONS).get(id) {
        return Ok(e.clone());
    }
    let path = sessions_dir(main).join(format!("{id}.json"));
    once(&LOADING, id, move || {
        async move {
            let session: Session = serde_json::from_slice(&tokio::fs::read(&path).await?)?;
            // its process went with the app that ran it
            let entry = insert(Session {
                status: SessionStatus::Closed,
                tasks: Some(vec![]),
                ..session
            });
            catch_up(&entry).await?;
            Ok(entry)
        }
        .boxed()
    })
    .await
}

/// R24
fn changed(entry: &Entry, l: &mut Live) {
    entry.changed.send_modify(|n| *n += 1);
    let s = &l.session;
    let shown = json!([
        shown_status(s),
        s.open,
        s.title,
        s.done_at,
        s.seen_at,
        waiting(s),
        s.synced_at
    ])
    .to_string();
    if l.shown.as_ref() != Some(&shown) {
        l.shown = Some(shown);
        notify(&l.session.repo);
    }
}

pub(crate) fn waiting(s: &Session) -> bool {
    s.items
        .iter()
        .any(|i| matches!(i, Item::Approval { decision: None, .. }))
}

fn has_tasks(s: &Session) -> bool {
    s.tasks.as_ref().is_some_and(|t| !t.is_empty())
}

/// R25
pub(crate) fn shown_status(s: &Session) -> SessionStatus {
    if s.status == SessionStatus::Idle && has_tasks(s) {
        SessionStatus::Running
    } else {
        s.status
    }
}

/// R25
pub(crate) fn busy_in(cwd: &str) -> bool {
    entries().iter().any(|e| {
        let l = e.lock();
        l.session.cwd == cwd
            && matches!(
                shown_status(&l.session),
                SessionStatus::Running | SessionStatus::Starting
            )
    })
}

/// R26: the app's sessions, then the worktrees' Claude Code sessions it hasn't opened, newest first.
pub(crate) async fn list_sessions(main: &str, worktrees: &[String]) -> Vec<SessionSummary> {
    let mine: Vec<Session> = saved_sessions(&sessions_dir(main))
        .await
        .into_iter()
        .map(|s| {
            let found = lock(&SESSIONS).get(&s.id).cloned();
            match found {
                Some(e) => e.lock().session.clone(),
                None => Session {
                    status: SessionStatus::Closed,
                    ..s
                },
            }
        })
        .collect();
    let theirs = join_all(
        worktrees
            .iter()
            .map(|dir| async move { (dir, transcript::list_claude_sessions(dir).await) }),
    )
    .await;
    let opened: HashSet<&str> = mine.iter().filter_map(|s| s.claude_session.as_deref()).collect();
    let mut all: Vec<SessionSummary> = mine.iter().map(summary).collect();
    for (dir, found) in theirs {
        for s in found.into_iter().filter(|s| !opened.contains(s.session_id.as_str())) {
            all.push(SessionSummary {
                title: title_of(&s),
                id: s.session_id,
                cwd: dir.clone(),
                status: SessionStatus::Closed,
                waiting: false,
                updated_at: s.last_modified as f64,
                claude: true,
                open: false,
                unread: false,
                failed: false,
            });
        }
    }
    all.sort_by(|a, b| b.updated_at.partial_cmp(&a.updated_at).unwrap_or(Ordering::Equal));
    all
}

fn summary(s: &Session) -> SessionSummary {
    SessionSummary {
        id: s.id.clone(),
        cwd: s.cwd.clone(),
        title: s.title.clone(),
        status: shown_status(s),
        // an approval in a session that ended can't be answered anymore
        waiting: s.status != SessionStatus::Closed && waiting(s),
        failed: s.items.iter().rev().find_map(|i| match i {
            Item::Turn { error, .. } => Some(error.as_deref().is_some_and(|e| !e.is_empty())),
            _ => None,
        }) == Some(true),
        updated_at: s.synced_at.unwrap_or_else(|| date_ms(&s.created_at)),
        claude: false,
        open: s.open != Some(false),
        unread: s.done_at.is_some_and(|d| d != 0.0 && d > s.seen_at.unwrap_or(0.0)),
    }
}

/// `customTitle || summary`
fn title_of(info: &ClaudeSessionInfo) -> String {
    info.custom_title
        .clone()
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| info.summary.clone())
}

fn users(items: &[Item]) -> usize {
    items.iter().filter(|i| matches!(i, Item::User { .. })).count()
}

/// R27: reads the session again from Claude Code's transcript when something else (a terminal) wrote to it.
async fn catch_up(entry: &Arc<Entry>) -> Result<()> {
    let (claude, cwd, synced, theirs) = {
        let l = entry.lock();
        let s = &l.session;
        match (&l.process, &s.claude_session) {
            (None, Some(c)) => (
                c.clone(),
                s.cwd.clone(),
                s.synced_at.unwrap_or(0.0),
                // nothing was ever sent from here: only the terminal's
                !s.items
                    .iter()
                    .any(|i| matches!(i, Item::User { at, .. } if !at.is_empty())),
            ),
            _ => return Ok(()),
        }
    };
    let Some(info) = transcript::session_info(&claude, &cwd).await else {
        return Ok(());
    };
    let at = info.last_modified as f64;
    if at <= synced + SYNC_SLACK_MS && !theirs {
        return Ok(());
    }
    let read = transcript::transcript(&claude, &cwd).await;
    {
        let mut l = entry.lock();
        // the odd line Claude Code writes after a turn isn't someone carrying on there
        if !theirs && users(&read) <= users(&l.session.items) {
            l.session.synced_at = Some(at);
        } else {
            l.session.items = read;
            l.session.synced_at = Some(at);
            l.elsewhere_at = Some(at);
            changed(entry, &mut l);
        }
    }
    save(entry).await
}

// ---- creating and opening (R28, R32, R33)

/// R28
pub(crate) async fn create_session(
    main: &str,
    cwd: &str,
    text: &str,
    mode: Mode,
    model: String,
    effort: Effort,
    images: &[String],
) -> Result<String> {
    let title = slice_utf16(&sloppy_chat::first_line(text), 0, 80).to_string();
    let session = Session {
        id: uuid(),
        repo: main.into(),
        cwd: cwd.into(),
        title: if title.is_empty() { "New session".into() } else { title },
        created_at: now_iso(),
        claude_session: None,
        fork_of: None,
        synced_at: None,
        open: Some(true),
        done_at: None,
        seen_at: None,
        mode,
        model: Some(model),
        effort: Some(effort),
        status: SessionStatus::Closed,
        items: vec![],
        cost: 0.0,
        cost_total: None,
        context_tokens: None,
        tasks: None,
    };
    let id = session.id.clone();
    insert(session);
    send(main, &id, text, images, false).await?;
    Ok(id)
}

/// R32's session for Claude Code's `info`; `from` (a fork's parent) gives its mode, model, effort, costTotal.
fn imported(
    main: &str,
    cwd: &str,
    info: &ClaudeSessionInfo,
    from: Option<&Session>,
    settings: &AgentSettings,
    items: Vec<Item>,
) -> Session {
    Session {
        id: uuid(),
        repo: main.into(),
        cwd: cwd.into(),
        title: title_of(info),
        created_at: iso(info.created_at.unwrap_or(info.last_modified)),
        claude_session: Some(info.session_id.clone()),
        fork_of: None,
        synced_at: Some(info.last_modified as f64),
        open: Some(true),
        done_at: None,
        seen_at: Some(now_ms()),
        mode: from.map_or(settings.mode, |f| f.mode),
        model: Some(
            from.and_then(|f| f.model.clone())
                .unwrap_or_else(|| settings.model.clone()),
        ),
        effort: Some(from.and_then(|f| f.effort).unwrap_or(settings.effort)),
        status: SessionStatus::Closed,
        items,
        cost: 0.0,
        // a fork carries on from what its parent had spent
        cost_total: from.and_then(|f| f.cost_total),
        context_tokens: None,
        tasks: None,
    }
}

/// R32: a terminal's Claude Code session, opened here; the app's own when it has it already.
pub(crate) async fn open_claude_session(main: &str, cwd: &str, claude: &str) -> Result<String> {
    let (main, cwd, c) = (main.to_string(), cwd.to_string(), claude.to_string());
    // a double click is still the one session
    once(&OPENINGS, claude, move || open_once(main, cwd, c).boxed()).await
}

async fn open_once(main: String, cwd: String, claude: String) -> Result<String> {
    for s in saved_sessions(&sessions_dir(&main)).await {
        if s.claude_session.as_deref() == Some(claude.as_str()) {
            set_open(&main, &s.id, true).await?;
            return Ok(s.id);
        }
    }
    let info = transcript::session_info(&claude, &cwd)
        .await
        .ok_or_else(|| Error::msg("Claude Code doesn't have that session anymore"))?;
    let settings = load_settings().await;
    let items = transcript::transcript(&claude, &cwd).await;
    let session = imported(&main, &cwd, &info, None, &settings, items);
    let id = session.id.clone();
    let entry = insert(session);
    entry.lock().elsewhere_at = Some(info.last_modified as f64);
    save(&entry).await?;
    Ok(id)
}

/// R33: carries on in a copy (`--resume <parent> --fork-session`), leaving the parent alone.
pub(crate) async fn fork_and_send(main: &str, id: &str, text: &str, images: &[String]) -> Result<String> {
    let parent = live(main, id).await?.lock().session.clone();
    let Some(claude) = parent.claude_session.clone() else {
        return Err(Error::msg("This session has nothing to fork yet"));
    };
    let info = transcript::session_info(&claude, &parent.cwd)
        .await
        .ok_or_else(|| Error::msg("Claude Code doesn't have that session anymore"))?;
    let settings = load_settings().await;
    let items = transcript::transcript(&claude, &parent.cwd).await;
    let named = [&info.custom_title, &info.first_prompt]
        .into_iter()
        .flatten()
        .find(|t| !t.is_empty())
        .map_or("Forked session", String::as_str);
    let session = Session {
        title: format!("{named} (fork)"),
        claude_session: None,
        fork_of: Some(claude),
        ..imported(main, &parent.cwd, &info, Some(&parent), &settings, items)
    };
    let fork = session.id.clone();
    // the app's alone: no elsewhere_at, the parent may be open in a terminal
    let entry = insert(session);
    save(&entry).await?;
    send(main, &fork, text, images, true).await?;
    Ok(fork)
}

// ---- sending (R29, R31)

/// R29
pub(crate) async fn send(main: &str, id: &str, text: &str, images: &[String], force: bool) -> Result<SendResult> {
    let entry = live(main, id).await?;
    catch_up(&entry).await?;
    let settings = load_settings().await;
    {
        let mut l = entry.lock();
        let ago = l.elsewhere_at.map_or(f64::INFINITY, |at| now_ms() - at);
        if l.process.is_none() && ago < BUSY_MS && !force {
            return Ok(SendResult {
                busy: Some(ago.max(0.0) as u64),
            });
        }
        l.elsewhere_at = None;
        cancel_idle(&mut l);
        // kept as long as the session, which is never removed
        let images = &sloppy_ai::images::claim(images, &sloppy_core::paths::images_dir());
        let item = uuid();
        // mid-turn it waits for the turn to end, queued until Claude Code takes it up
        let queued = l.process.is_some() && l.session.status == SessionStatus::Running;
        l.session.items.push(Item::User {
            id: item.clone(),
            text: text.into(),
            at: now_iso(),
            queued,
            images: images.to_vec(),
        });
        if l.process.is_none() {
            start(&entry, &mut l, &settings);
        } else {
            l.session.status = SessionStatus::Running;
        }
        deliver(&mut l, &item, text, images);
        changed(&entry, &mut l);
    }
    save(&entry).await?;
    Ok(SendResult { busy: None })
}

/// R29 step 6: to the process by its id, so the turn that takes it up says so.
fn deliver(l: &mut Live, id: &str, text: &str, images: &[String]) {
    if let Some(p) = &l.process {
        l.pending.insert(id.to_string());
        let _ = p.send_user(id, text, images);
    }
}

/// R31
pub(crate) fn start(entry: &Arc<Entry>, l: &mut Live, settings: &AgentSettings) {
    let s = &l.session;
    // a resumed session's Claude Code reports what it had spent before too
    let spent = match (&s.claude_session, &s.fork_of) {
        (None, None) => 0.0,
        _ => s.cost_total.unwrap_or(0.0),
    };
    let (process, events) = ClaudeProcess::spawn(Spawn {
        settings,
        cwd: &s.cwd,
        repo: &s.repo,
        kind: Kind::session(s),
    });
    l.spent = spent;
    l.process = Some(process);
    l.generation += 1;
    l.session.status = SessionStatus::Starting;
    l.session.tasks = Some(vec![]);
    // what was queued for a process that ended before taking it up
    let queued: Vec<(String, String, Vec<String>)> = l
        .session
        .items
        .iter()
        .filter_map(|i| match i {
            Item::User {
                id,
                text,
                queued: true,
                images,
                ..
            } => Some((id.clone(), text.clone(), images.clone())),
            _ => None,
        })
        .collect();
    for (id, text, images) in queued {
        deliver(l, &id, &text, &images);
    }
    sloppy_core::spawn(pump(entry.clone(), l.generation, events));
}

/// Messages Claude Code took up: no longer queued, moved to the end where their turn starts.
/// The positions they left, in order.
fn taken_up(l: &mut Live, ids: &[String]) -> Vec<usize> {
    let mut left = Vec::new();
    for id in ids {
        if !l.pending.shift_remove(id) {
            continue;
        }
        let items = &mut l.session.items;
        let Some(at) = items
            .iter()
            .position(|i| matches!(i, Item::User { id: u, .. } if u == id))
        else {
            continue;
        };
        let mut item = items.remove(at);
        if let Item::User { queued, .. } = &mut item {
            *queued = false;
        }
        items.push(item);
        left.push(at);
    }
    left
}

// ---- stopping (R36–R38)

fn cancel_idle(l: &mut Live) {
    if let Some(timer) = l.idle.take() {
        timer.abort();
    }
}

/// R36
fn stop(entry: &Arc<Entry>, l: &mut Live) {
    cancel_idle(l);
    let process = l.process.take();
    // gone at once, so a message sent meanwhile starts another rather than going to this one
    ended(entry, l);
    if let Some(p) = process {
        p.close();
    }
}

/// R36
fn ended(entry: &Arc<Entry>, l: &mut Live) {
    cancel_idle(l);
    l.process = None;
    l.restart = false;
    l.pending.clear();
    l.session.status = SessionStatus::Closed;
    l.session.tasks = Some(vec![]);
    l.session.synced_at = Some(now_ms());
    for (_, approval) in l.approvals.drain() {
        let _ = approval.send(Decision::Deny);
    }
    changed(entry, l);
}

/// R37: stops the process once it's been idle a while. Not while a subagent works on.
fn rest(entry: &Arc<Entry>, l: &mut Live) {
    if l.session.status != SessionStatus::Idle || !l.pending.is_empty() {
        return;
    }
    cancel_idle(l);
    if has_tasks(&l.session) {
        return;
    }
    let ms = if l.restart { 0 } else { IDLE_MS };
    let e = entry.clone();
    l.idle = Some(sloppy_core::spawn(async move {
        tokio::time::sleep(Duration::from_millis(ms)).await;
        let mut l = e.lock();
        if l.session.status == SessionStatus::Idle && l.pending.is_empty() && !has_tasks(&l.session) {
            stop(&e, &mut l);
        }
    }));
}

/// R39: a queued message gets a turn of its own after this one; should Claude Code never say it took
/// it up, the session isn't left looking busy for ever.
fn watchdog(entry: &Arc<Entry>, l: &mut Live) {
    let e = entry.clone();
    l.idle = Some(sloppy_core::spawn(async move {
        tokio::time::sleep(Duration::from_secs(30)).await;
        let mut l = e.lock();
        if l.pending.is_empty() || now_ms() - l.heard_at.unwrap_or(0.0) < 25_000.0 {
            return;
        }
        let all: Vec<String> = l.pending.iter().cloned().collect();
        taken_up(&mut l, &all);
        l.session.status = SessionStatus::Idle;
        rest(&e, &mut l);
        changed(&e, &mut l);
    }));
}

/// R38: after the settings are saved.
pub(crate) fn settings_changed() {
    for e in entries() {
        let mut l = e.lock();
        if l.process.is_none() {
            continue;
        }
        if l.session.status == SessionStatus::Idle && !has_tasks(&l.session) {
            stop(&e, &mut l);
        } else {
            l.restart = true;
        }
    }
}

// ---- dates

/// JS `new Date(ms).toISOString()`.
fn iso(ms: i64) -> String {
    let (days, t) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    // Hinnant's civil_from_days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        t / 3_600_000,
        t / 60_000 % 60,
        t / 1000 % 60,
        t % 1000
    )
}

/// JS `Date.parse` of the `toISOString()` form sessions are saved with; NaN for anything else.
// ponytail: only that form (what the app writes); other ISO spellings read as NaN.
fn date_ms(iso: &str) -> f64 {
    let n = |at: usize, len: usize| {
        iso.get(at..at + len)
            .filter(|t| t.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|t| t.parse::<i64>().ok())
    };
    let (Some(y), Some(mo), Some(d), Some(h), Some(mi), Some(s)) =
        (n(0, 4), n(5, 2), n(8, 2), n(11, 2), n(14, 2), n(17, 2))
    else {
        return f64::NAN;
    };
    let ms = n(20, 3).unwrap_or(0);
    // Hinnant's days_from_civil
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((mo + 9) % 12) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    (((days * 24 + h) * 60 + mi) * 60_000 + s * 1000 + ms) as f64
}

#[cfg(test)]
mod tests;
