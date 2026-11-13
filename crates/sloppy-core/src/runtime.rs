//! owner: P0 (C-WP1) — 02 §4.1 (relocated from lib.rs, 04 §1 rule 3)
//! The one tokio runtime handle, `spawn`, and the `Live<T>` stream convention.

use std::future::Future;
use std::sync::OnceLock;

use futures::{Stream, StreamExt};

use crate::Result;

static HANDLE: OnceLock<tokio::runtime::Handle> = OnceLock::new();

/// Called once by `sloppy_app::main` with the runtime it built before Rune starts.
pub fn init(handle: tokio::runtime::Handle) {
    let _ = HANDLE.set(handle);
}

/// Spawns on the app's runtime from any thread. Backend code never calls `tokio::spawn` directly.
/// Without `init` (a `#[tokio::test]`), the current runtime takes it.
pub fn spawn<F>(fut: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    match HANDLE.get() {
        Some(handle) => handle.spawn(fut),
        None => tokio::runtime::Handle::try_current()
            .expect("sloppy_core::init was not called")
            .spawn(fut),
    }
}

/// `init_for_tests`: a leaked multi-thread runtime when none was given.
pub(crate) fn ensure_test_runtime() {
    if HANDLE.get().is_none() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("build the test runtime");
        init(rt.handle().clone());
        std::mem::forget(rt);
    }
}

/// A result stream (old `query.live`). Not `rune::Live` (an animated value): import it qualified.
pub type Live<T> = futures::stream::BoxStream<'static, Result<T>>;

/// The second live shape into the first: `Err(e)` → a stream of one `Err(e)`; `Ok(s)` → its items as `Ok`.
pub fn live_result<T, S>(r: Result<S>) -> Live<T>
where
    T: Send + 'static,
    S: Stream<Item = T> + Send + 'static,
{
    match r {
        Ok(s) => s.map(Ok).boxed(),
        Err(e) => futures::stream::once(async move { Err(e) }).boxed(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    #[tokio::test]
    async fn live_result_shapes() {
        let ok: Vec<_> = live_result::<u32, _>(Ok(futures::stream::iter([1, 2]))).collect().await;
        assert_eq!(ok.into_iter().map(|r| r.unwrap()).collect::<Vec<_>>(), vec![1, 2]);
        let err: Vec<_> = live_result::<u32, futures::stream::Empty<u32>>(Err(Error::not_found("gone")))
            .collect()
            .await;
        assert_eq!(err.len(), 1);
        assert_eq!(err[0].as_ref().unwrap_err().to_string(), "gone");
    }

    #[tokio::test]
    async fn spawn_runs() {
        assert_eq!(spawn(async { 2 }).await.unwrap(), 2);
    }
}
