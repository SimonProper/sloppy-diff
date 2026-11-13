//! owner: C-WP9 — 04 §5 C-WP9 goldens: stale query dropped; `live` newest-only; `every` keeps order;
//! drop cancels; `pending()` hook. In-process `Headless` (no GPU), results through the `Updates` sink.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures::StreamExt;
use rune::{Cx, El, text};
use sloppy_app::bridge::{Bridge, LiveQuery, Query};
use sloppy_app::testing::Headless;
use sloppy_core::Error;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct S {
    q: Query<String>,
    lq: LiveQuery<u32>,
    lq_calls: u32,
    seen: Vec<u32>,
    batches: u32,
    done: Option<u32>,
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    text(format!("{:?}", s.q.current)).key("q")
}

/// Counts how often the bridge reaches the slot: once per `live` call, once per applied update.
fn lq(s: &mut S) -> &mut LiveQuery<u32> {
    s.lq_calls += 1;
    &mut s.lq
}

fn setup() -> (Headless<S>, Bridge<S>) {
    sloppy_core::init_for_tests();
    let h = Headless::new(S::default(), view, (200.0, 100.0));
    let b = Bridge::for_test(h.updates());
    let p = b.clone();
    (h.with_pending(move || p.pending()), b)
}

/// `items` as a stream whose drop (its draining task has finished) sets the returned flag.
fn finite(items: Vec<sloppy_core::Result<u32>>) -> (sloppy_core::Live<u32>, Arc<AtomicBool>) {
    let dropped = Arc::new(AtomicBool::new(false));
    let guard = Dropped(dropped.clone());
    let stream = futures::stream::iter(items)
        .map(move |x| {
            let _ = &guard;
            x
        })
        .boxed();
    (stream, dropped)
}

/// Waits (without framing, so nothing is applied) until the stream is done and dropped.
fn drain(done: &AtomicBool) {
    wait_for(|| done.load(Ordering::SeqCst));
}

fn wait_for(cond: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !cond() {
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Sets its flag when dropped: proves a stream was dropped.
struct Dropped(Arc<AtomicBool>);
impl Drop for Dropped {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Yields `1`, then never ends; records its token and its drop.
fn idle_stream(
    token: CancellationToken,
    seen: Arc<std::sync::Mutex<Option<CancellationToken>>>,
    dropped: Arc<AtomicBool>,
) -> sloppy_core::Live<u32> {
    *seen.lock().unwrap() = Some(token);
    let guard = Dropped(dropped);
    futures::stream::once(async { Ok(1) })
        .chain(futures::stream::pending())
        .map(move |x| {
            let _ = &guard;
            x
        })
        .boxed()
}

#[test]
fn stale_query_is_dropped() {
    let (mut h, b) = setup();
    b.query(h.state_mut(), |s| &mut s.q, async {
        sleep(Duration::from_millis(100)).await;
        Ok("old".to_string())
    });
    assert!(h.state().q.loading);
    b.query(h.state_mut(), |s| &mut s.q, async { Ok("new".to_string()) });
    h.settle();
    assert_eq!(h.state().q.current.as_deref(), Some("new"));
    assert!(!h.state().q.loading);
    assert_eq!(h.find_key("q").unwrap()["text"], "Some(\"new\")");
}

#[test]
fn set_discards_an_in_flight_query() {
    let (mut h, b) = setup();
    b.query(h.state_mut(), |s| &mut s.q, async {
        sleep(Duration::from_millis(50)).await;
        Ok("late".to_string())
    });
    Bridge::<S>::set(&mut h.state_mut().q, "set".to_string());
    assert!(!h.state().q.loading);
    h.settle();
    assert_eq!(h.state().q.current.as_deref(), Some("set"));
    assert_eq!(h.state().q.error, None);
}

#[test]
fn query_error_keeps_current() {
    let (mut h, b) = setup();
    Bridge::<S>::set(&mut h.state_mut().q, "kept".to_string());
    b.query(h.state_mut(), |s| &mut s.q, async { Err(Error::not_found("gone")) });
    assert_eq!(h.state().q.current.as_deref(), Some("kept"));
    h.settle();
    let q = &h.state().q;
    assert_eq!(
        (q.current.as_deref(), q.error.as_deref(), q.loading),
        (Some("kept"), Some("gone"), false)
    );
}

#[test]
fn command_runs_done_on_the_ui_thread() {
    let (mut h, b) = setup();
    b.command(async { Ok(2u32) }, |s: &mut S, _, r| s.done = r.ok());
    h.settle();
    assert_eq!(h.state().done, Some(2));
}

#[test]
fn live_keeps_only_the_newest() {
    let (mut h, b) = setup();
    let (stream, done) = finite((1..=100).map(Ok).collect());
    b.live(h.state_mut(), lq, |_| stream);
    assert!(h.state().lq.q.loading);
    drain(&done);
    h.frame();
    let s = h.state();
    assert_eq!((s.lq.q.current, s.lq.q.loading), (Some(100), false));
    // live() + one item update (100 items, one-slot mailbox) + the end-of-stream update
    assert_eq!(s.lq_calls, 3);
}

#[test]
fn live_error_ends_the_stream() {
    let (mut h, b) = setup();
    let (stream, done) = finite(vec![Ok(1), Err(Error::not_found("bad")), Ok(3)]);
    b.live(h.state_mut(), lq, |_| stream);
    drain(&done);
    h.frame();
    let q = &h.state().lq.q;
    assert_eq!((q.error.as_deref(), q.loading), (Some("bad"), false));
    assert_ne!(q.current, Some(3));
}

#[test]
fn every_keeps_order() {
    let (mut h, b) = setup();
    let (stream, done) = finite((1..=100).map(Ok).collect());
    let _handle = b.every(
        |_| stream,
        |s: &mut S, _, items| {
            s.batches += 1;
            s.seen.extend(items.into_iter().map(|r| r.unwrap()));
        },
    );
    drain(&done);
    h.frame();
    assert_eq!(h.state().seen, (1..=100).collect::<Vec<_>>());
    assert_eq!(h.state().batches, 1);

    // spread out: several batches, still every item in order
    h.state_mut().seen.clear();
    let _handle2 = b.every(
        |_| {
            futures::stream::iter(1..=20)
                .then(|i| async move {
                    sleep(Duration::from_millis(2)).await;
                    Ok(i)
                })
                .boxed()
        },
        |s: &mut S, _, items| s.seen.extend(items.into_iter().map(|r| r.unwrap())),
    );
    h.settle();
    assert_eq!(h.state().seen, (1..=20).collect::<Vec<_>>());
}

#[test]
fn dropping_an_every_handle_cancels() {
    let (mut h, b) = setup();
    let token = Arc::new(std::sync::Mutex::new(None));
    let dropped = Arc::new(AtomicBool::new(false));
    let (t, d) = (token.clone(), dropped.clone());
    let handle = b.every(
        move |tok| idle_stream(tok, t, d),
        |s: &mut S, _, items| s.seen.extend(items.into_iter().map(|r| r.unwrap())),
    );
    wait_for(|| token.lock().unwrap().is_some());
    drop(handle);
    wait_for(|| dropped.load(Ordering::SeqCst));
    assert!(token.lock().unwrap().as_ref().unwrap().is_cancelled());
    h.settle();
    assert!(
        h.state().seen.is_empty(),
        "a dropped handle's queued items are not applied"
    );
}

#[test]
fn replacing_or_dropping_a_live_slot_cancels() {
    let (mut h, b) = setup();
    let token = Arc::new(std::sync::Mutex::new(None));
    let dropped = Arc::new(AtomicBool::new(false));
    let (t, d) = (token.clone(), dropped.clone());
    b.live(h.state_mut(), lq, move |tok| idle_stream(tok, t, d));
    wait_for(|| token.lock().unwrap().is_some());

    // replacing the slot's handle cancels the old stream; its items no longer land
    b.live(h.state_mut(), lq, |_| futures::stream::iter([Ok(7)]).boxed());
    wait_for(|| dropped.load(Ordering::SeqCst));
    assert!(token.lock().unwrap().as_ref().unwrap().is_cancelled());
    h.settle();
    assert_eq!(h.state().lq.q.current, Some(7));

    // dropping the LiveQuery cancels too
    let token = Arc::new(std::sync::Mutex::new(None));
    let dropped = Arc::new(AtomicBool::new(false));
    let (t, d) = (token.clone(), dropped.clone());
    b.live(h.state_mut(), lq, move |tok| idle_stream(tok, t, d));
    wait_for(|| token.lock().unwrap().is_some());
    h.state_mut().lq = LiveQuery::default();
    wait_for(|| dropped.load(Ordering::SeqCst));
    assert!(token.lock().unwrap().as_ref().unwrap().is_cancelled());
}

#[test]
fn pending_hook_drives_settle() {
    let (mut h, b) = setup();
    assert_eq!(b.pending(), 0);
    b.query(h.state_mut(), |s| &mut s.q, async {
        sleep(Duration::from_millis(50)).await;
        Ok("x".to_string())
    });
    assert_eq!(b.pending(), 1);
    h.settle();
    assert_eq!(b.pending(), 0);
    assert_eq!(h.state().q.current.as_deref(), Some("x"));

    // a live stream that stays open after its items still settles (it goes quiet)
    let token = Arc::new(std::sync::Mutex::new(None));
    let dropped = Arc::new(AtomicBool::new(false));
    let (t, d) = (token.clone(), dropped.clone());
    b.live(h.state_mut(), lq, move |tok| idle_stream(tok, t, d));
    assert!(b.pending() > 0);
    h.settle();
    assert_eq!(h.state().lq.q.current, Some(1));
    assert!(!dropped.load(Ordering::SeqCst), "settling doesn't cancel the stream");
}

#[test]
fn settle_waits_for_a_slow_first_item() {
    let (mut h, b) = setup();
    b.live(h.state_mut(), lq, |_| {
        futures::stream::once(async {
            sleep(Duration::from_millis(800)).await;
            Ok(5)
        })
        .chain(futures::stream::pending())
        .boxed()
    });
    h.settle();
    assert_eq!(h.state().lq.q.current, Some(5));
}
