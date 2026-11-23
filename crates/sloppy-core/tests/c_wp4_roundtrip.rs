//! owner: C-WP4 — 02 §12 serde round-trips (B): old-app files load, re-serialise and load again.

use serde::Serialize;
use serde::de::DeserializeOwned;
use sloppy_core::json::{to_json_compact, to_json_tabs};
use sloppy_core::types::*;

fn round_trip<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(
    text: &str,
    write: fn(&T) -> sloppy_core::Result<String>,
) -> (T, String) {
    let first: T = serde_json::from_str(text).unwrap();
    let written = write(&first).unwrap();
    let second: T = serde_json::from_str(&written).unwrap();
    assert_eq!(first, second);
    (first, written)
}

/// agent-sessions/<id>.json as the old app's `JSON.stringify(session)` wrote it: every Item variant,
/// ms epochs and costs both integral and not (JS writes `0`, never `0.0`).
const SESSION: &str = concat!(
    r#"{"id":"0b6c2b7e-6f4e-4d0a-9a43-1d2c3e4f5a6b","repo":"/r","cwd":"/r-wt","title":"Fix it","#,
    r#""createdAt":"2026-01-01T00:00:00.000Z","claudeSession":"c1","syncedAt":1767225600123,"open":true,"#,
    r#""doneAt":1767225601000,"seenAt":1767225600000.5,"mode":"acceptEdits","model":"claude-opus-4-1[1m]","#,
    r#""effort":"xhigh","status":"closed","items":["#,
    r#"{"type":"user","id":"u1","text":"go","at":"2026-01-01T00:00:00.000Z"},"#,
    r#"{"type":"user","id":"u2","text":"and","at":"2026-01-01T00:00:01.000Z","queued":true},"#,
    r#"{"type":"thinking","text":"hm"},"#,
    r#"{"type":"text","text":"ok"},"#,
    r#"{"type":"tool","id":"t1","name":"Bash","title":"ls","detail":"ls -la","output":"x","failed":true,"done":true},"#,
    r#"{"type":"tool","id":"t2","name":"Read","title":"a.ts","done":false},"#,
    r#"{"type":"approval","id":"a1","tool":"ExitPlanMode","title":"Plan","detail":"d","plan":"P!","decision":"always"},"#,
    r#"{"type":"approval","id":"a2","tool":"Bash","title":"rm"},"#,
    r#"{"type":"turn","durationMs":4000,"cost":0.0123},"#,
    r#"{"type":"turn","error":"Interrupted"},"#,
    r#"{"type":"notice","text":"Compacted"}"#,
    r#"],"cost":0,"costTotal":1.5,"contextTokens":12000,"#,
    r#""tasks":[{"id":"k1","toolUseId":"t9","description":"Search","background":false,"doing":"Grep"},"#,
    r#"{"id":"k2","description":"Bg","background":true}]}"#
);

#[test]
fn session_byte_identical() {
    let (s, written): (Session, _) = round_trip(SESSION, to_json_compact);
    assert_eq!(written, SESSION);
    assert_eq!(s.items.len(), 11);
    assert_eq!(s.synced_at, Some(1767225600123.0));
    assert_eq!(s.fork_of, None);
    assert!(matches!(s.items[1], Item::User { queued: true, .. }));
    assert!(matches!(
        s.items[8],
        Item::Turn {
            duration_ms: Some(d),
            ..
        } if d == 4000.0
    ));
}

#[test]
fn session_fork_of() {
    let old = r#"{"id":"x","repo":"/r","cwd":"/r","title":"t","createdAt":"c","mode":"default","status":"idle","items":[],"cost":2}"#;
    let (mut s, written): (Session, _) = round_trip(old, to_json_compact);
    assert_eq!(written, old);
    assert!(!written.contains("forkOf"));
    s.fork_of = Some("c0".into());
    let written = to_json_compact(&s).unwrap();
    assert!(written.contains(r#""forkOf":"c0""#));
    let (back, _): (Session, _) = round_trip(&written, to_json_compact);
    assert_eq!(back.fork_of.as_deref(), Some("c0"));
}

#[test]
fn agent_settings_field_by_field() {
    let (s, written): (AgentSettings, _) = round_trip(r#"{"autoPull": true}"#, to_json_tabs);
    assert_eq!(
        s,
        AgentSettings {
            auto_pull: true,
            ..AgentSettings::default()
        }
    );
    // the old app's JSON.stringify(settings, null, '\t'), keys in DEFAULTS order
    assert_eq!(
        written,
        "{\n\t\"wrapper\": \"\",\n\t\"sandbox\": true,\n\t\"mode\": \"auto\",\n\t\"model\": \"default\",\n\t\"effort\": \"default\",\n\t\"autoPull\": true\n}"
    );

    // a mistyped or unknown field takes its default, the rest are kept
    let s: AgentSettings = serde_json::from_str(
        r#"{"wrapper":"nono run --","sandbox":"yes","mode":"plan","model":7,"effort":"ultra","autoPull":null,"x":1}"#,
    )
    .unwrap();
    assert_eq!(
        s,
        AgentSettings {
            wrapper: "nono run --".into(),
            mode: Mode::Plan,
            ..AgentSettings::default()
        }
    );
    // not an object at all: every default (JS spreads nothing)
    for text in ["[]", "null", "5"] {
        assert_eq!(
            serde_json::from_str::<AgentSettings>(text).unwrap(),
            AgentSettings::default()
        );
    }
}

#[test]
fn sync_conflicts_empty_is_kept() {
    let s = Sync {
        conflicts: Some(vec![]),
        ..Sync::default()
    };
    assert_eq!(
        serde_json::to_string(&s).unwrap(),
        r#"{"added":0,"removed":0,"dirty":false,"conflicts":[]}"#
    );
    let w = WorktreeStatus {
        tree: Worktree {
            path: "/r".into(),
            branch: None,
            head: "abc".into(),
            main: true,
            sessions: vec![],
        },
        sync: Sync {
            operation: Some(Operation::CherryPick),
            stash_conflict: true,
            ..s
        },
    };
    let text = serde_json::to_string(&w).unwrap();
    assert_eq!(
        text,
        r#"{"path":"/r","branch":null,"head":"abc","main":true,"sessions":[],"added":0,"removed":0,"dirty":false,"operation":"cherry-pick","stashConflict":true,"conflicts":[]}"#
    );
    assert_eq!(serde_json::from_str::<WorktreeStatus>(&text).unwrap(), w);
}

#[test]
fn scripts_missing_fields_are_empty() {
    let (s, written): (Scripts, _) = round_trip(r#"{"setup":"npm i"}"#, to_json_tabs);
    assert_eq!(s.run, "");
    assert_eq!(
        written,
        "{\n\t\"setup\": \"npm i\",\n\t\"run\": \"\",\n\t\"checks\": \"\"\n}"
    );
}

#[test]
fn theme_shape() {
    let theme = r#"{"id":"mine","label":"Mine","from":"github-light","vars":"--canvas: #fff;"}"#;
    let (_, written): (CustomTheme, _) = round_trip(theme, to_json_compact);
    assert_eq!(written, theme);
}
