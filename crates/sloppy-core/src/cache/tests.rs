use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use futures::FutureExt;

use super::*;
use crate::Error;

static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn fresh() -> tokio::sync::MutexGuard<'static, ()> {
    let guard = LOCK.lock().await;
    reset();
    guard
}

/// `async () => ++calls`
fn counter() -> impl Fn() -> BoxFuture<'static, Result<u32>> + Clone + Send + 'static {
    let calls = Arc::new(AtomicU32::new(0));
    move || {
        let calls = calls.clone();
        async move { Ok(calls.fetch_add(1, Ordering::SeqCst) + 1) }.boxed()
    }
}

fn value<T: Send + 'static>(v: T) -> impl FnOnce() -> BoxFuture<'static, Result<T>> + Send + 'static {
    move || async move { Ok(v) }.boxed()
}

fn failing<T: Send + 'static>() -> impl FnOnce() -> BoxFuture<'static, Result<T>> + Send + 'static {
    || async { Err(Error::msg("offline")) }.boxed()
}

#[tokio::test]
async fn diff_lru_drops_least_recently_used_past_40() {
    let _g = fresh().await;
    for i in 0..40 {
        store_diff(format!("d{i}"), i, 1);
    }
    assert_eq!(cached_diff::<i32>("d0"), Some(0)); // now most recent, d1 is oldest
    store_diff("d40".into(), 40, 1);
    assert_eq!(cached_diff::<i32>("d1"), None);
    assert_eq!(cached_diff::<i32>("d0"), Some(0));
    assert_eq!(cached_diff::<i32>("d40"), Some(40));
}

#[tokio::test]
async fn diff_weight_cap_keeps_the_newest() {
    let _g = fresh().await;
    store_diff("a".into(), "a", 200_000);
    store_diff("b".into(), "b", 100_000);
    assert_eq!(cached_diff::<&str>("a"), Some("a"));
    store_diff("c".into(), "c", 1);
    assert_eq!(cached_diff::<&str>("b"), None);
    store_diff("huge".into(), "huge", 1_000_000);
    assert_eq!(cached_diff::<&str>("a"), None);
    assert_eq!(cached_diff::<&str>("huge"), Some("huge"));
}

#[tokio::test]
async fn re_storing_a_key_replaces_its_weight() {
    let _g = fresh().await;
    store_diff("a".into(), 1, 299_999);
    store_diff("a".into(), 2, 1);
    store_diff("b".into(), 3, 299_999);
    assert_eq!(cached_diff::<i32>("a"), Some(2));
}

#[tokio::test]
async fn remember_once_per_version_and_forgets_failures() {
    let _g = fresh().await;
    let c = counter();
    assert_eq!(remember("k".into(), "v1".into(), c.clone()).await.unwrap(), 1);
    assert_eq!(remember("k".into(), "v1".into(), c.clone()).await.unwrap(), 1);
    assert_eq!(remember("k".into(), "v2".into(), c.clone()).await.unwrap(), 2);
    assert!(remember::<u32>("f".into(), "v".into(), failing()).await.is_err());
    assert_eq!(remember("f".into(), "v".into(), c.clone()).await.unwrap(), 3);
}

#[tokio::test]
async fn revalidate_serves_last_read_not_past_a_write() {
    let _g = fresh().await;
    let c = counter();
    let read = || revalidate_pr(pr_key("/repo", 1), c.clone(), true);

    let first = read();
    assert!(first.fresh.is_none());
    assert_eq!(first.now.await.unwrap(), 1);

    let second = read();
    assert_eq!(second.now.await.unwrap(), 1);
    assert_eq!(second.fresh.unwrap().await.unwrap(), 2);
    assert_eq!(read().now.await.unwrap(), 2);

    forget_pr("/repo", 1, "/repo");
    let after = read();
    assert!(after.fresh.is_none());
    assert_eq!(after.now.await.unwrap(), 4);
}

#[tokio::test]
async fn revalidate_keeps_other_prs_past_a_write_and_rereads_the_list() {
    let _g = fresh().await;
    let other = pr_key("/repo", 2);
    revalidate_pr(other.clone(), value("other"), false).now.await.unwrap();
    revalidate_pr(prs_key("/repo"), value("list"), false).now.await.unwrap();
    forget_pr("/repo", 1, "/repo");
    assert!(revalidate_pr(other, value("next"), false).fresh.is_none());
    let list = revalidate_pr(prs_key("/repo"), value("new list"), false);
    assert_eq!(list.now.await.unwrap(), "list");
    assert_eq!(list.fresh.unwrap().await.unwrap(), "new list");
}

#[tokio::test]
async fn revalidate_drops_a_read_in_flight_across_a_write() {
    let _g = fresh().await;
    let (finish, rx) = tokio::sync::oneshot::channel::<&'static str>();
    let key = pr_key("/repo", 3);
    let going = revalidate_pr(
        key.clone(),
        move || async move { rx.await.map_err(|e| Error::msg(e.to_string())) }.boxed(),
        false,
    );
    forget_pr("/repo", 3, "/repo");
    finish.send("before").unwrap();
    going.now.await.unwrap();
    assert_eq!(revalidate_pr(key, value("after"), false).now.await.unwrap(), "after");
}

#[tokio::test]
async fn revalidate_keeps_last_read_when_rereading_fails() {
    let _g = fresh().await;
    revalidate_pr("pr-fail".into(), value("kept"), false).now.await.unwrap();
    let failed = revalidate_pr::<&str>("pr-fail".into(), failing(), true);
    assert!(failed.fresh.unwrap().await.is_err());
    assert_eq!(
        revalidate_pr("pr-fail".into(), value("next"), true).now.await.unwrap(),
        "kept"
    );
}

#[tokio::test]
async fn revalidate_serves_a_recent_read_unless_forced() {
    let _g = fresh().await;
    let c = counter();
    let read = |force| revalidate_pr("pr-recent".into(), c.clone(), force);
    read(false).now.await.unwrap();
    let shared = read(false);
    assert!(shared.fresh.is_none());
    assert_eq!(shared.now.await.unwrap(), 1);
    assert_eq!(read(true).fresh.unwrap().await.unwrap(), 2);
    advance(Duration::from_millis(10_001));
    assert_eq!(read(false).fresh.unwrap().await.unwrap(), 3);
}

#[tokio::test]
async fn recent_read_shares_a_recent_read_in_flight_included() {
    let _g = fresh().await;
    let c = counter();
    let read = |force| recent_read("recent-test".into(), c.clone(), force);
    let (a, b) = (read(false), read(false));
    assert_eq!((a.await.unwrap(), b.await.unwrap()), (1, 1));
    assert_eq!(read(true).await.unwrap(), 2);
    forget_pr("/repo", 1, "/repo");
    assert_eq!(read(false).await.unwrap(), 3);
    advance(Duration::from_millis(10_001));
    assert_eq!(read(false).await.unwrap(), 4);
    assert_eq!(read(false).await.unwrap(), 4);
}

#[tokio::test]
async fn recent_read_forgets_failures() {
    let _g = fresh().await;
    assert!(
        recent_read::<&str>("recent-fail".into(), failing(), false)
            .await
            .is_err()
    );
    assert_eq!(
        recent_read("recent-fail".into(), value("next"), false).await.unwrap(),
        "next"
    );
}

#[test]
fn keys_keep_the_nul_separators() {
    assert_eq!(pr_key("/r", 7), "/r\0pr\x007");
    assert_eq!(prs_key("/r"), "/r\0prs");
}
