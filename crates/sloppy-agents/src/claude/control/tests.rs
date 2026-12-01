use super::*;

#[test]
fn request_ids_are_13_base36_chars() {
    let id = request_id();
    assert_eq!(id.len(), 13);
    assert!(id.chars().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase()), "{id}");
    assert_ne!(id, request_id());
}

#[test]
fn outgoing_lines() {
    assert_eq!(
        control_request("abc", initialize(&Kind::Models)),
        r#"{"request_id":"abc","type":"control_request","request":{"subtype":"initialize"}}"#
    );
    let session = Kind::Session {
        mode: sloppy_core::types::Mode::Auto,
        model: None,
        effort: None,
        resume: None,
        fork: false,
    };
    assert_eq!(
        control_request("abc", initialize(&session)),
        json!({"request_id": "abc", "type": "control_request", "request": {
            "subtype": "initialize",
            "appendSystemPrompt": sloppy_chat::skills_prompt(None, &sloppy_chat::SKILLS),
            "agentProgressSummaries": true
        }})
        .to_string()
    );
    assert!(
        initialize(&session)["appendSystemPrompt"]
            .as_str()
            .unwrap()
            .starts_with("Code references render")
    );
    assert_eq!(
        user_message("u1", "hi \"you\"", &[]),
        r#"{"type":"user","uuid":"u1","message":{"role":"user","content":"hi \"you\""},"parent_tool_use_id":null,"origin":{"kind":"human"}}"#
    );
}

#[test]
fn a_message_with_images() {
    let gone = "/nowhere/gone.png".to_string();
    let line = user_message("u1", "look", &[gone]);
    let v: Value = serde_json::from_str(&line).unwrap();
    // blocks, the one that's gone left out (`sloppy_ai::images::content`)
    assert_eq!(v["message"]["content"], json!([{"type": "text", "text": "look"}]));
}

#[test]
fn permission_results() {
    let input = json!({"command": "ls"});
    let suggestions = Some(json!([{"type": "addRules"}]));
    assert_eq!(
        permission_response("r", Decision::Allow, input.clone(), suggestions.clone(), Some("t")),
        r#"{"type":"control_response","response":{"subtype":"success","request_id":"r","response":{"behavior":"allow","updatedInput":{"command":"ls"},"toolUseID":"t"}}}"#
    );
    assert_eq!(
        permission_response("r", Decision::Always, input.clone(), None, None),
        r#"{"type":"control_response","response":{"subtype":"success","request_id":"r","response":{"behavior":"allow","updatedInput":{"command":"ls"}}}}"#
    );
    assert_eq!(
        permission_response("r", Decision::Deny, input, suggestions, Some("t")),
        r#"{"type":"control_response","response":{"subtype":"success","request_id":"r","response":{"behavior":"deny","message":"The user said no.","toolUseID":"t"}}}"#
    );
    assert_eq!(
        unsupported("r", "mcp_message"),
        r#"{"type":"control_response","response":{"subtype":"error","request_id":"r","error":"Unsupported control request subtype: mcp_message"}}"#
    );
}

#[test]
fn parsing_stdout_lines() {
    assert_eq!(parse("not json"), None);
    assert_eq!(parse("[1]"), None);
    assert_eq!(
        parse(r#"{"type":"control_response","response":5}"#),
        Some(Incoming::Response {
            id: "".into(),
            result: Ok(Value::Null)
        })
    );
    assert_eq!(parse(r#"{"type":"keep_alive"}"#), Some(Incoming::Ignored));
    assert_eq!(parse(r#"{"type":"transcript_mirror","x":1}"#), Some(Incoming::Ignored));
    assert_eq!(
        parse(r#"{"type":"control_cancel_request","request_id":"r"}"#),
        Some(Incoming::Cancel("r".into()))
    );
    assert_eq!(
        parse(r#"{"type":"control_response","response":{"subtype":"success","request_id":"a","response":{"x":1}}}"#),
        Some(Incoming::Response {
            id: "a".into(),
            result: Ok(json!({"x": 1}))
        })
    );
    assert_eq!(
        parse(r#"{"type":"control_response","response":{"subtype":"success","request_id":"a"}}"#),
        Some(Incoming::Response {
            id: "a".into(),
            result: Ok(Value::Null)
        })
    );
    assert_eq!(
        parse(r#"{"type":"control_response","response":{"subtype":"error","request_id":"a","error":"nope"}}"#),
        Some(Incoming::Response {
            id: "a".into(),
            result: Err("nope".into())
        })
    );
    assert_eq!(
        parse(
            r#"{"type":"control_request","request_id":"r","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"ls"},"permission_suggestions":[1],"tool_use_id":"t"}}"#
        ),
        Some(Incoming::CanUseTool {
            id: "r".into(),
            tool_name: "Bash".into(),
            input: json!({"command": "ls"}),
            suggestions: Some(json!([1])),
            tool_use_id: Some("t".into()),
        })
    );
    assert_eq!(
        parse(
            r#"{"type":"control_request","request_id":"r","request":{"subtype":"can_use_tool","tool_name":"X","permission_suggestions":null}}"#
        ),
        Some(Incoming::CanUseTool {
            id: "r".into(),
            tool_name: "X".into(),
            input: json!({}),
            suggestions: None,
            tool_use_id: None,
        })
    );
    assert_eq!(
        parse(r#"{"type":"control_request","request_id":"r","request":{"subtype":"hook_callback"}}"#),
        Some(Incoming::Unsupported {
            id: "r".into(),
            subtype: "hook_callback".into()
        })
    );
    let init = r#"{"type":"system","subtype":"init","session_id":"s"}"#;
    assert_eq!(
        parse(init),
        Some(Incoming::Message(serde_json::from_str(init).unwrap()))
    );
}

#[test]
fn init_response_is_lenient() {
    let r: InitResponse = serde_json::from_value(json!({"models": [
        {"value": "default", "displayName": "Default", "description": "Opus · Best", "supportsEffort": true,
         "supportedEffortLevels": ["low", "high"]},
        {"value": "haiku"}
    ], "commands": [{"name": "compact", "description": "Summarise", "argumentHint": "<how>", "builtin": true}, {"name": "x"}]}))
    .unwrap();
    assert_eq!(r.commands[0].argument_hint, "<how>");
    assert_eq!(r.commands[1].description, "");
    assert!(r.commands[0].builtin && !r.commands[1].builtin);
    assert_eq!(
        r.models[0].supported_effort_levels.as_deref(),
        Some(&["low".into(), "high".into()][..])
    );
    assert_eq!(r.models[1].display_name, "");
    assert!(!r.models[1].supports_effort);
    assert_eq!(
        serde_json::from_value::<InitResponse>(json!({})).unwrap(),
        InitResponse::default()
    );
}
