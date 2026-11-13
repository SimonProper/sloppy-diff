//! owner: D4-WP3 — 40 §6.6 R28–R34: JobQueue, Job, JobEvent, watch_job

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use futures::stream::Stream;
use sloppy_core::process::Killer;
use sloppy_core::types::{ChatEvent, GuideEvent};
use sloppy_core::{Result, error_message};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

pub trait JobEvent: Clone + Send + Sync + 'static {
    /// type == done | error
    fn is_final(&self) -> bool;
    /// `{ type: 'error', message }`
    fn failed(message: String) -> Self;
}

// Both impls live here: the orphan rule keeps them out of sloppy-core and sloppy-chat.
impl JobEvent for GuideEvent {
    fn is_final(&self) -> bool {
        matches!(self, GuideEvent::Done { .. } | GuideEvent::Error { .. })
    }
    fn failed(message: String) -> Self {
        GuideEvent::Error { message }
    }
}

impl JobEvent for ChatEvent {
    fn is_final(&self) -> bool {
        matches!(self, ChatEvent::Done { .. } | ChatEvent::Error { .. })
    }
    fn failed(message: String) -> Self {
        ChatEvent::Error { message }
    }
}

/// How long a finished job's events stay around for a page that reconnects.
const KEEP_FINISHED: Duration = Duration::from_secs(300);
/// How long a watcher waits for more events before sending the state on.
const BATCH: Duration = Duration::from_millis(50);

type Listener<E> = Arc<dyn Fn(&E) + Send + Sync>;
type Jobs<E> = Arc<Mutex<HashMap<String, Arc<Job<E>>>>>;

/// One per kind, held in a `static LazyLock` (D4-R28).
pub struct JobQueue<E> {
    name: &'static str,
    /// an `Arc` so the KEEP_FINISHED timer can hold it
    jobs: Jobs<E>,
}

impl<E: JobEvent> JobQueue<E> {
    pub fn new(name: &'static str) -> Self {
        JobQueue {
            name,
            jobs: Arc::default(),
        }
    }

    pub fn get(&self, key: &str) -> Option<Arc<Job<E>>> {
        self.jobs.lock().unwrap().get(key).cloned()
    }

    /// Joins an unfinished job under `key`, else spawns `run` (D4-R29).
    pub fn start<F>(&'static self, key: String, run: F) -> Arc<Job<E>>
    where
        F: FnOnce(Arc<Job<E>>) -> BoxFuture<'static, Result<()>> + Send + 'static,
    {
        let job = {
            let mut jobs = self.jobs.lock().unwrap();
            if let Some(running) = jobs.get(&key).filter(|j| !j.finished()) {
                return running.clone();
            }
            let job = Arc::new(Job {
                key: key.clone(),
                stop: CancellationToken::new(),
                state: Mutex::new(State {
                    events: vec![],
                    listeners: vec![],
                    next_id: 0,
                    finished: false,
                    child: None,
                }),
            });
            jobs.insert(key, job.clone());
            job
        };
        // called here, as Node calls `run(job)` before `start` returns; only its future is spawned
        let fut = run(job.clone());
        let j = job.clone();
        sloppy_core::spawn(async move {
            if let Err(e) = fut.await {
                j.kill_child();
                self.emit(&j, E::failed(error_message(&e)));
            }
        });
        job
    }

    /// Ignored once finished; listeners run after the lock is released (D4-R30).
    pub fn emit(&'static self, job: &Arc<Job<E>>, event: E) {
        emit(&self.jobs, job, event);
    }

    /// Kills the child and emits `failed("Cancelled")` (D4-R31).
    pub fn cancel(&self, key: &str) {
        let Some(job) = self.get(key) else { return };
        if !job.finished() {
            job.kill_child();
            emit(&self.jobs, &job, E::failed("Cancelled".into()));
        }
    }
}

fn emit<E: JobEvent>(jobs: &Jobs<E>, job: &Arc<Job<E>>, event: E) {
    let listeners: Vec<Listener<E>> = {
        let mut st = job.state.lock().unwrap();
        if st.finished {
            return;
        }
        st.events.push(event.clone());
        if event.is_final() {
            st.finished = true;
            job.stop.cancel();
            let (jobs, job) = (jobs.clone(), job.clone());
            sloppy_core::spawn(async move {
                tokio::time::sleep(KEEP_FINISHED).await;
                let mut jobs = jobs.lock().unwrap();
                if jobs.get(&job.key).is_some_and(|held| Arc::ptr_eq(held, &job)) {
                    jobs.remove(&job.key);
                }
            });
        }
        st.listeners.iter().map(|(_, f)| f.clone()).collect()
    };
    // outside the lock: a listener may cancel (J8)
    for f in listeners {
        f(&event);
    }
}

struct State<E> {
    events: Vec<E>,
    listeners: Vec<(u64, Listener<E>)>,
    next_id: u64,
    finished: bool,
    child: Option<Killer>,
}

pub struct Job<E> {
    pub key: String,
    pub stop: CancellationToken,
    state: Mutex<State<E>>,
}

impl<E> Job<E> {
    pub fn finished(&self) -> bool {
        self.state.lock().unwrap().finished
    }

    pub fn set_child(&self, k: Killer) {
        self.state.lock().unwrap().child = Some(k);
    }

    /// Synchronous, called inside `emit`.
    pub fn listen(&self, f: Arc<dyn Fn(&E) + Send + Sync>) -> u64 {
        let mut st = self.state.lock().unwrap();
        st.next_id += 1;
        let id = st.next_id;
        st.listeners.push((id, f));
        id
    }

    pub fn unlisten(&self, id: u64) {
        self.state.lock().unwrap().listeners.retain(|(i, _)| *i != id);
    }

    pub fn listener_count(&self) -> usize {
        self.state.lock().unwrap().listeners.len()
    }

    fn kill_child(&self) {
        let child = self.state.lock().unwrap().child.clone();
        if let Some(k) = child {
            k.kill();
        }
    }
}

// gap D4-WP3 #1: `events` needs `E: Clone`
impl<E: Clone> Job<E> {
    pub fn events(&self) -> Vec<E> {
        self.state.lock().unwrap().events.clone()
    }
}

/// Removes the watcher's listener when its stream ends or is dropped.
struct Unlisten<E>(Arc<Job<E>>, u64);

impl<E> Drop for Unlisten<E> {
    fn drop(&mut self) {
        self.0.unlisten(self.1);
    }
}

/// The fold of every event so far, then one state per 50 ms batch; ends after the final event or on `cancel` (D4-R33).
pub fn watch_job<E: JobEvent, S: Clone + Send + 'static>(
    job: Arc<Job<E>>,
    fold: fn(S, &E) -> S,
    init: S,
    cancel: CancellationToken,
) -> impl Stream<Item = S> + Send {
    async_stream::stream! {
        let notify = Arc::new(Notify::new());
        let n = notify.clone();
        let _unlisten = Unlisten(job.clone(), job.listen(Arc::new(move |_| n.notify_waiters())));
        let mut state = init;
        let mut folded = 0;
        loop {
            // registered before the snapshot, so any later event wakes it, and no stale permit is left (gap #2)
            let notified = notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let (new, finished) = {
                let st = job.state.lock().unwrap();
                (st.events[folded..].to_vec(), st.finished)
            };
            folded += new.len();
            for e in &new {
                state = fold(state, e);
            }
            // a clone: the fold may change the state in place while this one is on its way
            yield state.clone();
            if finished || cancel.is_cancelled() {
                break;
            }
            if folded == job.state.lock().unwrap().events.len() {
                tokio::select! {
                    _ = notified => {}
                    _ = cancel.cancelled() => {}
                }
                tokio::time::sleep(BATCH).await;
            }
        }
    }
}
