//! owner: D4-WP0 (skeleton; INT after W1) — 04 §4 backend fakes
//! The real API's names and signatures with no IO and no processes: one canned guide (`fake/guide.json`,
//! over sloppy-diff's fake hunks), an in-memory provider pref, and a scripted guide run.

use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use futures::stream::Stream;
use sloppy_core::types::{AgentProvider, BranchInfo, Commit, Guide, GuideEvent, GuideListing};
use sloppy_core::{Error, Result};
use tokio_util::sync::CancellationToken;

use crate::{AgentOptions, AgentRun, BranchStatus, GuideProgress, GuideRange, Job, JobQueue, Purpose, RangeInfo};

static GUIDE: LazyLock<Guide> =
    LazyLock::new(|| serde_json::from_str(include_str!("fake/guide.json")).expect("fake/guide.json is a Guide"));
static PROVIDER: Mutex<AgentProvider> = Mutex::new(AgentProvider::Claude);
static GUIDES: LazyLock<JobQueue<GuideEvent>> = LazyLock::new(|| JobQueue::new("guides"));

/// Between scripted progress items (04 §4).
const STEP: Duration = Duration::from_millis(120);

fn commit() -> Commit {
    Commit {
        sha: "222222222222".into(),
        subject: "after".into(),
        author: "smoke".into(),
        date: "2026-01-01T00:00:00+00:00".into(),
        refs: vec![],
        parents: vec!["111111111111".into()],
    }
}

// ---- provider ----

pub fn default_provider() -> Result<AgentProvider> {
    Ok(AgentProvider::Claude)
}

pub fn model_for(p: AgentProvider, purpose: Purpose) -> Option<String> {
    None
}

pub fn get_agent_provider() -> Result<AgentProvider> {
    Ok(*PROVIDER.lock().unwrap())
}

pub fn set_agent_provider(p: AgentProvider) -> Result<AgentProvider> {
    *PROVIDER.lock().unwrap() = p;
    Ok(p)
}

// ---- runner ----

/// GAP(D4-WP0-1): `Killer` / `StderrTail` / `Exited` have no constructor without a child, so no fake `AgentRun`.
pub async fn run_agent(o: AgentOptions) -> Result<AgentRun> {
    Err(Error::msg("The fake build runs no agent"))
}

// ---- guide API ----

pub async fn get_branch(repo: &str, branch: &str) -> Result<BranchStatus> {
    Ok(BranchStatus::Ready(BranchInfo {
        name: branch.into(),
        base: "main".into(),
        merge_base: "111111111111".into(),
        merged: false,
        tip: "222222222222".into(),
        commits: vec![commit()],
    }))
}

pub async fn get_range(repo: &str, start: &str, stop: &str) -> Result<RangeInfo> {
    Ok(RangeInfo {
        start: start.into(),
        stop: stop.into(),
        commits: vec![commit()],
        has_guide: true,
        running: false,
    })
}

pub async fn generate_guide(
    repo: &str,
    start: &str,
    stop: &str,
    pr: Option<u64>,
    previous: Option<(String, String)>,
) -> Result<GuideRange> {
    Ok(GuideRange {
        repo: repo.into(),
        start: start.into(),
        stop: stop.into(),
    })
}

/// Always a run: status, two tools, status, done; `STEP` apart, then ends.
pub fn follow_guide(
    repo: &str,
    start: &str,
    stop: &str,
    cancel: CancellationToken,
) -> Result<impl Stream<Item = GuideProgress> + Send + 'static + use<>> {
    let done = (start.to_string(), stop.to_string());
    Ok(async_stream::stream! {
        let mut p = GuideProgress::default();
        let steps: [fn(&mut GuideProgress); 4] = [
            |p| p.status = Some("Reading the commits".into()),
            |p| p.tools.push("Reading src/greet.rs".into()),
            |p| p.tools.push("Reading src/farewell.rs".into()),
            |p| p.status = Some("Writing the guide".into()),
        ];
        for step in steps {
            step(&mut p);
            yield p.clone();
            tokio::select! {
                _ = tokio::time::sleep(STEP) => {}
                _ = cancel.cancelled() => return,
            }
        }
        p.done = Some(done);
        yield p;
    })
}

pub fn cancel_guide(repo: &str, start: &str, stop: &str) {}

pub async fn delete_saved_guide(repo: &str, start: &str, stop: &str) -> Result<()> {
    Ok(())
}

// ---- storage ----

pub async fn load_guide(root: &str, start: &str, stop: &str) -> Option<Guide> {
    Some(Guide {
        repo: root.into(),
        start: start.into(),
        stop: stop.into(),
        ..GUIDE.clone()
    })
}

pub async fn save_guide(g: &Guide) -> Result<()> {
    Ok(())
}

pub async fn delete_guide(root: &str, start: &str, stop: &str) -> Result<()> {
    Ok(())
}

pub async fn guide_ending_at(root: &str, tips: &[String]) -> Option<Guide> {
    None
}

pub async fn guide_of_pr(root: &str, pr: u64) -> Option<Guide> {
    None
}

pub async fn list_guides() -> Vec<GuideListing> {
    vec![GuideListing {
        repo: GUIDE.repo.clone(),
        title: GUIDE.title.clone(),
        start: GUIDE.start.clone(),
        stop: GUIDE.stop.clone(),
        created_at: GUIDE.created_at.clone(),
        sections: GUIDE.sections.len() as u32,
    }]
}

// ---- jobs ----

/// Reaches `JobQueue::start` (D4-WP3); nothing in the fake app calls it (`generate_guide` doesn't).
pub fn start_guide(
    root: &str,
    start: &str,
    stop: &str,
    pr: Option<u64>,
    previous: Option<(String, String)>,
    provider: AgentProvider,
) -> Arc<Job<GuideEvent>> {
    GUIDES.start(format!("{root}\0{start}\0{stop}"), |_| Box::pin(async { Ok(()) }))
}

pub fn get_job(root: &str, start: &str, stop: &str) -> Option<Arc<Job<GuideEvent>>> {
    None
}

pub fn cancel_job(root: &str, start: &str, stop: &str) {}

#[cfg(test)]
mod tests {
    use futures::StreamExt;

    use super::*;

    #[tokio::test]
    async fn follow_guide_scripts_a_run_to_done() {
        // owned args dropped before polling: the stream must not borrow them (`use<>`)
        let stream = {
            let (start, stop) = (String::from("a"), String::from("b"));
            follow_guide("/r", &start, &stop, CancellationToken::new()).unwrap()
        };
        let items: Vec<GuideProgress> = stream.collect().await;
        assert_eq!(items.len(), 5);
        let last = items.last().unwrap();
        assert_eq!(last.done, Some(("a".into(), "b".into())));
        assert_eq!(last.tools.len(), 2);
        assert_eq!(last.status.as_deref(), Some("Writing the guide"));
    }

    #[test]
    fn the_canned_guide_parses() {
        assert_eq!(GUIDE.sections.len(), 2);
    }
}
