//! owner: C-WP9 — 02 §4.2; 90 §3 "Background work"
//! UI ↔ backend: queries, commands and live streams; results reach the state only through `AppHandle::update`
//! (or, under test, the `testing::Updates` sink that `Headless` drains: gaps/P0.md 4).

use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use futures::StreamExt;
use sloppy_core::{Live, Result, spawn};
use tokio_util::sync::CancellationToken;

/// One query slot. `current` is kept while a refresh loads.
pub struct Query<T> {
    pub current: Option<T>,
    pub error: Option<String>,
    pub loading: bool,
    generation: u64,
}

impl<T> Default for Query<T> {
    fn default() -> Self {
        Query {
            current: None,
            error: None,
            loading: false,
            generation: 0,
        }
    }
}

impl<T> Query<T> {
    /// A result for this slot's generation: Ok → current, error cleared; Err → error, current kept.
    fn land(&mut self, r: Result<T>) {
        self.loading = false;
        match r {
            Ok(v) => {
                self.current = Some(v);
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }
}

/// A latest-wins live slot; dropping it (or replacing its handle) cancels the stream.
pub struct LiveQuery<T> {
    pub q: Query<T>,
    handle: Option<LiveHandle>,
}

impl<T> Default for LiveQuery<T> {
    fn default() -> Self {
        LiveQuery {
            q: Query::default(),
            handle: None,
        }
    }
}

/// Drop: cancels its token and aborts the draining task.
pub struct LiveHandle {
    token: CancellationToken,
    task: tokio::task::AbortHandle,
}

impl Drop for LiveHandle {
    fn drop(&mut self) {
        self.token.cancel();
        self.task.abort();
    }
}

/// Generations come from one counter, so a slot reset to `Default` never matches an older in-flight result.
fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where results go: the app's handle, or the test sink `Headless` drains (INT ruling on gaps/P0.md 4).
enum Sink<S: 'static> {
    App(rune::AppHandle<S>),
    #[cfg(any(test, feature = "testing"))]
    Test(crate::testing::Updates<S>),
}

impl<S: 'static> Clone for Sink<S> {
    fn clone(&self) -> Self {
        match self {
            Sink::App(h) => Sink::App(h.clone()),
            #[cfg(any(test, feature = "testing"))]
            Sink::Test(u) => Sink::Test(u.clone()),
        }
    }
}

impl<S: 'static> Sink<S> {
    fn update(&self, f: impl FnOnce(&mut S, &mut rune::Tx) + Send + 'static) {
        match self {
            Sink::App(h) => h.update(f),
            #[cfg(any(test, feature = "testing"))]
            Sink::Test(u) => u.update(f),
        }
    }
}

/// In-flight work, for the `pending()` test hook.
#[derive(Default)]
struct Work {
    tasks: AtomicUsize,
    /// Updates queued for the UI thread and not run yet (they count in `tasks` too).
    queued: AtomicUsize,
    /// Open streams → when they last yielded (None: no item yet).
    streams: Mutex<HashMap<u64, Option<Instant>>>,
}

/// Counts a running query/command task, or a queued update until it runs (or is dropped).
struct TaskGuard(Arc<Work>);

impl TaskGuard {
    fn new(work: &Arc<Work>) -> TaskGuard {
        work.tasks.fetch_add(1, Ordering::SeqCst);
        TaskGuard(work.clone())
    }
}

impl Drop for TaskGuard {
    fn drop(&mut self) {
        self.0.tasks.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A queued update, until it runs (or is dropped).
struct Queued(Arc<Work>);

impl Drop for Queued {
    fn drop(&mut self) {
        self.0.queued.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Registers an open stream until its draining task ends or is aborted.
struct StreamGuard(Arc<Work>, u64);

impl StreamGuard {
    fn new(work: &Arc<Work>) -> StreamGuard {
        let id = next_id();
        lock(&work.streams).insert(id, None);
        StreamGuard(work.clone(), id)
    }

    fn touch(&self) {
        lock(&self.0.streams).insert(self.1, Some(Instant::now()));
    }
}

impl Drop for StreamGuard {
    fn drop(&mut self) {
        lock(&self.0.streams).remove(&self.1);
    }
}

pub struct Bridge<S: 'static> {
    sink: Sink<S>,
    work: Arc<Work>,
}

impl<S: 'static> Clone for Bridge<S> {
    fn clone(&self) -> Self {
        Bridge {
            sink: self.sink.clone(),
            work: self.work.clone(),
        }
    }
}

impl<S: 'static> Bridge<S> {
    pub fn new(handle: rune::AppHandle<S>) -> Bridge<S> {
        Bridge {
            sink: Sink::App(handle),
            work: Arc::default(),
        }
    }

    /// A bridge that delivers into `Headless`'s sink (`Headless::updates()`); pair it with
    /// `Headless::with_pending(move || b.pending())`.
    #[cfg(any(test, feature = "testing"))]
    pub fn for_test(updates: crate::testing::Updates<S>) -> Bridge<S> {
        Bridge {
            sink: Sink::Test(updates),
            work: Arc::default(),
        }
    }

    /// Queues `f` for the UI thread; it counts as pending until it has run (or been dropped), so
    /// `Headless::settle` can't see "nothing pending" between an update being queued and applied.
    fn update(&self, f: impl FnOnce(&mut S, &mut rune::Tx) + Send + 'static) {
        let guard = TaskGuard::new(&self.work);
        self.work.queued.fetch_add(1, Ordering::SeqCst);
        let queued = Queued(self.work.clone());
        self.sink.update(move |s, tx| {
            drop(queued);
            f(s, tx);
            drop(guard);
        });
    }

    /// query / .refresh(): generation += 1, loading = true (current kept), spawn; the result lands
    /// through AppHandle::update only if the slot's generation is still that one.
    pub fn query<T: Send + 'static>(
        &self,
        s: &mut S,
        slot: fn(&mut S) -> &mut Query<T>,
        fut: impl Future<Output = Result<T>> + Send + 'static,
    ) {
        let q = slot(s);
        let generation = next_id();
        q.generation = generation;
        q.loading = true;
        let sink = self.clone();
        let guard = TaskGuard::new(&self.work);
        spawn(async move {
            let r = fut.await;
            sink.update(move |s, _| {
                let q = slot(s);
                if q.generation == generation {
                    q.land(r);
                }
            });
            drop(guard);
        });
    }

    /// .set(v): current = Some(v), error = None, generation += 1 (an older in-flight result is discarded).
    /// loading = false too: the discarded result would otherwise never clear it.
    pub fn set<T>(q: &mut Query<T>, v: T) {
        q.generation = next_id();
        q.land(Ok(v));
    }

    /// Spawn, then `done` on the UI thread.
    pub fn command<T: Send + 'static>(
        &self,
        fut: impl Future<Output = Result<T>> + Send + 'static,
        done: impl FnOnce(&mut S, &mut rune::Tx, Result<T>) + Send + 'static,
    ) {
        let sink = self.clone();
        let guard = TaskGuard::new(&self.work);
        spawn(async move {
            let r = fut.await;
            sink.update(move |s, tx| done(s, tx, r));
            drop(guard);
        });
    }

    /// Latest-wins live: replaces the slot's handle, drains the stream into a one-value mailbox.
    /// At most one update is queued at a time and it applies the newest item; Err → error set, stream over.
    pub fn live<T: Send + 'static>(
        &self,
        s: &mut S,
        slot: fn(&mut S) -> &mut LiveQuery<T>,
        open: impl FnOnce(CancellationToken) -> Live<T> + Send + 'static,
    ) {
        let generation = next_id();
        let sink = self.clone();
        let mailbox: Arc<Mutex<Option<Result<T>>>> = Arc::default();
        let token = CancellationToken::new();
        let track = StreamGuard::new(&self.work);
        let stream_token = token.clone();
        let task = spawn(async move {
            let mut stream = open(stream_token);
            while let Some(item) = stream.next().await {
                track.touch();
                let over = item.is_err();
                if lock(&mailbox).replace(item).is_none() {
                    let mailbox = mailbox.clone();
                    sink.update(move |s, _| {
                        let item = lock(&mailbox).take();
                        let q = &mut slot(s).q;
                        if let Some(item) = item
                            && q.generation == generation
                        {
                            q.land(item);
                        }
                    });
                }
                if over {
                    break;
                }
            }
            // a stream that ended without items isn't loading any more
            sink.update(move |s, _| {
                let q = &mut slot(s).q;
                if q.generation == generation {
                    q.loading = false;
                }
            });
            drop(track);
        });
        let lq = slot(s);
        lq.q.generation = generation;
        lq.q.loading = true;
        // replacing the handle drops (cancels) the previous stream
        lq.handle = Some(LiveHandle {
            token,
            task: task.abort_handle(),
        });
    }

    /// Every-item (terminal): each update applies ALL queued items, in order. Drop the handle to stop.
    pub fn every<T: Send + 'static>(
        &self,
        open: impl FnOnce(CancellationToken) -> Live<T> + Send + 'static,
        apply: fn(&mut S, &mut rune::Tx, Vec<Result<T>>),
    ) -> LiveHandle {
        let sink = self.clone();
        let queue: Arc<Mutex<Vec<Result<T>>>> = Arc::default();
        let token = CancellationToken::new();
        let track = StreamGuard::new(&self.work);
        let stream_token = token.clone();
        let task = spawn(async move {
            let mut stream = open(stream_token.clone());
            while let Some(item) = stream.next().await {
                track.touch();
                let first = {
                    let mut q = lock(&queue);
                    q.push(item);
                    q.len() == 1
                };
                if first {
                    let (queue, token) = (queue.clone(), stream_token.clone());
                    sink.update(move |s, tx| {
                        let items = std::mem::take(&mut *lock(&queue));
                        // a dropped handle's queued items are not applied
                        if !token.is_cancelled() && !items.is_empty() {
                            apply(s, tx, items);
                        }
                    });
                }
            }
            drop(track);
        });
        LiveHandle {
            token,
            task: task.abort_handle(),
        }
    }

    /// Headless runs (`--snap`, a script; `router::poll` calls it each frame): blocks while work is in flight and
    /// none of it has queued its update, so the next frame has the result and a still never shows a page mid-load,
    /// however slow the machine. Gives up 10 s into the run (a stream that never yields).
    pub fn wait(&self) {
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let start = *START.get_or_init(Instant::now);
        while self.pending() > 0
            && self.work.queued.load(Ordering::SeqCst) == 0
            && start.elapsed() < std::time::Duration::from_secs(10)
        {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// Test hook (04 §10 G8): spawned work whose update hasn't been applied yet. A query or command counts
    /// until its update has run; an open `live`/`every` stream counts until its first item, then until it
    /// ends or has been quiet (no item) for `QUIET`, so a stream that stays open after its items still settles.
    /// A stream that never yields keeps `settle()` waiting (live streams yield their initial value first).
    pub fn pending(&self) -> usize {
        // ponytail: a fixed quiet window; a stream slower than this between items settles early.
        const QUIET: std::time::Duration = std::time::Duration::from_millis(500);
        let open = lock(&self.work.streams)
            .values()
            .filter(|at| at.is_none_or(|at| at.elapsed() < QUIET))
            .count();
        self.work.tasks.load(Ordering::SeqCst) + open
    }
}
