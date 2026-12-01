//! owner: D4-WP2 — 40 §9.1 C1/C14 through the public `run_agent` (env `CODEX_BIN`, the run_agent wiring).
//! All C1–C20 goldens run in `src/codex.rs` against `codex::run` and `CodexParser`.

mod support;

use futures::StreamExt;
use serde_json::json;
use sloppy_ai::{AgentEvent, AgentOptions, run_agent};
use sloppy_core::env::{override_var, test_lock};
use sloppy_core::types::AgentProvider;
use support::Stub;
use tokio_util::sync::CancellationToken;

fn opts(d: &std::path::Path, cancel: CancellationToken) -> AgentOptions {
    AgentOptions {
        provider: AgentProvider::Codex,
        cwd: d.into(),
        root: d.join("reviewed-project"),
        dirs: vec![],
        input: "Explain the change.".into(),
        images: Vec::new(),
        system: None,
        model: None,
        effort: None,
        resume: None,
        schema: None,
        thinking: false,
        user_settings: false,
        cancel,
        on_spawn_error: Box::new(|_| {}),
    }
}

#[test]
fn codex_runs_through_run_agent() {
    let stub = Stub::new();
    stub.events(&[
        json!({"type":"thread.started","thread_id":"codex-session"}),
        json!({"type":"item.completed","item":{"id":"answer","type":"agent_message","text":"The answer."}}),
        json!({"type":"turn.completed","usage":{"input_tokens":100,"cached_input_tokens":80,"output_tokens":20}}),
    ]);
    let _lock = test_lock();
    let _bin = override_var("CODEX_BIN", Some(stub.bin.to_str().unwrap()));
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        // C14: cancelled before the call → Err, nothing spawned
        let cancel = CancellationToken::new();
        cancel.cancel();
        let err = run_agent(opts(stub.dir(), cancel)).await.err().expect("cancelled");
        assert_eq!(err.to_string(), "Generation cancelled");
        assert!(!stub.recorded());

        let run = run_agent(opts(stub.dir(), CancellationToken::new())).await.unwrap();
        let events: Vec<AgentEvent> = run.events.collect().await;
        assert_eq!(run.exited.wait().await, Some(0));
        assert_eq!(stub.record().args[..3], ["--no-daemon", "exec", "--json"]);
        assert!(!stub.record().cwd.exists());
        assert!(matches!(
            events.last(),
            Some(AgentEvent::Result { text: Some(t), context_tokens: Some(120), error: None, .. }) if t == "The answer."
        ));
    });
}
