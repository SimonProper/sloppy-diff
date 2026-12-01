//! owner: D8-WP1 — 80 §6.1: control_request/response, can_use_tool (R4–R8)
//! The wire lines, one compact JSON object each (no trailing `\n`), and what a stdout line is.

use rand::Rng;
use serde::Deserialize;
use serde_json::{Value, json};
use sloppy_core::types::{Decision, SlashCommand};

use super::argv::Kind;

/// R5: the `initialize` response; `models` (R30) and `commands` are used.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub(crate) struct InitResponse {
    #[serde(default)]
    pub models: Vec<InitModel>,
    /// commands and skills in one list
    #[serde(default)]
    pub commands: Vec<SlashCommand>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InitModel {
    pub value: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub supports_effort: bool,
    /// as the CLI names them; R30 keeps the ones `check_effort` knows
    #[serde(default)]
    pub supported_effort_levels: Option<Vec<String>>,
}

/// R5: 13 random base-36 characters.
pub(crate) fn request_id() -> String {
    let mut rng = rand::rng();
    (0..13)
        .map(|_| char::from_digit(rng.random_range(0..36), 36).unwrap_or('0'))
        .collect()
}

/// R6: an outgoing control request.
pub(crate) fn control_request(id: &str, request: Value) -> String {
    json!({"request_id": id, "type": "control_request", "request": request}).to_string()
}

/// R5: a session asks for progress summaries; the models probe sends nothing else.
pub(crate) fn initialize(kind: &Kind) -> Value {
    match kind {
        // 29b2e3d: the skills told whole, a wrapper sandbox may not let it read them from elsewhere
        Kind::Session { .. } => json!({
            "subtype": "initialize",
            "appendSystemPrompt": sloppy_chat::skills_prompt(None, &sloppy_chat::SKILLS),
            "agentProgressSummaries": true
        }),
        Kind::Models => json!({"subtype": "initialize"}),
    }
}

/// R8
pub(crate) fn user_message(id: &str, text: &str, images: &[String]) -> String {
    let content = sloppy_ai::images::content(text, images);
    json!({
        "type": "user",
        "uuid": id,
        "message": {"role": "user", "content": content},
        "parent_tool_use_id": null,
        "origin": {"kind": "human"}
    })
    .to_string()
}

/// R7: the answer to a `can_use_tool`.
pub(crate) fn permission_response(
    id: &str,
    decision: Decision,
    input: Value,
    suggestions: Option<Value>,
    tool_use_id: Option<&str>,
) -> String {
    let mut result = match decision {
        Decision::Deny => json!({"behavior": "deny", "message": "The user said no."}),
        Decision::Allow | Decision::Always => json!({"behavior": "allow", "updatedInput": input}),
    };
    if let (Decision::Always, Some(s)) = (decision, suggestions) {
        result["updatedPermissions"] = s;
    }
    if let Some(t) = tool_use_id {
        result["toolUseID"] = t.into();
    }
    json!({"type": "control_response", "response": {"subtype": "success", "request_id": id, "response": result}})
        .to_string()
}

/// R7: any other incoming request subtype.
pub(crate) fn unsupported(id: &str, subtype: &str) -> String {
    json!({"type": "control_response", "response": {
        "subtype": "error", "request_id": id, "error": format!("Unsupported control request subtype: {subtype}")
    }})
    .to_string()
}

/// What a stdout line is.
#[derive(Debug, PartialEq)]
pub(crate) enum Incoming {
    /// for the pump (R11)
    Message(Value),
    /// R6: the reply to one of ours; `Err` carries the CLI's `error`
    Response {
        id: String,
        result: Result<Value, String>,
    },
    /// R7
    CanUseTool {
        id: String,
        tool_name: String,
        input: Value,
        suggestions: Option<Value>,
        tool_use_id: Option<String>,
    },
    /// R7: `control_cancel_request`
    Cancel(String),
    Unsupported {
        id: String,
        subtype: String,
    },
    /// R4: keep_alive, transcript_mirror
    Ignored,
}

/// `v[key]` moved out; Null when missing or `v` isn't an object (never panics on odd input).
fn take(v: &mut Value, key: &str) -> Value {
    v.get_mut(key).map(Value::take).unwrap_or_default()
}

/// R4; `None` for a line that isn't a JSON object.
pub(crate) fn parse(line: &str) -> Option<Incoming> {
    let mut v: Value = serde_json::from_str(line).ok()?;
    v.as_object()?;
    let str_of = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let id = str_of(&v["request_id"]);
    Some(match v["type"].as_str().unwrap_or_default() {
        "keep_alive" | "transcript_mirror" => Incoming::Ignored,
        "control_cancel_request" => Incoming::Cancel(id),
        "control_response" => {
            let mut r = take(&mut v, "response");
            let id = str_of(&r["request_id"]);
            let result = match r["subtype"].as_str() {
                Some("error") => Err(match take(&mut r, "error") {
                    Value::String(s) => s,
                    e => e.to_string(),
                }),
                _ => Ok(take(&mut r, "response")),
            };
            Incoming::Response { id, result }
        }
        "control_request" => {
            let mut r = take(&mut v, "request");
            match r["subtype"].as_str().unwrap_or_default() {
                "can_use_tool" => Incoming::CanUseTool {
                    id,
                    tool_name: str_of(&r["tool_name"]),
                    input: match take(&mut r, "input") {
                        Value::Null => json!({}),
                        input => input,
                    },
                    suggestions: Some(take(&mut r, "permission_suggestions")).filter(|s| !s.is_null()),
                    tool_use_id: r["tool_use_id"].as_str().map(str::to_string),
                },
                subtype => Incoming::Unsupported {
                    id,
                    subtype: subtype.to_string(),
                },
            }
        }
        _ => Incoming::Message(v),
    })
}

#[cfg(test)]
mod tests;
