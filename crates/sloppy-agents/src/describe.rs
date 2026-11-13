//! owner: D8-WP2 — 80 §6.2: describe(), cut(), result_text()

use std::path::{Component, Path, PathBuf};

use serde_json::Value;
use sloppy_core::js::js_number;

/// D8-R17: a tool call as `(title, detail)`.
pub(crate) fn describe(name: &str, input: &Value, cwd: &str) -> (String, Option<String>) {
    let str = |k: &str| input.get(k).and_then(Value::as_str).unwrap_or("");
    let path = |k: &str| match str(k) {
        "" => String::new(),
        p => match relative(cwd, p) {
            r if r.is_empty() => ".".into(),
            r => r,
        },
    };
    match name {
        "Bash" => {
            let command = str("command");
            (
                sloppy_chat::first_line(command),
                command.contains('\n').then(|| command.into()),
            )
        }
        "Read" => (path("file_path"), None),
        "Write" => (path("file_path"), Some(cut(str("content"), 4000))),
        "Edit" => {
            let lines = |text: &str, sign: char| {
                text.split('\n')
                    .map(|l| format!("{sign}{l}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            let change = format!("{}\n{}", lines(str("old_string"), '-'), lines(str("new_string"), '+'));
            (path("file_path"), Some(cut(&change, 4000)))
        }
        "Grep" | "Glob" => match str("path") {
            "" => (str("pattern").into(), None),
            _ => (format!("{} in {}", str("pattern"), path("path")), None),
        },
        "WebFetch" => (str("url").into(), None),
        "WebSearch" => (str("query").into(), None),
        "Agent" | "Task" => (str("description").into(), Some(cut(str("prompt"), 4000))),
        "TodoWrite" => {
            let todos = input
                .get("todos")
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice);
            fn status(t: &Value) -> Option<&str> {
                t.get("status").and_then(Value::as_str)
            }
            let done = todos.iter().filter(|t| status(t) == Some("completed")).count();
            let detail = todos
                .iter()
                .map(|t| {
                    let mark = match status(t) {
                        Some("completed") => '☑',
                        Some("in_progress") => '◐',
                        _ => '☐',
                    };
                    format!("{mark} {}", js_string(t.get("content")))
                })
                .collect::<Vec<_>>()
                .join("\n");
            (format!("{done} of {} done", todos.len()), Some(detail))
        }
        "ExitPlanMode" => ("Ready to start on the plan".into(), None),
        _ => (
            String::new(),
            Some(cut(&serde_json::to_string_pretty(input).unwrap_or_default(), 4000)),
        ),
    }
}

/// D8-R17: `t`, or its first `max` chars and how many more there were.
pub(crate) fn cut(text: &str, max: usize) -> String {
    let len = text.chars().count();
    if len <= max {
        return text.into();
    }
    let head: String = text.chars().take(max).collect();
    format!("{head}\n… {} more characters", len - max)
}

/// D8-R17: a tool result's text.
pub(crate) fn result_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .map(|c| match c.as_object() {
                Some(o) if o.contains_key("text") => js_string(o.get("text")),
                _ => String::new(),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// JS `String(v)`, `None` being `undefined`.
pub(crate) fn js_string(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => js_number(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Array(a)) => a
            .iter()
            .map(|e| if e.is_null() { String::new() } else { js_string(Some(e)) })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
    }
}

/// Node's `path.relative` (POSIX): both resolved against the process cwd, compared lexically.
fn relative(from: &str, to: &str) -> String {
    let parts = |p: &str| {
        let abs = std::env::current_dir().unwrap_or_default().join(p);
        let mut out: Vec<String> = Vec::new();
        for c in Path::new(&abs).components() {
            match c {
                Component::Normal(s) => out.push(s.to_string_lossy().into_owned()),
                Component::ParentDir => {
                    out.pop();
                }
                _ => {}
            }
        }
        out
    };
    let (from, to) = (parts(from), parts(to));
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut rel: PathBuf = std::iter::repeat_n("..", from.len() - common).collect();
    rel.extend(&to[common..]);
    rel.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    // 80 §9.1 describe
    #[test]
    fn edit_shows_the_change() {
        let input = json!({"file_path": "/w/src/a.ts", "old_string": "a\nb", "new_string": "c"});
        assert_eq!(
            describe("Edit", &input, "/w"),
            ("src/a.ts".into(), Some("-a\n-b\n+c".into()))
        );
    }

    #[test]
    fn titles_per_tool() {
        let d = |name: &str, input: Value| describe(name, &input, "/w/x");
        assert_eq!(d("Read", json!({"file_path": "/w/x"})).0, ".");
        assert_eq!(d("Read", json!({"file_path": "/w/y/../z.rs"})).0, "../z.rs");
        assert_eq!(d("Bash", json!({"command": "ls"})), ("ls".into(), None));
        assert_eq!(d("Bash", json!({"command": "a\nb"})), ("a".into(), Some("a\nb".into())));
        assert_eq!(d("Grep", json!({"pattern": "p", "path": "/w/x/src"})).0, "p in src");
        assert_eq!(
            d(
                "TodoWrite",
                json!({"todos": [{"content": "a", "status": "completed"}, {"content": "b", "status": "in_progress"}, {"content": "c"}]})
            ),
            ("1 of 3 done".into(), Some("☑ a\n◐ b\n☐ c".into()))
        );
        assert_eq!(
            d("Mcp", json!({"a": 1})),
            (String::new(), Some("{\n  \"a\": 1\n}".into()))
        );
        assert_eq!(cut("héllo", 2), "hé\n… 3 more characters");
        assert_eq!(result_text(&json!([{"text": "a"}, 1, {"text": "b"}])), "a\n\nb");
    }
}
