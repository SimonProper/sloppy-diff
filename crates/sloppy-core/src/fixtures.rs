//! owner: INT — gaps/INT-fixtures.md: run on canned data instead of IO (04 §4), chosen at run time.
//! One process-wide switch; each crate's API fns call their `fake` twin while it is on.

use std::sync::atomic::{AtomicBool, Ordering};

pub use futures::future::Either;

static ON: AtomicBool = AtomicBool::new(false);

/// Whether the API fns use the fakes (`sloppy-code --fixture`, `SLOPPY_FIXTURE=1`, fixture-mode tests).
pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Turns fixtures on for the rest of the process: before any IO, since nothing turns them off again.
pub fn enable() {
    ON.store(true, Ordering::Relaxed);
}

/// One wrapper per API fn: `$fake::f(..)` while [`enabled`], else `$real::f(..)`. The signature is the real
/// one, so a missing or mismatched fake fails to compile. A fake stream is boxed, so the `impl Stream` keeps the
/// real one's auto traits (callers rely on `Unpin`).
///
/// ```text
/// sloppy_core::io_fns! { reads, fake;
///     pub async fn repo_root(repo: &str) -> Result<String>;
///     pub fn is_default_branch(name: &str, default_base: Option<&str>) -> bool;
///     // `impl Stream` / `Result<impl Stream>`: either side's stream, as `fixtures::Either`
///     pub stream fn follow_session(repo: String, id: String) -> impl Stream<Item = Result<Session>> + Send + 'static;
///     pub try_stream fn watch_terminal(id: &str) -> Result<impl Stream<Item = TerminalEvent> + Send + 'static + use<>>;
/// }
/// ```
#[macro_export]
macro_rules! io_fns {
    ($($real:ident)::+, $($fake:ident)::+;) => {};
    ($($real:ident)::+, $($fake:ident)::+;
        pub async fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)?; $($rest:tt)*) => {
        pub async fn $name($($arg: $ty),*) $(-> $ret)? {
            if $crate::fixtures::enabled() {
                $($fake::)+$name($($arg),*).await
            } else {
                $($real::)+$name($($arg),*).await
            }
        }
        $crate::io_fns!($($real)::+, $($fake)::+; $($rest)*);
    };
    ($($real:ident)::+, $($fake:ident)::+;
        pub fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)?; $($rest:tt)*) => {
        pub fn $name($($arg: $ty),*) $(-> $ret)? {
            if $crate::fixtures::enabled() {
                $($fake::)+$name($($arg),*)
            } else {
                $($real::)+$name($($arg),*)
            }
        }
        $crate::io_fns!($($real)::+, $($fake)::+; $($rest)*);
    };
    ($($real:ident)::+, $($fake:ident)::+;
        pub stream fn $name:ident($($arg:ident: $ty:ty),* $(,)?) -> $ret:ty; $($rest:tt)*) => {
        pub fn $name($($arg: $ty),*) -> $ret {
            if $crate::fixtures::enabled() {
                $crate::fixtures::Either::Left(Box::pin($($fake::)+$name($($arg),*)))
            } else {
                $crate::fixtures::Either::Right($($real::)+$name($($arg),*))
            }
        }
        $crate::io_fns!($($real)::+, $($fake)::+; $($rest)*);
    };
    ($($real:ident)::+, $($fake:ident)::+;
        pub try_stream fn $name:ident($($arg:ident: $ty:ty),* $(,)?) -> $ret:ty; $($rest:tt)*) => {
        pub fn $name($($arg: $ty),*) -> $ret {
            if $crate::fixtures::enabled() {
                $($fake::)+$name($($arg),*).map(|s| $crate::fixtures::Either::Left(Box::pin(s)))
            } else {
                $($real::)+$name($($arg),*).map($crate::fixtures::Either::Right)
            }
        }
        $crate::io_fns!($($real)::+, $($fake)::+; $($rest)*);
    };
}
