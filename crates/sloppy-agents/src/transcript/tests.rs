use serde_json::{Value, json};

use super::*;

fn lines(rows: &[Value]) -> String {
    rows.iter().map(Value::to_string).collect::<Vec<_>>().join("\n")
}

fn msg(kind: Kind, content: Value, parent: Option<&str>) -> TranscriptMessage {
    TranscriptMessage {
        kind,
        uuid: String::new(),
        session_id: String::new(),
        message: json!({ "content": content }),
        parent_tool_use_id: parent.map(str::to_string),
    }
}

fn ty(item: &Item) -> &'static str {
    match item {
        Item::User { .. } => "user",
        Item::Thinking { .. } => "thinking",
        Item::Text { .. } => "text",
        Item::Tool { .. } => "tool",
        Item::Approval { .. } => "approval",
        Item::Turn { .. } => "turn",
        Item::Notice { .. } => "notice",
    }
}

// 80 §9.6 slug (NEW; checked against the SDK 0.3.318 `ju`/`yb` in Node)
#[test]
fn slug_replaces_and_hashes_long_paths() {
    assert_eq!(slug("/Users/x/my repo"), "-Users-x-my-repo");
    let long = format!("/{}", "a".repeat(299));
    let s = slug(&long);
    assert_eq!(s.len(), 207);
    assert_eq!(&s[..200], &format!("-{}", "a".repeat(199)));
    assert_eq!(&s[200..], "-lvx5pu");
    // UTF-16 units: é is one unit, so one dash
    let accents = format!("/tmp/{}", "é/x".repeat(100));
    assert_eq!(&slug(&accents)[195..], "-x--x-1gi7h5");
}

// 80 §9.1 from_transcript
#[test]
fn from_transcript_keeps_what_the_terminal_shows() {
    let messages = [
        msg(Kind::User, json!("<command-name>/clear</command-name>"), None),
        msg(Kind::User, json!("fix the bug"), None),
        msg(Kind::Assistant, json!([{"type": "thinking", "thinking": "hmm"}]), None),
        msg(
            Kind::Assistant,
            json!([{"type": "tool_use", "id": "t1", "name": "Read", "input": {"file_path": "/w/a.ts"}}]),
            None,
        ),
        msg(
            Kind::User,
            json!([{"type": "tool_result", "tool_use_id": "t1", "content": "code", "is_error": false}]),
            None,
        ),
        msg(
            Kind::Assistant,
            json!([{"type": "text", "text": "subagent says hi"}]),
            Some("t1"),
        ),
        msg(Kind::Assistant, json!([{"type": "text", "text": "Fixed."}]), None),
    ];
    let items = from_transcript(&messages, "/w");
    assert_eq!(
        items.iter().map(ty).collect::<Vec<_>>(),
        ["user", "thinking", "tool", "text"]
    );
    let Item::Tool {
        name,
        title,
        output,
        failed,
        ..
    } = &items[2]
    else {
        panic!()
    };
    assert_eq!(
        (name.as_str(), title.as_str(), output.as_deref(), *failed),
        ("Read", "a.ts", Some("code"), Some(false))
    );
    assert_eq!(
        items[3],
        Item::Text {
            text: "Fixed.".into(),
            refs: None
        }
    );
}

// 80 §9.1 stitch
#[test]
fn stitch_follows_the_branch_across_compactions() {
    let row = |uuid: &str, parent: Option<&str>, extra: Value| {
        let mut r = json!({"type": "user", "uuid": uuid, "parentUuid": parent, "message": {"content": uuid}});
        for (k, v) in extra.as_object().unwrap() {
            r[k] = v.clone();
        }
        r
    };
    let text = lines(&[
        row("a", None, json!({})),
        row("b", Some("a"), json!({})),
        row("rewound", Some("a"), json!({})),
        row("side", Some("b"), json!({"isSidechain": true})),
        json!({"type": "system", "subtype": "compact_boundary", "uuid": "c", "parentUuid": null, "logicalParentUuid": "b"}),
        row("summary", Some("c"), json!({"isCompactSummary": true})),
        row("meta", Some("summary"), json!({"isMeta": true})),
        row("e", Some("meta"), json!({})),
        row("report", Some("e"), json!({"origin": {"kind": "peer"}})),
        row(
            "notice",
            Some("report"),
            json!({"origin": {"kind": "task-notification"}}),
        ),
        json!({"type": "user", "uuid": "result", "parentUuid": "notice", "origin": {"kind": "peer"},
               "message": {"content": [{"type": "tool_result", "tool_use_id": "t"}]}}),
        row("typed", Some("result"), json!({"origin": {"kind": "human"}})),
    ]) + "\n{\"half a line";
    let got: Vec<_> = stitch(&text, false)
        .into_iter()
        .map(|m| {
            if m.kind == Kind::System {
                "compacted".into()
            } else {
                m.uuid
            }
        })
        .collect();
    assert_eq!(got, ["a", "b", "compacted", "e", "result", "typed"]);
}

// 80 §9.1 subagent transcript
#[test]
fn subagent_transcript_is_its_own_conversation() {
    let text = lines(&[
        json!({"type": "user", "uuid": "1", "parentUuid": null, "isSidechain": true,
               "message": {"role": "user", "content": "Find the auth code"}}),
        json!({"type": "assistant", "uuid": "2", "parentUuid": "1", "isSidechain": true,
               "message": {"role": "assistant", "content": [{"type": "tool_use", "id": "t", "name": "Grep", "input": {"pattern": "auth"}}]}}),
        json!({"type": "user", "uuid": "3", "parentUuid": "2", "isSidechain": true,
               "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t", "content": "src/auth.ts"}]}}),
        json!({"type": "assistant", "uuid": "4", "parentUuid": "3", "isSidechain": true,
               "message": {"role": "assistant", "content": [{"type": "text", "text": "It is in src/auth.ts"}]}}),
    ]);
    assert_eq!(stitch(&text, false), []);
    let shown: Vec<_> = from_transcript(&stitch(&text, true), "/w")
        .iter()
        .map(|i| match i {
            Item::User { text, .. } | Item::Text { text, .. } => (ty(i), text.clone()),
            Item::Tool { output, .. } => (ty(i), output.clone().unwrap_or_default()),
            _ => (ty(i), String::new()),
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("user", "Find the auth code".to_string()),
            ("tool", "src/auth.ts".to_string()),
            ("text", "It is in src/auth.ts".to_string())
        ]
    );
}
#[test]
fn info_fields_from_the_ends() {
    let head = [
        json!({"type": "user", "parentUuid": null, "cwd": "/w", "gitBranch": "main", "timestamp": "2025-06-01T12:00:00.250Z",
               "message": {"content": "<command-name>/init</command-name>"}}),
        json!({"type": "user", "isMeta": true, "message": {"content": "meta"}}),
        json!({"type": "user", "message": {"content": [{"type": "text", "text": "  fix\nthe \"bug\"  "}]}}),
        json!({"type": "ai-title", "aiTitle": "Bug fix"}),
        json!({"type": "tag", "tag": "wip"}),
    ];
    let text = lines(&head);
    let ends = Ends {
        head: text.clone(),
        tail: text,
        mtime: 7,
        size: 9,
    };
    let i = info("s", &ends).unwrap();
    assert_eq!(i.custom_title.as_deref(), Some("Bug fix"));
    assert_eq!(i.summary, "Bug fix");
    assert_eq!(i.first_prompt.as_deref(), Some("fix the \"bug\""));
    assert_eq!(
        (i.cwd.as_deref(), i.git_branch.as_deref(), i.tag.as_deref()),
        (Some("/w"), Some("main"), Some("wip"))
    );
    assert_eq!(i.created_at, Some(1_748_779_200_250));
    assert_eq!((i.last_modified, i.file_size), (7, 9));

    let only = |rows: &[Value]| {
        let t = lines(rows);
        first_prompt(&t)
    };
    assert_eq!(
        only(&[json!({"type": "user", "message": {"content": "<command-name>/init</command-name>"}})]),
        "/init"
    );
    assert_eq!(
        only(&[json!({"type": "user", "message": {"content": "<bash-input> ls </bash-input>"}})]),
        "! ls"
    );
    assert_eq!(
        only(&[json!({"type": "user", "message": {"content": "<system-reminder>x"}})]),
        ""
    );
    assert_eq!(
        only(&[json!({"type": "user", "message": {"content": "é".repeat(201)}})]),
        format!("{}…", "é".repeat(200))
    );
    let side = lines(&[json!({"type": "user", "isSidechain": true, "message": {"content": "x"}})]);
    assert_eq!(
        info(
            "s",
            &Ends {
                head: side.clone(),
                tail: side,
                mtime: 0,
                size: 1
            }
        ),
        None
    );
    assert_eq!(date_parse("1970-01-01T00:00:01Z"), Some(1000));
    assert_eq!(last(r#"{"k":"a"} {"k": "b\n"} {"k":"c"#, "k").as_deref(), Some("b\n"));
    assert_eq!(first(r#"{"k": "a"} {"k":"b"}"#, "k").as_deref(), Some("b"));
}

/// A temp `CLAUDE_CONFIG_DIR` with a repo dir beside it; removed on drop.
struct Fixture {
    root: PathBuf,
    repo: String,
    _env: sloppy_core::env::EnvGuard,
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl Fixture {
    fn new() -> Self {
        let lock = sloppy_core::env::test_lock();
        let root = std::env::temp_dir().join(format!("sloppy-d8-wp2-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("repo")).unwrap();
        let root = std::fs::canonicalize(root).unwrap();
        let env = sloppy_core::env::override_var("CLAUDE_CONFIG_DIR", root.join("config").to_str());
        let repo = root.join("repo").to_str().unwrap().to_string();
        Fixture {
            root,
            repo,
            _env: env,
            _lock: lock,
        }
    }

    fn write(&self, rel: &str, rows: &[Value], mtime_s: u64) -> PathBuf {
        let path = self.root.join("config/projects").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, lines(rows)).unwrap();
        let f = std::fs::File::options().write(true).open(&path).unwrap();
        f.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(mtime_s))
            .unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

const A: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const B: &str = "bbbbbbbb-0000-4000-8000-000000000002";
const C: &str = "cccccccc-0000-4000-8000-000000000003";
const D: &str = "dddddddd-0000-4000-8000-000000000004";

fn said(text: &str) -> Value {
    json!({"type": "user", "uuid": text, "parentUuid": null, "message": {"content": text}})
}

#[tokio::test]
async fn sessions_on_disk() {
    let fx = Fixture::new();
    let project = slug(&fx.repo);
    let a = fx.write(&format!("{project}/{A}.jsonl"), &[said("first")], 100);
    fx.write(
        &format!("{project}/{B}.jsonl"),
        &[json!({"type": "user", "entrypoint": "sdk-ts", "message": {"content": "sdk"}})],
        300,
    );
    fx.write(
        &format!("{project}/{C}.jsonl"),
        &[said("old"), json!({"type": "continued-in", "continuedInSessionId": D})],
        400,
    );
    fx.write(&format!("{project}/{D}.jsonl"), &[said("newer")], 200);
    fx.write(&format!("{project}/not-a-uuid.jsonl"), &[said("x")], 500);
    const E: &str = "eeeeeeee-0000-4000-8000-000000000005";
    let elsewhere = fx.write(&format!("-other/{E}.jsonl"), &[said("moved")], 50);

    let listed: Vec<_> = list_claude_sessions(&fx.repo)
        .await
        .into_iter()
        .map(|i| (i.session_id, i.summary))
        .collect();
    assert_eq!(
        listed,
        [
            (D.to_string(), "newer".to_string()),
            (A.to_string(), "first".to_string())
        ]
    );

    assert_eq!(transcript_file(A, &fx.repo).await, Some(a.clone()));
    assert_eq!(transcript_file(E, &fx.repo).await, Some(elsewhere));
    assert_eq!(
        transcript_file("ffffffff-0000-4000-8000-000000000006", &fx.repo).await,
        None
    );
    assert_eq!(
        session_info(A, &fx.repo).await.map(|i| (i.summary, i.last_modified)),
        Some(("first".into(), 100_000))
    );
    assert_eq!(session_info("nope", &fx.repo).await, None);
    let items = transcript(A, &fx.repo).await;
    assert!(matches!(&items[..], [Item::User { text, .. }] if text == "first"));
    assert_eq!(transcript("ffffffff-0000-4000-8000-000000000006", &fx.repo).await, []);

    let dir = subagents_dir(&a);
    assert_eq!(dir, a.with_file_name(A).join("subagents"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("agent-x.meta.json"), r#"{"toolUseId":"t9"}"#).unwrap();
    std::fs::write(
        dir.join("agent-x.jsonl"),
        lines(&[json!({"type": "user", "uuid": "1", "isSidechain": true, "message": {"content": "go"}})]),
    )
    .unwrap();
    let file = subagent_file(&dir, "t9").await.unwrap();
    assert_eq!(file, dir.join("agent-x.jsonl"));
    assert_eq!(subagent_file(&dir, "t8").await, None);
    assert!(matches!(&subagent_items(&file, &fx.repo).await[..], [Item::User { text, .. }] if text == "go"));
}

// an image pasted in the terminal shows over its message, kept as a file; one alone is a message too
#[test]
fn a_pasted_image_is_kept_with_its_message() {
    sloppy_core::init_for_tests();
    let image = json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "cG5n"}});
    let messages = [
        msg(Kind::User, json!([image.clone(), {"type": "text", "text": "[Image #1] what's this"}]), None),
        msg(Kind::User, json!([image]), None),
    ];
    let items = from_transcript(&messages, "/w");
    let shown: Vec<(&str, &[String])> = items
        .iter()
        .map(|i| match i {
            Item::User { text, images, .. } => (text.as_str(), images.as_slice()),
            _ => panic!("{i:?}"),
        })
        .collect();
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[0].0, "[Image #1] what's this");
    assert_eq!(shown[1].0, "");
    assert_eq!(shown[0].1, shown[1].1, "one file for the same image");
    assert_eq!(std::fs::read(&shown[0].1[0]).unwrap(), b"png");
}
