//! owner: C-WP7 — 02 §6 C-R21, C-R22 (cache.ts)
//! Memo store, diff LRU and the PR revalidation reads. Keys keep the TS `\0` separators.
//!
//! Every read is spawned at once (C-R21): what the TS did in `.then`/`.catch` (store, forget a failure) runs
//! inside the spawned task, so it happens whether or not anyone awaits the `Shared`.

use std::any::Any;
use std::future::Future;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use futures::FutureExt;
use futures::future::{BoxFuture, Shared};
use indexmap::IndexMap;

use crate::{Error, Result};

pub type SharedResult<T> = Shared<BoxFuture<'static, Result<T>>>;

#[derive(Clone)]
pub struct Revalidated<T> {
    pub now: SharedResult<T>,
    pub fresh: Option<SharedResult<T>>,
}

pub const MEMO_LIMIT: usize = 500;
pub const DIFF_LIMIT: usize = 40;
pub const DIFF_LINES: usize = 300_000;

/// How long a read of GitHub stands in for asking again.
const FRESH_FOR: Duration = Duration::from_secs(10);

type AnyArc = Arc<dyn Any + Send + Sync>;

/// Least recently used first out, once past `max` entries or past `max_weight` summed over the entries.
/// The newest entry is always kept.
struct Lru<V> {
    entries: IndexMap<String, (V, usize)>,
    total: usize,
    max: usize,
    max_weight: usize,
}

impl<V> Lru<V> {
    fn new(max: usize, max_weight: usize) -> Self {
        Lru {
            entries: IndexMap::new(),
            total: 0,
            max,
            max_weight,
        }
    }

    /// Re-inserted on every use, so index 0 is the least recently used.
    // ponytail: move_index is O(n); n ≤ 500.
    fn get(&mut self, key: &str) -> Option<&mut V> {
        let i = self.entries.get_index_of(key)?;
        let last = self.entries.len() - 1;
        self.entries.move_index(i, last);
        self.entries.get_index_mut(last).map(|(_, (v, _))| v)
    }

    fn set(&mut self, key: String, value: V, weight: usize) {
        self.delete(&key);
        self.entries.insert(key, (value, weight));
        self.total += weight;
        while self.entries.len() > 1 && (self.entries.len() > self.max || self.total > self.max_weight) {
            if let Some((_, (_, w))) = self.entries.shift_remove_index(0) {
                self.total -= w;
            }
        }
    }

    fn delete(&mut self, key: &str) {
        if let Some((_, w)) = self.entries.shift_remove(key) {
            self.total -= w;
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.total = 0;
    }
}

struct Memo {
    version: String,
    /// a `SharedResult<T>`
    value: AnyArc,
    at: Option<Instant>,
    /// which store this is, for "delete only if it's still this one"
    id: u64,
}

struct MemoStore {
    lru: Lru<Memo>,
    /// `prWrites`: bumped by every write to GitHub; a read going while it happened is behind.
    writes: u64,
    next_id: u64,
}

impl MemoStore {
    fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// The kept value of `key` (made most recent) with its version and age, if it is a `SharedResult<T>`.
    fn hit<T: Clone + Send + Sync + 'static>(
        &mut self,
        key: &str,
    ) -> Option<(SharedResult<T>, String, Option<Instant>)> {
        let m = self.lru.get(key)?;
        let v = m.value.downcast_ref::<SharedResult<T>>()?.clone();
        Some((v, m.version.clone(), m.at))
    }
}

static MEMO: LazyLock<Mutex<MemoStore>> = LazyLock::new(|| {
    Mutex::new(MemoStore {
        lru: Lru::new(MEMO_LIMIT, usize::MAX),
        writes: 0,
        next_id: 0,
    })
});
static DIFFS: LazyLock<Mutex<Lru<AnyArc>>> = LazyLock::new(|| Mutex::new(Lru::new(DIFF_LIMIT, DIFF_LINES)));

fn lock<S>(m: &Mutex<S>) -> MutexGuard<'_, S> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn memo() -> MutexGuard<'static, MemoStore> {
    lock(&MEMO)
}

#[cfg(test)]
static SKEW: Mutex<Duration> = Mutex::new(Duration::ZERO);

fn now() -> Instant {
    #[cfg(test)]
    return Instant::now() + *lock(&SKEW);
    #[cfg(not(test))]
    Instant::now()
}

fn recent(at: Option<Instant>) -> bool {
    at.is_some_and(|at| now().saturating_duration_since(at) < FRESH_FOR)
}

/// Spawns `fut` now and shares its result. A panic in it becomes an `Err`.
fn spawn_shared<T>(fut: impl Future<Output = Result<T>> + Send + 'static) -> SharedResult<T>
where
    T: Clone + Send + Sync + 'static,
{
    let task = crate::spawn(fut);
    async move { task.await.unwrap_or_else(|e| Err(Error::msg(e.to_string()))) }
        .boxed()
        .shared()
}

fn ready<T: Clone + Send + Sync + 'static>(v: T) -> SharedResult<T> {
    futures::future::ready(Ok(v)).boxed().shared()
}

/// `compute` once per `version` of `key`, failures aren't kept.
pub fn remember<T: Clone + Send + Sync + 'static>(
    key: String,
    version: String,
    compute: impl FnOnce() -> BoxFuture<'static, Result<T>> + Send + 'static,
) -> SharedResult<T> {
    if let Some((v, kept, _)) = memo().hit::<T>(&key)
        && kept == version
    {
        return v;
    }
    let fut = compute();
    // Held while spawning, so the task's failure cleanup can't run before the entry is stored.
    let mut m = memo();
    let k = key.clone();
    let value = spawn_shared(async move {
        let r = fut.await;
        if r.is_err() {
            memo().lru.delete(&k);
        }
        r
    });
    let id = m.id();
    m.lru.set(
        key,
        Memo {
            version,
            value: Arc::new(value.clone()),
            at: None,
            id,
        },
        0,
    );
    value
}

/// A finished diff between two fixed commits, most recently used kept.
pub fn cached_diff<T: Clone + 'static>(key: &str) -> Option<T> {
    lock(&DIFFS).get(key)?.downcast_ref::<T>().cloned()
}

/// Keeps a diff, `weight` is its number of lines.
pub fn store_diff<T: Clone + Send + Sync + 'static>(key: String, value: T, weight: usize) {
    lock(&DIFFS).set(key, Arc::new(value), weight);
}

/// Forgets every kept diff, for when the code that builds them changed.
pub fn clear_diffs() {
    lock(&DIFFS).clear();
}

/// `"{root}\0pr\0{number}"`
pub fn pr_key(root: &str, number: u64) -> String {
    format!("{root}\0pr\0{number}")
}

/// `"{root}\0prs"`
pub fn prs_key(root: &str) -> String {
    format!("{root}\0prs")
}

/// A pull request as it was read last, served while GitHub is asked again. `fresh` is that new read, `None`
/// when nothing was kept (`now` is the read itself) or when the kept one is under 10 s old and not `force`d
/// past. A failed read keeps what was there; a read going while a write was made isn't kept.
pub fn revalidate_pr<T: Clone + Send + Sync + 'static>(
    key: String,
    compute: impl FnOnce() -> BoxFuture<'static, Result<T>> + Send + 'static,
    force: bool,
) -> Revalidated<T> {
    let (kept, at, writes) = {
        let mut m = memo();
        let kept = m.hit::<T>(&key);
        if let Some((v, _, at)) = &kept
            && !force
            && recent(*at)
        {
            return Revalidated {
                now: v.clone(),
                fresh: None,
            };
        }
        // from when it was asked, what it brings is at least that recent
        (kept.map(|(v, _, _)| v), now(), m.writes)
    };
    let fut = compute();
    let value = spawn_shared(async move {
        let r = fut.await;
        if let Ok(v) = &r {
            let mut m = memo();
            if m.writes == writes {
                let id = m.id();
                let memo = Memo {
                    version: String::new(),
                    value: Arc::new(ready(v.clone())),
                    at: Some(at),
                    id,
                };
                m.lru.set(key, memo, 0);
            }
        }
        r
    });
    match kept {
        Some(now) => Revalidated {
            now,
            fresh: Some(value),
        },
        None => Revalidated {
            now: value,
            fresh: None,
        },
    }
}

/// `compute` once for `key` while it's under 10 s old, unless `force`d: the one still going included.
/// Not past a write; failures aren't kept.
pub fn recent_read<T: Clone + Send + Sync + 'static>(
    key: String,
    compute: impl FnOnce() -> BoxFuture<'static, Result<T>> + Send + 'static,
    force: bool,
) -> SharedResult<T> {
    let writes = {
        let mut m = memo();
        let writes = m.writes.to_string();
        if let Some((v, version, at)) = m.hit::<T>(&key)
            && version == writes
            && !force
            && recent(at)
        {
            return v;
        }
        writes
    };
    let fut = compute();
    // Held while spawning, so the task's failure cleanup can't run before the entry is stored.
    let mut m = memo();
    let id = m.id();
    let k = key.clone();
    let value = spawn_shared(async move {
        let r = fut.await;
        if r.is_err() {
            let mut m = memo();
            if m.lru.get(&k).is_some_and(|e| e.id == id) {
                m.lru.delete(&k);
            }
        }
        r
    });
    m.lru.set(
        key,
        Memo {
            version: writes,
            value: Arc::new(value.clone()),
            at: Some(now()),
            id,
        },
        0,
    );
    value
}

/// After a write to pull request `number`: it's read from GitHub again before it's shown, the open ones are
/// served while they're read again. The list is the repo's, kept for its main checkout `main`.
pub fn forget_pr(root: &str, number: u64, main: &str) {
    let mut m = memo();
    m.writes += 1;
    m.lru.delete(&pr_key(root, number));
    if let Some(list) = m.lru.get(&prs_key(main)) {
        list.at = None;
    }
}

#[cfg(test)]
fn reset() {
    let mut m = memo();
    m.lru.clear();
    m.writes = 0;
    clear_diffs();
    *lock(&SKEW) = Duration::ZERO;
}

#[cfg(test)]
fn advance(by: Duration) {
    *lock(&SKEW) += by;
}

#[cfg(test)]
mod tests;
