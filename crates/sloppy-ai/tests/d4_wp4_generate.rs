//! owner: D4-WP4 — 40 §9.4 J8–J11, §9.5 G1–G10 + A1–A2, §9.6 X1–X3: guide jobs against the stub CLI
//! (generate.test.ts, provider-generation.test.ts, the re-homed explainer cases; added rows verified against
//! generate.ts / guides.remote.ts, see gaps/D4-WP4.md).

mod support;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use serde_json::json;
use sloppy_ai::guide::GUIDE_SCHEMA;
use sloppy_ai::{
    Job, cancel_guide, cancel_job, default_provider, follow_guide, generate_guide, get_job, get_range, load_guide,
    start_guide,
};
use sloppy_core::Error;
use sloppy_core::env::{EnvGuard, override_var, test_lock};
use sloppy_core::types::{AgentProvider, GuideEvent};
use sloppy_git::testing::TestRepo;
use support::Stub;
use tokio_util::sync::CancellationToken;

/// A repo with one commit, the stub as both CLIs, `GUIDES_DIR` in a temp dir, a runtime; env held for the test.
struct Case {
    repo: TestRepo,
    stub: Stub,
    guides: tempfile::TempDir,
    _env: Vec<EnvGuard>,
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl Case {
    fn new() -> Case {
        let lock = test_lock();
        let stub = Stub::new();
        let guides = tempfile::Builder::new()
            .prefix("sloppy-code-generate-")
            .tempdir()
            .unwrap();
        let bin = stub.bin.to_str().unwrap();
        let env = vec![
            override_var("GUIDES_DIR", Some(guides.path().to_str().unwrap())),
            override_var("CLAUDE_BIN", Some(bin)),
            override_var("CODEX_BIN", Some(bin)),
            override_var("AI_PROVIDER", None),
            override_var("GUIDE_MODEL", None),
            override_var("CODEX_MODEL", None),
            override_var("CODEX_GUIDE_MODEL", None),
        ];
        let repo = TestRepo::new("sloppy-code-generate-repo-");
        repo.git(&["init", "-q", "-b", "main"]);
        repo.commit("empty start");
        Case {
            repo,
            stub,
            guides,
            _env: env,
            _lock: lock,
        }
    }

    fn root(&self) -> &str {
        self.repo.root()
    }

    fn set(&mut self, name: &str, value: Option<&str>) {
        self._env.push(override_var(name, value));
    }

    /// A fresh commit adding `<name>.txt` (`size` x's); returns the resolved HEAD~1..HEAD.
    fn range(&self, name: &str, size: usize) -> (String, String) {
        std::fs::write(
            Path::new(self.root()).join(format!("{name}.txt")),
            "x".repeat(size) + "\n",
        )
        .unwrap();
        self.repo.git(&["add", "-A"]);
        self.repo.commit(name);
        self.head()
    }

    fn head(&self) -> (String, String) {
        let sha = |rev: &str| self.repo.git(&["rev-parse", "--short=12", "--verify", rev]);
        (sha("HEAD~1"), sha("HEAD"))
    }

    fn init() -> serde_json::Value {
        json!({"type":"system","subtype":"init","model":"stub"})
    }

    /// Stub mode `result`: init(model stub), then a draft with no sections.
    fn result(&self) {
        self.stub.events(&[
            Case::init(),
            json!({"type":"result","structured_output":{"title":"T","summary":"S","sections":[]}}),
        ]);
    }
}

fn run<T>(test: impl Future<Output = T>) -> T {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        tokio::time::timeout(Duration::from_secs(60), test)
            .await
            .expect("timed out")
    })
}

/// The job's last event, once it has finished.
async fn finished(job: &Arc<Job<GuideEvent>>) -> GuideEvent {
    while !job.finished() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    job.events().pop().unwrap()
}

fn error(message: &str) -> GuideEvent {
    GuideEvent::Error {
        message: message.into(),
    }
}

fn done(start: &str, stop: &str) -> GuideEvent {
    GuideEvent::Done {
        start: start.into(),
        stop: stop.into(),
    }
}

fn status(text: &str) -> GuideEvent {
    GuideEvent::Status { text: text.into() }
}

/// The value after `flag` in the argv.
fn after<'a>(args: &'a [String], flag: &str) -> &'a str {
    let i = args
        .iter()
        .position(|a| a == flag)
        .unwrap_or_else(|| panic!("no {flag} in {args:?}"));
    &args[i + 1]
}

// ---- 9.5 generate.test.ts ---------------------------------------------------------------------------------------

#[test]
fn g1_a_result_is_saved_as_the_guide() {
    let case = Case::new();
    case.result();
    let (start, stop) = case.range("saved", 10);
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude);
        assert_eq!(finished(&job).await, done(&start, &stop));
        let g = load_guide(case.root(), &start, &stop).await.unwrap();
        assert_eq!(g.title, "T");
        assert_eq!(g.provider, Some(AgentProvider::Claude));
        assert_eq!(g.model, "stub");
        assert_eq!(g.sections[0].title, "Other changes");
    });
}

#[test]
fn g2_exiting_before_reading_a_large_prompt_is_an_error_not_a_crash() {
    let case = Case::new();
    case.stub.quit_before_input().exit_code(3);
    let (start, stop) = case.range("early", 400_000);
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude);
        assert_eq!(
            finished(&job).await,
            error("Claude Code exited with code 3 before finishing")
        );
    });
}

#[test]
fn g3_cancelling_while_reading_never_starts_the_cli() {
    let case = Case::new();
    case.result();
    let (start, stop) = case.range("cancelled", 10);
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude);
        cancel_job(case.root(), &start, &stop);
        assert_eq!(finished(&job).await, error("Cancelled"));
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!case.stub.recorded());
        assert_eq!(load_guide(case.root(), &start, &stop).await, None);
    });
}

#[test]
fn g4_the_event_sequence() {
    let case = Case::new();
    let file = Path::new(case.root()).join("a.ts");
    case.stub.events(&[
        Case::init(),
        json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":file}}]}}),
        json!({"type":"result","structured_output":{"title":"T","summary":"S","sections":[]}}),
    ]);
    let (start, stop) = case.range("sequence", 10);
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude);
        finished(&job).await;
        assert_eq!(
            job.events(),
            [
                status("Reading commits and diff"),
                status("Starting Claude Code"),
                status("Claude Code is reviewing the change (stub)"),
                GuideEvent::Tool {
                    text: "Reading a.ts".into()
                },
                status("Writing the guide"),
                done(&start, &stop),
            ]
        );
    });
}

#[test]
fn g5_an_empty_commit_has_nothing_to_guide() {
    let case = Case::new();
    case.result();
    case.repo.commit("nothing");
    let (start, stop) = case.head();
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude);
        assert_eq!(
            finished(&job).await,
            error("There are no content changes to guide in this range.")
        );
        assert!(!case.stub.recorded());
    });
}

#[test]
fn g6_an_error_result_is_the_jobs_error() {
    let case = Case::new();
    case.stub.events(&[
        Case::init(),
        json!({"type":"result","is_error":true,"result":"Not logged in"}),
    ]);
    let (start, stop) = case.range("logged-out", 10);
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude);
        assert_eq!(finished(&job).await, error("Not logged in"));
    });
}

#[test]
fn g7_a_missing_cli_cannot_start() {
    let mut case = Case::new();
    case.set("CLAUDE_BIN", Some("/no/such/claude"));
    let (start, stop) = case.range("missing", 10);
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude);
        let GuideEvent::Error { message } = finished(&job).await else {
            panic!("not an error")
        };
        assert!(message.starts_with("Couldn't start Claude Code: "), "{message}");
        assert_eq!(message, "Couldn't start Claude Code: spawn /no/such/claude ENOENT");
    });
}

#[test]
fn g8_exiting_without_a_result() {
    let case = Case::new();
    case.stub.events(&[Case::init()]);
    let (start, stop) = case.range("no-result", 10);
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude);
        assert_eq!(
            finished(&job).await,
            error("Claude Code exited with code 0 before finishing")
        );
    });
}

#[test]
fn g8b_stderr_wins_over_the_exit_code() {
    let case = Case::new();
    case.stub
        .events(&[Case::init()])
        .exit_code(1)
        .stderr("  Not authorised\n");
    let (start, stop) = case.range("stderr", 10);
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude);
        assert_eq!(finished(&job).await, error("Not authorised"));
    });
}

#[test]
fn g9_a_result_without_structured_output() {
    let case = Case::new();
    case.stub
        .events(&[Case::init(), json!({"type":"result","result":"done"})]);
    let (start, stop) = case.range("unstructured", 10);
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude);
        assert_eq!(finished(&job).await, error("Claude Code stopped without a guide"));
    });
}

#[test]
fn g9b_a_malformed_draft_is_no_guide() {
    let case = Case::new();
    case.stub.events(&[
        Case::init(),
        json!({"type":"result","structured_output":{"title":"T","summary":"S","sections":"nope"}}),
    ]);
    let (start, stop) = case.range("malformed", 10);
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude);
        assert_eq!(finished(&job).await, error("Claude Code stopped without a guide"));
        assert_eq!(load_guide(case.root(), &start, &stop).await, None);
    });
}

#[test]
fn g10_missing_commits_and_notes_default_to_empty() {
    let case = Case::new();
    let (start, stop) = case.range("defaults", 10);
    let id = run(async {
        let patch = sloppy_git::read_diff(case.root(), &start, &stop).await.unwrap();
        sloppy_diff::parse_diff(&patch)[0].hunks[0].id.clone()
    });
    case.stub.events(&[
        Case::init(),
        json!({"type":"result","structured_output":{"title":"T","summary":"S","sections":[
            {"title":"A","kind":"core","rationale":"r","hunks":[id]}
        ]}}),
    ]);
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude);
        assert_eq!(finished(&job).await, done(&start, &stop));
        let g = load_guide(case.root(), &start, &stop).await.unwrap();
        assert_eq!(g.sections.len(), 1);
        let s = &g.sections[0];
        assert_eq!((s.id.as_str(), s.commits.len(), s.notes.len()), ("s1", 0, 0));
    });
    // Node's `{...s, id, hunks, notes, commits}`: the draft's keys, then the ones it lacked
    let slug = sloppy_core::paths::path_slug(case.root());
    let text = std::fs::read_to_string(case.guides.path().join(slug).join(format!("{start}..{stop}.json"))).unwrap();
    assert!(
        text.contains(&format!(
            "\t\t{{\n\t\t\t\"title\": \"A\",\n\t\t\t\"kind\": \"core\",\n\t\t\t\"rationale\": \"r\",\n\t\t\t\"hunks\": [\n\t\t\t\t\"{id}\"\n\t\t\t],\n\t\t\t\"id\": \"s1\",\n\t\t\t\"notes\": [],\n\t\t\t\"commits\": []\n\t\t}}\n\t]\n}}"
        )),
        "{text}"
    );
    assert!(text.starts_with("{\n\t\"version\": 1,\n\t\"repo\": "));
}

#[test]
fn a1_following_a_range_with_no_job() {
    let case = Case::new();
    let err = follow_guide(case.root(), "aaaa", "bbbb", CancellationToken::new())
        .err()
        .unwrap();
    assert!(matches!(&err, Error::NotFound(m) if m == "No guide is being generated for this range"));
}

#[test]
fn a2_a_running_guide_shows_in_the_range_until_cancelled() {
    let case = Case::new();
    case.stub.hang();
    let (start, stop) = case.range("running", 10);
    run(async {
        let started = generate_guide(case.root(), "HEAD~1", "HEAD", None, None).await.unwrap();
        assert_eq!(
            (started.repo.as_str(), started.start.as_str(), started.stop.as_str()),
            (case.root(), start.as_str(), stop.as_str())
        );
        let range = get_range(case.root(), "HEAD~1", "HEAD").await.unwrap();
        assert!(range.running);
        assert_eq!(
            (range.start.as_str(), range.stop.as_str()),
            (start.as_str(), stop.as_str())
        );
        assert!(!range.has_guide);
        assert_eq!(range.commits.len(), 1);
        // the progress stream joins the job and ends with it
        let progress = follow_guide(case.root(), &start, &stop, CancellationToken::new()).unwrap();
        case.stub.wait_recorded().await;
        cancel_guide(case.root(), &start, &stop);
        let last = progress.collect::<Vec<_>>().await.pop().unwrap();
        assert_eq!(last.error.as_deref(), Some("Cancelled"));
        // the provider comes from the user's prefs here, so either label
        assert!(last.status.unwrap().starts_with("Starting "));
        assert!(!get_range(case.root(), "HEAD~1", "HEAD").await.unwrap().running);
    });
}

#[test]
fn api_errors_are_bad_requests_in_gits_words() {
    let case = Case::new();
    run(async {
        let err = get_range(case.root(), "nope", "HEAD").await.unwrap_err();
        assert!(matches!(err, Error::BadRequest(_)), "{err:?}");
        let err = sloppy_ai::delete_saved_guide(case.root(), "zz", "HEAD")
            .await
            .unwrap_err();
        assert!(
            matches!(&err, Error::BadRequest(m) if m == "Invalid commit: zz"),
            "{err:?}"
        );
    });
}

#[test]
fn pr_generation_uses_the_published_context_api_with_unmerged_dependency_fallback() {
    let case = Case::new();
    case.result();
    let (start, stop) = case.range("pr-context", 10);
    run(async {
        let job = start_guide(case.root(), &start, &stop, Some(7), None, AgentProvider::Claude);
        assert_eq!(finished(&job).await, done(&start, &stop));
    });
    assert!(
        case.stub
            .record()
            .input
            .contains("The change is GitHub pull request #7.")
    );
}

#[test]
fn invalid_pr_numbers_finish_with_an_error_before_spawning() {
    let case = Case::new();
    case.result();
    let (start, stop) = case.range("invalid-pr", 10);
    run(async {
        for number in [0, 10_000_000_000] {
            let job = start_guide(case.root(), &start, &stop, Some(number), None, AgentProvider::Claude);
            assert_eq!(
                finished(&job).await,
                error(&format!("Invalid pull request number: {number}"))
            );
        }
    });
    assert!(!case.stub.recorded());
}

// ---- updating a guide after a push ------------------------------------------------------------------------------

/// The hunk id of each named file in the range.
async fn hunk_ids(case: &Case, start: &str, stop: &str, names: &[&str]) -> Vec<String> {
    let patch = sloppy_git::read_diff(case.root(), start, stop).await.unwrap();
    let files = sloppy_diff::parse_diff(&patch);
    let id = |name: &&str| {
        let path = format!("{name}.txt");
        files.iter().find(|f| f.new_path == path).unwrap().hunks[0].id.clone()
    };
    names.iter().map(id).collect()
}

#[test]
fn an_update_keeps_the_ids_of_the_steps_it_keeps_and_the_marks_key() {
    let case = Case::new();
    let (base, _) = case.range("a", 10);
    let (_, first) = case.range("b", 10);
    run(async {
        let ids = hunk_ids(&case, &base, &first, &["a", "b"]).await;
        case.stub.events(&[
            Case::init(),
            json!({"type":"result","structured_output":{"title":"T","summary":"S","sections":[
                {"title":"A","kind":"core","rationale":"r","hunks":[ids[0]]},
                {"title":"B","kind":"core","rationale":"r","hunks":[ids[1]]}
            ]}}),
        ]);
        let job = start_guide(case.root(), &base, &first, None, None, AgentProvider::Claude);
        assert_eq!(finished(&job).await, done(&base, &first));
        let old = load_guide(case.root(), &base, &first).await.unwrap();

        // the push: b changes, c is new, a is as it was
        case.range("b", 20);
        let (_, second) = case.range("c", 10);
        let now = hunk_ids(&case, &base, &second, &["a", "b", "c"]).await;
        assert_eq!(now[0], ids[0]);
        assert_ne!(now[1], ids[1]);
        // the agent puts the new step first, keeps both old ones, and makes up an id
        case.stub.events(&[
            Case::init(),
            json!({"type":"result","structured_output":{"title":"T2","summary":"S2","sections":[
                {"id":"","title":"C","kind":"core","rationale":"r","commits":[],"hunks":[now[2]],"notes":[]},
                {"id":"s2","title":"B","kind":"core","rationale":"r","commits":[],"hunks":[now[1]],"notes":[]},
                {"id":"s1","title":"A","kind":"core","rationale":"r","commits":[],"hunks":[now[0]],"notes":[]},
                {"id":"s9","title":"D","kind":"chore","rationale":"r","commits":[],"hunks":[],"notes":[]}
            ]}}),
        ]);
        let previous = Some((base.clone(), first.clone()));
        let job = start_guide(case.root(), &base, &second, None, previous, AgentProvider::Claude);
        assert_eq!(finished(&job).await, done(&base, &second));

        let record = case.stub.record();
        assert!(record.input.contains("<previous-guide>"), "{}", record.input);
        assert!(
            record
                .input
                .contains(&format!("in no step yet: {} {}\n", now[1], now[2]))
        );
        assert!(record.input.contains("Steps that lost hunks since then: s2\n"));
        assert!(after(&record.args, "--json-schema").contains(r#""required":["id","title""#));

        let new = load_guide(case.root(), &base, &second).await.unwrap();
        let titled = |g: &sloppy_core::types::Guide| -> Vec<(String, String)> {
            g.sections.iter().map(|s| (s.id.clone(), s.title.clone())).collect()
        };
        let want = [("s3", "C"), ("s2", "B"), ("s1", "A")].map(|(i, t)| (i.to_string(), t.to_string()));
        assert_eq!(titled(&new), want);
        assert_eq!((new.version, new.review_key.clone()), (2, Some(old.marks_key())));
        assert_eq!(new.marks_key(), old.marks_key());
        // read again, the ids stay as stored
        let patch = sloppy_git::read_diff(case.root(), &base, &second).await.unwrap();
        let prepared = sloppy_ai::prepare_guide(new, &sloppy_diff::parse_diff(&patch));
        assert_eq!((titled(&prepared), prepared.changed), (want.to_vec(), 0));
    });
}

// ---- 9.4 re-homed job cases -------------------------------------------------------------------------------------

#[test]
fn j8_a_cancel_from_a_listener_ignores_the_result_already_queued() {
    let case = Case::new();
    let file = Path::new(case.root()).join("src/cart.ts");
    case.stub.events(&[
        Case::init(),
        json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":file}}]}}),
        json!({"type":"result","structured_output":{"title":"Must not be saved","summary":"S","sections":[]}}),
    ]);
    let (start, stop) = case.range("queued", 10);
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude);
        let (root, a, b) = (case.root().to_string(), start.clone(), stop.clone());
        job.listen(Arc::new(move |e| {
            if matches!(e, GuideEvent::Tool { .. }) {
                cancel_job(&root, &a, &b);
            }
        }));
        assert_eq!(finished(&job).await, error("Cancelled"));
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(load_guide(case.root(), &start, &stop).await, None);
        assert!(!job.events().contains(&status("Writing the guide")));
    });
}

#[test]
fn j9_a_finished_range_starts_again_as_a_new_job() {
    let case = Case::new();
    case.result();
    let (start, stop) = case.range("again", 10);
    run(async {
        let first = start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude);
        assert!(Arc::ptr_eq(
            &first,
            &start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude)
        ));
        finished(&first).await;
        std::fs::remove_file(case.stub.dir().join("recorded")).unwrap();
        let second = start_guide(case.root(), &start, &stop, None, None, AgentProvider::Claude);
        assert!(!Arc::ptr_eq(&first, &second));
        assert!(Arc::ptr_eq(&get_job(case.root(), &start, &stop).unwrap(), &second));
        assert_eq!(finished(&second).await, done(&start, &stop));
        assert!(case.stub.recorded(), "the stub ran a second time");
    });
}

#[test]
fn j10_the_guide_runs_read_only_with_the_guide_model() {
    let mut case = Case::new();
    case.set("GUIDE_MODEL", Some("guide-model"));
    case.result();
    let (start, stop) = case.range("argv", 10);
    run(async {
        finished(&start_guide(
            case.root(),
            &start,
            &stop,
            None,
            None,
            AgentProvider::Claude,
        ))
        .await;
    });
    let record = case.stub.record();
    assert_eq!(after(&record.args, "--allowedTools"), "Read,Grep,Glob");
    assert_eq!(
        after(&record.args, "--disallowedTools"),
        "Bash,Edit,Write,NotebookEdit,WebFetch,WebSearch"
    );
    assert_eq!(after(&record.args, "--model"), "guide-model");
    assert_eq!(after(&record.args, "--json-schema"), GUIDE_SCHEMA);
    assert_eq!(after(&record.args, "--add-dir"), case.root());
    assert_eq!(record.cwd, Path::new(case.root()));
    assert!(
        !record
            .args
            .iter()
            .any(|a| a == "--append-system-prompt" || a == "--resume")
    );
}

#[test]
fn j11_the_prompt_holds_the_commits_and_every_hunk_id() {
    let case = Case::new();
    case.result();
    std::fs::write(Path::new(case.root()).join("b.txt"), "b\n").unwrap();
    let (start, stop) = case.range("prompt", 10);
    let ids: Vec<String> = run(async {
        finished(&start_guide(
            case.root(),
            &start,
            &stop,
            None,
            None,
            AgentProvider::Claude,
        ))
        .await;
        let patch = sloppy_git::read_diff(case.root(), &start, &stop).await.unwrap();
        sloppy_diff::parse_diff(&patch)
            .iter()
            .flat_map(|f| f.hunks.iter().map(|h| h.id.clone()))
            .collect()
    });
    let input = case.stub.record().input;
    assert!(input.contains("<commits>") && input.contains("<diff>"));
    assert!(input.contains("\nprompt\n"), "the commit subject is in the log");
    assert_eq!(ids.len(), 2);
    for id in ids {
        assert!(input.contains(&format!("[{id}] @@")), "{id}");
    }
    assert!(input.ends_with("Don't modify anything."));
}

// ---- 9.6 provider-generation.test.ts ----------------------------------------------------------------------------

fn codex(case: &mut Case) {
    case.set("AI_PROVIDER", Some("codex"));
    case.set("CODEX_MODEL", Some("codex-test-model"));
    case.set("GUIDE_MODEL", Some("claude-only-model"));
}

fn codex_answer(case: &Case) {
    let draft = json!({"title":"Codex review guide","summary":"What changed.","sections":[]}).to_string();
    case.stub.events(&[
        json!({"type":"thread.started","thread_id":"codex-test-session"}),
        json!({"type":"item.completed","item":{"id":"answer","type":"agent_message","text":draft}}),
        json!({"type":"turn.completed","usage":{"input_tokens":12,"cached_input_tokens":4,"output_tokens":8}}),
    ]);
}

#[test]
fn x1_a_codex_guide_is_saved_with_the_codex_model_and_provider() {
    let mut case = Case::new();
    codex(&mut case);
    codex_answer(&case);
    let (start, stop) = case.range("guide", 10);
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, default_provider().unwrap());
        assert_eq!(finished(&job).await, done(&start, &stop));
        assert!(
            job.events()
                .contains(&status("Codex is reviewing the change (codex-test-model)"))
        );
        let g = load_guide(case.root(), &start, &stop).await.unwrap();
        assert_eq!(g.title, "Codex review guide");
        assert_eq!(g.provider, Some(AgentProvider::Codex));
        assert_eq!(g.model, "codex-test-model");
        assert_eq!(g.sections[0].title, "Other changes");
    });
    let record = case.stub.record();
    assert!(record.args.iter().any(|a| a == "--output-schema"));
    assert!(!record.args.iter().any(|a| a == "claude-only-model"));
    assert_eq!(record.schema.as_deref(), Some(GUIDE_SCHEMA));
}

#[test]
fn x2_a_codex_failure_saves_nothing() {
    let mut case = Case::new();
    codex(&mut case);
    case.stub.events(&[
        json!({"type":"thread.started","thread_id":"codex-test-session"}),
        json!({"type":"turn.failed","error":{"message":"Codex test failure"}}),
    ]);
    let (start, stop) = case.range("failure", 10);
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, default_provider().unwrap());
        assert_eq!(finished(&job).await, error("Codex test failure"));
        assert_eq!(load_guide(case.root(), &start, &stop).await, None);
    });
}

#[test]
fn x3_a_codex_guide_cancelled_at_once_saves_nothing() {
    let mut case = Case::new();
    codex(&mut case);
    codex_answer(&case);
    let (start, stop) = case.range("cancel", 10);
    run(async {
        let job = start_guide(case.root(), &start, &stop, None, None, default_provider().unwrap());
        cancel_job(case.root(), &start, &stop);
        assert_eq!(finished(&job).await, error("Cancelled"));
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(load_guide(case.root(), &start, &stop).await, None);
    });
}
