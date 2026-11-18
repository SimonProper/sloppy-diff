use std::sync::{Arc, Mutex};

use super::*;
use crate::cli::stub;

const FIXTURE: &str = include_str!("../../tests/fixtures/pr.json");

/// pr.json as gh prints it, with the viewer and `with` laid over the pull request.
fn answer(with: serde_json::Value) -> String {
    let mut json: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
    json["data"]["viewer"] = serde_json::json!({"avatarUrl": "https://avatars.githubusercontent.com/u/me?s=40"});
    let pr = json.pointer_mut("/data/repository/pullRequest").unwrap();
    for (k, v) in with.as_object().unwrap() {
        pr[k] = v.clone();
    }
    json.to_string()
}

/// Every stubbed call's argv; gh answers with `pr`, git fetch with `fetch`.
fn record(root: &str, pr: String, fetch: Result<String>) -> Arc<Mutex<Vec<Vec<String>>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    stub::set(root, move |c| {
        // the Stacks API, asked beside the query: none here, and not one of the calls these tests count
        if c.args.get(1).is_some_and(|a| a.starts_with("repos/")) {
            return Ok("[]".into());
        }
        log.lock()
            .unwrap()
            .push(std::iter::once(c.program.to_string()).chain(c.args.clone()).collect());
        match (c.program, c.args[0].as_str()) {
            ("gh", "api") => Ok(pr.clone()),
            ("gh", "config") => Ok("ssh\n".into()),
            _ => fetch.clone(),
        }
    });
    seen
}

#[test]
fn iso_ms_is_date_parse() {
    assert_eq!(iso_ms("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(iso_ms("2026-09-01T10:04:30Z"), Some(1_788_257_070_000));
    assert_eq!(iso_ms("2024-02-29T23:59:59.5Z"), Some(1_709_251_199_500));
    assert_eq!(iso_ms("2026-09-01T10:04:30+02:00"), None);
}

#[test]
fn checks_cover_all_outcomes_and_preserve_ties() {
    assert_eq!(to_checks(None), None);
    assert_eq!(to_checks(Some(&[])), None);
    let contexts: Vec<RawCheck> = serde_json::from_value(serde_json::json!([
        {"name":"success", "state":"SUCCESS"},
        {"name":"neutral", "status":"COMPLETED", "conclusion":"NEUTRAL"},
        {"name":"expected", "state":"EXPECTED"},
        {"name":"null", "status":"COMPLETED", "conclusion":null},
        {"name":"queued", "status":"QUEUED", "conclusion":"SUCCESS"},
        {"name":"error", "state":"ERROR"},
        {"name":"override", "state":"SUCCESS", "status":"COMPLETED", "conclusion":"FAILURE"},
        {"name":"skipped", "status":"COMPLETED", "conclusion":"SKIPPED"}
    ]))
    .unwrap();
    let checks = to_checks(Some(&contexts)).unwrap();
    assert_eq!(
        (checks.failing, checks.running, checks.passed, checks.skipped),
        (2, 2, 2, 2)
    );
    assert_eq!(
        checks.runs.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        [
            "null", "error", "expected", "queued", "success", "override", "neutral", "skipped"
        ]
    );
}

#[test]
fn a_re_run_check_counts_once_as_its_latest_run() {
    let run = |workflow: &str, name: &str, at: Option<&str>, conclusion: &str| {
        serde_json::json!({"name": name, "status": "COMPLETED", "conclusion": conclusion, "startedAt": at,
            "checkSuite": {"workflowRun": {"workflow": {"name": workflow}}}})
    };
    let status = |context: &str, state: &str| serde_json::json!({"context": context, "state": state});
    let contexts: Vec<RawCheck> = serde_json::from_value(serde_json::json!([
        run("Linear Sync", "sync", Some("2026-01-01T10:00:00Z"), "SUCCESS"),
        run("Linear Sync", "sync", Some("2026-01-01T12:00:00Z"), "SUCCESS"),
        run("Linear Sync", "sync", Some("2026-01-01T11:00:00Z"), "SUCCESS"),
        // a newer pass replaces an older fail
        run("PR Description", "check-description", Some("2026-01-01T10:00:00Z"), "FAILURE"),
        run("PR Description", "check-description", Some("2026-01-01T11:00:00Z"), "SUCCESS"),
        // and a newer fail an older pass
        run("CI", "test", Some("2026-01-01T11:00:00Z"), "FAILURE"),
        run("CI", "test", Some("2026-01-01T10:00:00Z"), "SUCCESS"),
        // the same name in another workflow is another check
        run("Nightly", "test", Some("2026-01-01T09:00:00Z"), "SKIPPED"),
        // one queued again counts as newest
        {"name": "lint", "status": "QUEUED", "checkSuite": {"workflowRun": {"workflow": {"name": "CI"}}}},
        run("CI", "lint", Some("2026-01-01T12:00:00Z"), "SUCCESS"),
        {"name": "lint", "status": "QUEUED", "checkSuite": {"workflowRun": {"workflow": {"name": "CI"}}}},
        status("ci/legacy", "FAILURE"),
        status("ci/legacy", "SUCCESS")
    ]))
    .unwrap();
    let checks = to_checks(Some(&contexts)).unwrap();
    let names: Vec<(&str, &str, CheckOutcome)> = checks
        .runs
        .iter()
        .map(|c| (c.workflow.as_str(), c.name.as_str(), c.outcome))
        .collect();
    assert_eq!(
        names,
        [
            ("CI", "test", CheckOutcome::Failing),
            ("CI", "lint", CheckOutcome::Running),
            ("Linear Sync", "sync", CheckOutcome::Passed),
            ("PR Description", "check-description", CheckOutcome::Passed),
            ("", "ci/legacy", CheckOutcome::Passed),
            ("Nightly", "test", CheckOutcome::Skipped),
        ]
    );
    assert_eq!(
        (checks.failing, checks.running, checks.passed, checks.skipped),
        (1, 1, 3, 1)
    );
}

#[tokio::test]
async fn load_asks_gh_for_the_pull_request() {
    let seen = record("/stub/load", answer(serde_json::json!({})), Ok(String::new()));
    let pr = load_pull_request("/stub/load", 17066).await.unwrap();
    assert_eq!(pr.number, 17066);
    assert_eq!(pr.viewer_avatar, "https://avatars.githubusercontent.com/u/me?s=40");
    let calls = seen.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    let q = format!("query={QUERY}");
    assert_eq!(
        calls[0],
        [
            "gh",
            "api",
            "graphql",
            "-F",
            "owner={owner}",
            "-F",
            "repo={repo}",
            "-F",
            "number=17066",
            "-f",
            &q
        ]
    );
    assert!(q.starts_with("query=query($owner: String!, $repo: String!, $number: Int!) {"));
}

#[tokio::test]
async fn no_pull_request_and_bad_numbers() {
    let mut json: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
    json["data"]["repository"]["pullRequest"] = serde_json::Value::Null;
    let seen = record("/stub/none", json.to_string(), Ok(String::new()));
    let e = load_pull_request("/stub/none", 5).await.unwrap_err();
    assert_eq!(e.to_string(), "No pull request #5");
    // turned down before gh is asked
    for n in [0, 10_000_000_000] {
        let e = load_pull_request("/stub/none", n).await.unwrap_err();
        assert_eq!(e.to_string(), format!("Invalid pull request number: {n}"));
        assert!(read_pull_request("/stub/none", n).await.is_err());
        assert!(checkout_pull_request(Path::new("/stub/none"), n).await.is_err());
    }
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn checkout_runs_gh_pr_checkout() {
    let seen = record("/stub/checkout", String::new(), Ok(String::new()));
    checkout_pull_request(Path::new("/stub/checkout"), 42).await.unwrap();
    assert_eq!(seen.lock().unwrap()[0], ["gh", "pr", "checkout", "42"]);
}

// These exercise real commit lookup; the git fake deliberately supplies canned commits.
mod git_reads {
    use super::*;
    use sloppy_git::testing::TestRepo;

    /// main: m1 ── m2 ── …, feature: m1 ── f1 ── f2
    fn repo() -> TestRepo {
        TestRepo::graph()
    }

    fn full(r: &TestRepo, rev: &str) -> String {
        r.git(&["rev-parse", rev])
    }

    #[tokio::test]
    async fn read_with_both_commits_here() {
        let r = repo();
        let (base, head) = (full(&r, "m2"), full(&r, "feature"));
        let pr = answer(serde_json::json!({"baseRefOid": base, "headRefOid": head}));
        let seen = record(r.root(), pr, Err(Error::msg("no fetch")));
        let read = read_pull_request(r.root(), 17066).await.unwrap();
        assert_eq!(read.from, r.sha("m1").await);
        assert_eq!(read.to, r.sha("feature").await);
        assert_eq!(read.pr.behind, Some(1));
        // nothing fetched
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn read_fetches_a_missing_head_with_the_ssh_url() {
        let r = repo();
        let pr = answer(serde_json::json!({"baseRefOid": full(&r, "m2"), "headRefOid": "a".repeat(40)}));
        let seen = record(r.root(), pr, Ok(String::new()));
        // the stub fetched nothing, so the head stays unknown
        assert!(read_pull_request(r.root(), 17066).await.is_err());
        let calls = seen.lock().unwrap().clone();
        assert_eq!(calls[1], ["gh", "config", "get", "git_protocol"]);
        assert_eq!(
            calls[2][7..],
            [
                "fetch",
                "--quiet",
                "git@github.com:sveltejs/kit.git",
                "refs/pull/17066/head"
            ]
        );
        assert_eq!(calls.len(), 3);
    }

    #[tokio::test]
    async fn read_fetches_missing_commits_with_https_when_protocol_fails() {
        let source = repo();
        source.git(&["checkout", "-q", "feature"]);
        source.commit("new head");
        let head = full(&source, "HEAD");
        source.git(&["checkout", "-q", "main"]);
        source.commit("new base");
        let base = full(&source, "HEAD");
        let target = repo();
        let before = target.git(&["show-ref"]);
        let response = answer(serde_json::json!({"baseRefOid": base, "headRefOid": head}));
        let (root, origin) = (target.root().to_string(), source.root().to_string());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        stub::set(target.root(), move |c| {
            if c.args.get(1).is_some_and(|a| a.starts_with("repos/")) {
                return Ok("[]".into());
            }
            log.lock().unwrap().push(c.args.clone());
            if c.program == "gh" {
                return if c.args[0] == "api" {
                    Ok(response.clone())
                } else {
                    Err(Error::msg("no protocol"))
                };
            }
            assert_eq!(&c.args[7..9], ["--quiet", "https://github.com/sveltejs/kit"]);
            let revision = if c.args[9].starts_with("refs/pull/") {
                &head
            } else {
                &base
            };
            let status = std::process::Command::new("git")
                .args(["-C", &root, "fetch", "--quiet", &origin, revision])
                .status()
                .unwrap();
            assert!(status.success());
            Ok(String::new())
        });
        let read = read_pull_request(target.root(), 17066).await.unwrap();
        assert_eq!(read.from, source.sha("m1").await);
        assert_eq!(read.to, source.sha("feature").await);
        assert_eq!(read.pr.behind, Some(5));
        assert_eq!(target.git(&["show-ref"]), before);
        let calls = seen.lock().unwrap();
        assert_eq!(calls.len(), 4);
        assert_eq!(calls[2][9], "refs/pull/17066/head");
        assert_eq!(calls[3][9], read.pr.base_ref_oid);
    }

    #[tokio::test]
    async fn a_head_that_cant_be_fetched_fails() {
        let r = repo();
        let pr = answer(serde_json::json!({"baseRefOid": full(&r, "m2"), "headRefOid": "a".repeat(40)}));
        record(r.root(), pr, Err(Error::msg("fetch failed")));
        assert_eq!(
            read_pull_request(r.root(), 17066).await.unwrap_err().to_string(),
            "fetch failed"
        );
    }

    #[tokio::test]
    async fn a_base_that_cant_be_fetched() {
        let r = repo();
        let pr = answer(serde_json::json!({"baseRefOid": "b".repeat(40), "headRefOid": full(&r, "feature")}));
        let seen = record(r.root(), pr, Err(Error::msg("gone")));
        let e = read_pull_request(r.root(), 17066).await.unwrap_err();
        assert_eq!(
            e.to_string(),
            "The base of #17066, teemingc-netlify-adapter-node-runtime, can't be fetched from GitHub"
        );
        let calls = seen.lock().unwrap().clone();
        assert_eq!(
            calls[2][8..],
            ["--quiet", "git@github.com:sveltejs/kit.git", &"b".repeat(40)]
        );
    }

    #[tokio::test]
    async fn no_shared_history() {
        let r = repo();
        r.git(&["checkout", "-q", "--orphan", "alone"]);
        r.commit("a1");
        let pr = answer(serde_json::json!({"baseRefOid": full(&r, "m2"), "headRefOid": full(&r, "alone")}));
        record(r.root(), pr, Ok(String::new()));
        assert_eq!(
            read_pull_request(r.root(), 17066).await.unwrap_err().to_string(),
            "#17066 shares no history with teemingc-netlify-adapter-node-runtime"
        );
    }
}
