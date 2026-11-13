//! owner: C-WP3 — 02 §12 serde round-trips (A): old-app files load, re-serialise and load again.

use serde::Serialize;
use serde::de::DeserializeOwned;
use sloppy_core::json::to_json_tabs;
use sloppy_core::types::*;

fn round_trip<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(text: &str) -> (T, String) {
    let first: T = serde_json::from_str(text).unwrap();
    let written = to_json_tabs(&first).unwrap();
    let second: T = serde_json::from_str(&written).unwrap();
    assert_eq!(first, second);
    (first, written)
}

/// A guide as the old app wrote it, plus the rendered HTML an older version saved.
const GUIDE_WITH_HTML: &str = r#"{
	"version": 1,
	"repo": "/r",
	"start": "abcd",
	"stop": "ef01",
	"createdAt": "2026-01-01T00:00:00.000Z",
	"model": "opus",
	"title": "T",
	"summary": "S",
	"summaryHtml": "<p>S</p>",
	"sections": [
		{
			"id": "s1",
			"title": "One",
			"kind": "core",
			"rationale": "why",
			"commits": ["abc1234"],
			"hunks": ["h0e3coh5"],
			"notes": [{"hunk": "h0e3coh5", "text": "look"}],
			"html": "<p>why</p>"
		},
		{"id": "other", "title": "Rest", "kind": "chore", "rationale": "", "hunks": []}
	]
}"#;

#[test]
fn guide_drops_html() {
    let (g, written): (Guide, _) = round_trip(GUIDE_WITH_HTML);
    assert_eq!(g.provider, None);
    assert_eq!(g.sections[1].notes, vec![]);
    assert!(!written.contains("Html") && !written.contains("html"));
    assert!(!written.contains("earlier") && !written.contains("changed"));
}

/// Byte for byte what the old app's `JSON.stringify(guide, null, '\t')` wrote.
const GUIDE: &str = "{\n\t\"version\": 1,\n\t\"repo\": \"/r\",\n\t\"start\": \"abcd\",\n\t\"stop\": \"ef01\",\n\t\"createdAt\": \"2026-01-01T00:00:00.000Z\",\n\t\"model\": \"gpt-5.1\",\n\t\"provider\": \"codex\",\n\t\"title\": \"T\",\n\t\"summary\": \"S\",\n\t\"sections\": [\n\t\t{\n\t\t\t\"id\": \"s1\",\n\t\t\t\"title\": \"One\",\n\t\t\t\"kind\": \"supporting\",\n\t\t\t\"rationale\": \"why\",\n\t\t\t\"commits\": [],\n\t\t\t\"hunks\": [\n\t\t\t\t\"h1\"\n\t\t\t],\n\t\t\t\"notes\": []\n\t\t}\n\t]\n}";

#[test]
fn guide_byte_identical() {
    let (g, written): (Guide, _) = round_trip(GUIDE);
    assert_eq!(g.provider, Some(AgentProvider::Codex));
    assert_eq!(written, GUIDE);
}

/// threads/<scope>.json: an anchor with lines, one without, a message with steps, costs both
/// integral and not (JS writes `4000`, never `4000.0`), and derived fields an old file may hold.
const THREADS: &str = "{\n\t\"version\": 1,\n\t\"threads\": [\n\t\t{\n\t\t\t\"id\": \"0123456789ab\",\n\t\t\t\"anchor\": {\n\t\t\t\t\"hunk\": \"h0e3coh5\",\n\t\t\t\t\"start\": 1,\n\t\t\t\t\"end\": 2,\n\t\t\t\t\"side\": \"new\",\n\t\t\t\t\"path\": \"f.ts\",\n\t\t\t\t\"label\": \"lines 2–4\",\n\t\t\t\t\"code\": \"-b\\n+B\"\n\t\t\t},\n\t\t\t\"messages\": [\n\t\t\t\t{\n\t\t\t\t\t\"role\": \"user\",\n\t\t\t\t\t\"text\": \"why?\",\n\t\t\t\t\t\"context\": [\n\t\t\t\t\t\t{\n\t\t\t\t\t\t\t\"path\": \"g.ts\",\n\t\t\t\t\t\t\t\"label\": \"whole file\",\n\t\t\t\t\t\t\t\"code\": \"\"\n\t\t\t\t\t\t}\n\t\t\t\t\t],\n\t\t\t\t\t\"createdAt\": \"2026-01-01T00:00:00.000Z\"\n\t\t\t\t},\n\t\t\t\t{\n\t\t\t\t\t\"role\": \"assistant\",\n\t\t\t\t\t\"text\": \"because\",\n\t\t\t\t\t\"createdAt\": \"2026-01-01T00:00:05.000Z\",\n\t\t\t\t\t\"steps\": [\n\t\t\t\t\t\t{\n\t\t\t\t\t\t\t\"type\": \"thinking\",\n\t\t\t\t\t\t\t\"text\": \"hm\"\n\t\t\t\t\t\t},\n\t\t\t\t\t\t{\n\t\t\t\t\t\t\t\"type\": \"tool\",\n\t\t\t\t\t\t\t\"text\": \"Reading f.ts\",\n\t\t\t\t\t\t\t\"detail\": \"1 match\"\n\t\t\t\t\t\t},\n\t\t\t\t\t\t{\n\t\t\t\t\t\t\t\"type\": \"text\",\n\t\t\t\t\t\t\t\"text\": \"so\"\n\t\t\t\t\t\t}\n\t\t\t\t\t],\n\t\t\t\t\t\"thinkingTokens\": 12,\n\t\t\t\t\t\"thinkingMs\": 1200,\n\t\t\t\t\t\"cost\": 0.0123,\n\t\t\t\t\t\"durationMs\": 4000,\n\t\t\t\t\t\"model\": \"opus\",\n\t\t\t\t\t\"provider\": \"claude\"\n\t\t\t\t}\n\t\t\t],\n\t\t\t\"createdAt\": \"2026-01-01T00:00:00.000Z\",\n\t\t\t\"sessionId\": \"s\",\n\t\t\t\"sessionCost\": 2,\n\t\t\t\"sessionTokens\": 3000,\n\t\t\t\"effort\": \"high\"\n\t\t},\n\t\t{\n\t\t\t\"id\": \"ba9876543210\",\n\t\t\t\"anchor\": {\n\t\t\t\t\"path\": \"\",\n\t\t\t\t\"label\": \"whole change\",\n\t\t\t\t\"code\": \"\"\n\t\t\t},\n\t\t\t\"messages\": [],\n\t\t\t\"createdAt\": \"2026-01-01T00:00:00.000Z\",\n\t\t\t\"sessionCost\": 0.5\n\t\t}\n\t]\n}";

#[test]
fn threads_byte_identical() {
    let (f, written): (ThreadsFile, _) = round_trip(THREADS);
    assert_eq!(written, THREADS);
    let t = &f.threads[0];
    assert_eq!(lines_of(&t.anchor).unwrap().end, 2);
    assert_eq!(lines_of(&f.threads[1].anchor), None);
    assert_eq!(t.messages[1].steps.as_ref().unwrap().len(), 3);
    assert_eq!(t.messages[1].duration_ms, Some(4000.0));
}

#[test]
fn threads_ignore_derived_and_html() {
    let old = r#"{"version":1,"threads":[{"id":"0123456789ab","anchor":{"path":"","label":"whole change","code":""},
        "messages":[{"role":"assistant","text":"x","createdAt":"t","html":"<p>x</p>"}],"createdAt":"t","outdated":true}]}"#;
    // `outdated` is recomputed on load, so a stored one is dropped like the html
    let f: ThreadsFile = serde_json::from_str(old).unwrap();
    let written = to_json_tabs(&f).unwrap();
    assert!(!written.contains("outdated") && !written.contains("html"));
    let (again, _): (ThreadsFile, _) = round_trip(&written);
    assert_eq!(again.threads[0].messages, f.threads[0].messages);
    let empty: ThreadsFile = serde_json::from_str(r#"{"version":1}"#).unwrap();
    assert!(empty.threads.is_empty());
}

#[test]
fn chat_shapes() {
    let s = ShownSuggestion {
        suggestion: Suggestion::Review {
            path: "a.ts".into(),
            side: Side::New,
            line: Some(14),
            start_line: Some(12),
            body: "b".into(),
        },
        span: None,
        display: Some("derived".into()),
    };
    assert_eq!(
        serde_json::to_string(&s).unwrap(),
        r#"{"kind":"review","path":"a.ts","side":"new","line":14,"startLine":12,"body":"b"}"#
    );
    let back: ShownSuggestion = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(back, ShownSuggestion { display: None, ..s });

    let refs: Vec<ContextRef> = serde_json::from_str(r#"[{"hunk":"h","start":0,"end":1},{"path":"p"}]"#).unwrap();
    assert!(matches!(&refs[0], ContextRef::Span(s) if s.hunk == "h"));
    assert_eq!(refs[1], ContextRef::Path { path: "p".into() });

    let e = ChatEvent::ThinkingTokens { tokens: 5 };
    assert_eq!(
        serde_json::to_string(&e).unwrap(),
        r#"{"type":"thinking_tokens","tokens":5}"#
    );
    let g = GuideEvent::Done {
        start: "a".into(),
        stop: "b".into(),
    };
    assert_eq!(
        serde_json::to_string(&g).unwrap(),
        r#"{"type":"done","start":"a","stop":"b"}"#
    );
}

#[test]
fn diff_line_omits_unpersisted() {
    let l = DiffLine {
        kind: LineKind::Add,
        text: "x".into(),
        old: None,
        new: Some(1),
        no_newline: false,
        tokens: vec![],
        spans: None,
        reformatted: false,
    };
    assert_eq!(
        serde_json::to_string(&l).unwrap(),
        r#"{"kind":"add","text":"x","old":null,"new":1}"#
    );
    let back: DiffLine =
        serde_json::from_str(r#"{"kind":"add","text":"x","old":null,"new":1,"noNewline":true}"#).unwrap();
    assert!(back.no_newline);
}
