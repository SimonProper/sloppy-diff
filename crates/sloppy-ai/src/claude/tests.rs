use serde_json::json;

use super::*;

const ROOT: &str = "/tmp/D/reviewed-project";

fn parse(lines: &[&str]) -> Vec<AgentEvent> {
    let mut p = ClaudeParser::new(ROOT.into());
    lines.iter().flat_map(|l| p.line(l)).collect()
}

fn result(text: Option<&str>, context_tokens: Option<u64>, error: Option<&str>) -> AgentEvent {
    AgentEvent::Result {
        text: text.map(Into::into),
        structured: None,
        session_id: None,
        session_cost: None,
        turn_cost: None,
        thinking_tokens: None,
        context_tokens,
        error: error.map(Into::into),
    }
}

#[test]
fn l3_error_without_text_names_the_subtype() {
    assert_eq!(
        parse(&[r#"{"type":"result","is_error":true,"subtype":"error_max_turns"}"#]),
        vec![result(None, None, Some("Claude stopped (error_max_turns)"))]
    );
}

#[test]
fn l4_describe_tool() {
    assert_eq!(
        describe_tool("Grep", &json!({"pattern":"foo"}), ROOT),
        "Searching for foo"
    );
    assert_eq!(
        describe_tool("Glob", &json!({"pattern":"*.ts"}), ROOT),
        "Looking for *.ts"
    );
    assert_eq!(describe_tool("Read", &json!({"file_path": ROOT}), ROOT), "Reading .");
    assert_eq!(describe_tool("Task", &json!({}), ROOT), "Task");
}

#[test]
fn l5_non_objects_and_unknown_lines_yield_nothing() {
    assert_eq!(
        parse(&[
            "null",
            "42",
            "not json",
            r#"{"type":"user"}"#,
            r#"{"type":"system","subtype":"hook_response"}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"{"}}}"#,
        ]),
        vec![]
    );
}

#[test]
fn l6_empty_assistant_content_is_still_yielded() {
    assert_eq!(
        parse(&[
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":""},{"type":"redacted_thinking"}]}}"#
        ]),
        vec![AgentEvent::Content {
            blocks: vec![],
            context_tokens: None
        }]
    );
}

#[test]
fn l7_describe_tool_edges() {
    let outside = format!("{ROOT}/../other/x.ts");
    assert_eq!(
        describe_tool("Read", &json!({"file_path": outside}), ROOT),
        "Reading ../other/x.ts"
    );
    assert_eq!(describe_tool("Read", &json!({}), ROOT), "Reading ");
    assert_eq!(describe_tool("Grep", &json!({}), ROOT), "Searching for undefined");
    // relative paths resolve against the process cwd, as Node's path.relative does
    let cwd = std::env::current_dir().unwrap();
    assert_eq!(
        describe_tool("Read", &json!({"file_path": "src/a.ts"}), cwd.to_str().unwrap()),
        "Reading src/a.ts"
    );
}

#[test]
fn l9_non_string_result_and_partial_usage() {
    assert_eq!(
        parse(&[r#"{"type":"result","is_error":false,"result":42,"usage":{"input_tokens":5}}"#]),
        vec![result(None, Some(5), None)]
    );
}

#[test]
fn tool_blocks_use_describe_tool() {
    let line = json!({"type":"assistant","message":{"content":[
        {"type":"tool_use","name":"Grep","input":{"pattern":"x"}},
        {"type":"thinking","thinking":""}
    ]}})
    .to_string();
    assert_eq!(
        parse(&[&line]),
        vec![AgentEvent::Content {
            blocks: vec![ContentBlock {
                kind: BlockKind::Tool,
                text: "Searching for x".into()
            }],
            context_tokens: None
        }]
    );
}

#[test]
fn truthy_non_string_error_results_are_stringified() {
    assert_eq!(
        parse(&[r#"{"type":"result","is_error":1,"result":7}"#]),
        vec![result(None, None, Some("7"))]
    );
}

#[test]
fn empty_deltas_and_other_stream_events_are_dropped() {
    assert_eq!(
        parse(&[
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":""}}}"#,
            r#"{"type":"stream_event","event":{"type":"message_start"}}"#,
            r#"{"type":"system","subtype":"thinking_tokens"}"#,
        ]),
        vec![AgentEvent::ThinkingTokens { tokens: 0 }]
    );
}

// images: the question goes as one stream-json message, the images first
#[test]
fn a_question_with_images_goes_as_stream_json() {
    let mut o = AgentOptions {
        provider: sloppy_core::types::AgentProvider::Claude,
        cwd: "/c".into(),
        root: "/r".into(),
        dirs: vec![],
        input: "what's this?".into(),
        images: Vec::new(),
        system: None,
        model: None,
        effort: None,
        resume: None,
        schema: None,
        thinking: false,
        user_settings: false,
        cancel: tokio_util::sync::CancellationToken::new(),
        on_spawn_error: Box::new(|_| {}),
    };
    assert!(!args(&o).contains(&"--input-format".to_string()));
    assert_eq!(stdin_of(&o), "what's this?");
    o.images = vec!["/nowhere/gone.png".into()];
    let a = args(&o);
    assert_eq!(a[a.len() - 2..], ["--input-format", "stream-json"]);
    let line: serde_json::Value = serde_json::from_str(stdin_of(&o).trim_end()).unwrap();
    assert_eq!(line["type"], "user");
    assert_eq!(line["message"]["content"], json!([{"type": "text", "text": "what's this?"}]), "a gone file left out");
}
