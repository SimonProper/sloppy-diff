//! owner: D4-WP3 — 40 §9.4 J1–J7 (`jobs.test.ts`; J5–J7 added, verified against jobs.ts)

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use sloppy_ai::{Job, JobEvent, JobQueue, watch_job};
use sloppy_core::Error;
use sloppy_core::process::Cmd;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug, PartialEq)]
enum Ev {
    Tick(i64),
    Done,
    Error(String),
}

impl JobEvent for Ev {
    fn is_final(&self) -> bool {
        matches!(self, Ev::Done | Ev::Error(_))
    }
    fn failed(message: String) -> Self {
        Ev::Error(message)
    }
}

fn sum(total: i64, e: &Ev) -> i64 {
    match e {
        Ev::Tick(n) => total + n,
        _ => total,
    }
}

fn queue() -> &'static JobQueue<Ev> {
    Box::leak(Box::new(JobQueue::new("test")))
}

/// A job that only emits when the test says so: its run just returns.
fn manual() -> (&'static JobQueue<Ev>, Arc<Job<Ev>>) {
    let q = queue();
    let job = q.start("k".into(), |_| Box::pin(async { Ok(()) }));
    (q, job)
}

#[tokio::test]
async fn j1_a_finished_job_is_its_final_state_once() {
    let (q, job) = manual();
    q.emit(&job, Ev::Tick(2));
    q.emit(&job, Ev::Tick(3));
    q.emit(&job, Ev::Done);
    let states: Vec<i64> = watch_job(job, sum, 0, CancellationToken::new()).collect().await;
    assert_eq!(states, [5]);
}

#[tokio::test]
async fn j2_what_was_said_before_then_each_change_until_it_finishes() {
    let (q, job) = manual();
    q.emit(&job, Ev::Tick(1));
    let states = tokio::spawn(watch_job(job.clone(), sum, 0, CancellationToken::new()).collect::<Vec<_>>());
    sleep(Duration::from_millis(10)).await;
    q.emit(&job, Ev::Tick(2));
    sleep(Duration::from_millis(100)).await;
    q.emit(&job, Ev::Tick(3));
    q.emit(&job, Ev::Done);
    assert_eq!(states.await.unwrap(), [1, 3, 6]);
}

#[tokio::test]
async fn j3_stops_when_the_page_goes_away() {
    let (_, job) = manual();
    let cancel = CancellationToken::new();
    let stream = watch_job(job.clone(), sum, 0, cancel.clone());
    cancel.cancel();
    let states: Vec<i64> = stream.collect().await;
    assert_eq!(states, [0]);
    assert_eq!(job.listener_count(), 0);
}

#[tokio::test]
async fn j3_a_watch_dropped_mid_wait_leaves_no_listener() {
    let (_, job) = manual();
    let mut stream = Box::pin(watch_job(job.clone(), sum, 0, CancellationToken::new()));
    assert_eq!(stream.next().await, Some(0));
    assert_eq!(job.listener_count(), 1);
    drop(stream);
    assert_eq!(job.listener_count(), 0);
}

#[tokio::test]
async fn j4_what_was_sent_keeps_its_value_as_the_state_moves_on() {
    fn push(mut list: Vec<i64>, e: &Ev) -> Vec<i64> {
        if let Ev::Tick(n) = e {
            list.push(*n);
        }
        list
    }
    let (q, job) = manual();
    let states = tokio::spawn(watch_job(job.clone(), push, vec![], CancellationToken::new()).collect::<Vec<_>>());
    sleep(Duration::from_millis(10)).await;
    q.emit(&job, Ev::Tick(1));
    q.emit(&job, Ev::Done);
    assert_eq!(states.await.unwrap(), [vec![], vec![1]]);
}

#[tokio::test]
async fn j5_start_twice_while_running_joins() {
    let (q, job) = manual();
    let again = q.start("k".into(), |_| panic!("a running job is joined, not run again"));
    assert!(Arc::ptr_eq(&job, &again));
    assert!(Arc::ptr_eq(&job, &q.get("k").unwrap()));

    // finished: the next start replaces it
    q.emit(&job, Ev::Done);
    let next = q.start("k".into(), |_| Box::pin(async { Ok(()) }));
    assert!(!Arc::ptr_eq(&job, &next));
    assert!(Arc::ptr_eq(&next, &q.get("k").unwrap()));
}

#[tokio::test]
async fn j6_cancel_kills_the_child_and_ends_cancelled() {
    let (q, job) = manual();
    let spawned = Cmd::new("sleep").arg("30").spawn().unwrap();
    job.set_child(spawned.killer);
    q.cancel("k");
    assert!(job.finished());
    assert!(job.stop.is_cancelled());
    assert_eq!(job.events().last(), Some(&Ev::Error("Cancelled".into())));
    let code = tokio::time::timeout(Duration::from_secs(5), spawned.exited.wait())
        .await
        .unwrap();
    assert_eq!(code, None, "killed by a signal");

    // a finished job ignores cancel and later events
    q.cancel("k");
    q.emit(&job, Ev::Tick(1));
    assert_eq!(job.events().len(), 1);
}

#[tokio::test]
async fn j7_a_failed_run_ends_with_its_message() {
    let q = queue();
    let job = q.start("k".into(), |_| Box::pin(async { Err(Error::msg("boom")) }));
    let states: Vec<Vec<Ev>> = watch_job(
        job,
        |mut all, e| {
            all.push(e.clone());
            all
        },
        vec![],
        CancellationToken::new(),
    )
    .collect()
    .await;
    assert_eq!(states.last().unwrap().last(), Some(&Ev::Error("boom".into())));
}

#[tokio::test]
async fn listeners_run_after_the_lock_and_may_cancel() {
    // D4-R30: a listener calling cancel must not deadlock, and the event after it is ignored
    let (q, job) = manual();
    let seen = Arc::new(std::sync::Mutex::new(vec![]));
    let s = seen.clone();
    job.listen(Arc::new(move |e: &Ev| {
        s.lock().unwrap().push(e.clone());
        if *e == Ev::Tick(1) {
            q.cancel("k");
        }
    }));
    q.emit(&job, Ev::Tick(1));
    q.emit(&job, Ev::Tick(2));
    assert_eq!(*seen.lock().unwrap(), [Ev::Tick(1), Ev::Error("Cancelled".into())]);
    assert_eq!(job.events(), [Ev::Tick(1), Ev::Error("Cancelled".into())]);
}
