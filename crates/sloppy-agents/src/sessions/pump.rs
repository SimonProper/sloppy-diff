use super::*;

// ---- the pump (R39–R42)

/// R39: the process's events into the session until it ends.
pub(crate) async fn pump(entry: Arc<Entry>, generation: u64, mut events: mpsc::UnboundedReceiver<Event>) {
    // the text or thinking block being streamed, by position
    let mut open = None;
    while let Some(event) = events.recv().await {
        match event {
            Event::Message(m) => {
                let turn_over = {
                    let mut l = entry.lock();
                    l.heard_at = Some(now_ms());
                    // a subagent's own step, its result comes back as the Agent tool's output
                    if !str_of(&m, "parent_tool_use_id").is_empty() {
                        continue;
                    }
                    let over = take(&entry, &mut l, &m, &mut open);
                    changed(&entry, &mut l);
                    over
                };
                if turn_over {
                    let _ = save(&entry).await;
                }
            }
            Event::Approval(a) => approve(&entry, a),
            Event::Failed(e) => entry.lock().session.items.push(Item::Notice {
                text: format!("Claude Code stopped: {e}"),
            }),
        }
    }
    {
        let mut l = entry.lock();
        if l.process.is_some() && l.generation == generation {
            ended(&entry, &mut l);
        }
        changed(&entry, &mut l);
    }
    let _ = save(&entry).await;
}

pub(super) fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// JS truthiness.
pub(super) fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// R39 steps 3–5 for one message. True when it ended a turn (the session is saved then).
pub(super) fn take(entry: &Arc<Entry>, l: &mut Live, m: &Value, open: &mut Option<usize>) -> bool {
    let (ty, subtype) = (str_of(m, "type"), str_of(m, "subtype"));
    // a queued message's turn, started by Claude Code without a send
    if l.session.status == SessionStatus::Idle && matches!(ty, "stream_event" | "assistant") {
        l.session.status = SessionStatus::Running;
    }
    let said: Vec<String> = match m.get("user_message_uuids").and_then(Value::as_array) {
        Some(ids) => ids.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        None => [str_of(m, "user_message_uuid")]
            .into_iter()
            .filter(|id| !id.is_empty())
            .map(str::to_string)
            .collect(),
    };
    for at in taken_up(l, &said) {
        if let Some(o) = open.as_mut().filter(|o| **o > at) {
            *o -= 1;
        }
    }
    match ty {
        "system" => match subtype {
            "init" => {
                l.session.claude_session = Some(str_of(m, "session_id").to_string());
                l.session.fork_of = None;
                if l.session.status == SessionStatus::Starting {
                    l.session.status = SessionStatus::Running;
                }
            }
            "compact_boundary" => l.session.items.push(Item::Notice {
                text: "Compacted the conversation".into(),
            }),
            "background_tasks_changed" => follow_background(entry, l, m),
            s if s.starts_with("task_") => follow_task(entry, l, m),
            _ => {}
        },
        "stream_event" => {
            let event = &m["event"];
            match str_of(event, "type") {
                "content_block_start" => {
                    let item = match str_of(&event["content_block"], "type") {
                        "text" => Item::text(""),
                        "thinking" => Item::Thinking { text: String::new() },
                        _ => return false,
                    };
                    l.session.items.push(item);
                    *open = Some(l.session.items.len() - 1);
                }
                "content_block_delta" => {
                    let delta = &event["delta"];
                    let more = match str_of(delta, "type") {
                        "text_delta" => str_of(delta, "text"),
                        "thinking_delta" => str_of(delta, "thinking"),
                        _ => "",
                    };
                    if let Some(Item::Text { text, .. } | Item::Thinking { text }) =
                        open.and_then(|o| l.session.items.get_mut(o))
                    {
                        text.push_str(more);
                    }
                }
                "content_block_stop" => crate::refs::saved_refs(open.take(), &mut l.session),
                _ => {}
            }
        }
        "assistant" => {
            // text and thinking came streamed, the tool calls come whole here
            let message = &m["message"];
            for block in message["content"].as_array().into_iter().flatten() {
                if str_of(block, "type") != "tool_use" {
                    continue;
                }
                let input = match &block["input"] {
                    Value::Null => json!({}),
                    v => v.clone(),
                };
                let name = str_of(block, "name");
                let (title, detail) = describe(name, &input, &l.session.cwd);
                l.session.items.push(Item::Tool {
                    id: str_of(block, "id").into(),
                    name: name.into(),
                    title,
                    detail,
                    output: None,
                    failed: None,
                    done: false,
                });
            }
            let usage = &message["usage"];
            if usage.is_object() {
                let n = |k: &str| usage[k].as_f64().unwrap_or(0.0);
                let total = n("input_tokens")
                    + n("cache_read_input_tokens")
                    + n("cache_creation_input_tokens")
                    + n("output_tokens");
                l.session.context_tokens = Some(total as u64);
            }
        }
        "user" => {
            for block in m["message"]["content"].as_array().into_iter().flatten() {
                if str_of(block, "type") != "tool_result" {
                    continue;
                }
                let id = str_of(block, "tool_use_id");
                if let Some(Item::Tool {
                    done, failed, output, ..
                }) = l
                    .session
                    .items
                    .iter_mut()
                    .rev()
                    .find(|i| matches!(i, Item::Tool { id: t, .. } if t == id))
                {
                    *done = true;
                    *failed = Some(block["is_error"].as_bool().unwrap_or(false));
                    *output = Some(cut(&result_text(&block["content"]), 6000));
                }
            }
        }
        "result" => {
            // a running total; one below what was spent is a count started over, a /clear
            let total = m["total_cost_usd"].as_f64().unwrap_or(0.0);
            let cost = if total >= l.spent { total - l.spent } else { total };
            l.spent = total;
            l.session.cost_total = Some(total);
            l.session.cost += cost;
            for item in &mut l.session.items {
                if let Item::Tool { done, .. } = item {
                    *done = true;
                }
            }
            l.session.items.push(Item::Turn {
                duration_ms: m["duration_ms"].as_f64(),
                cost: Some(cost),
                error: match subtype {
                    "success" => None,
                    "error_during_execution" => Some("Stopped".into()),
                    s => Some(s.into()),
                },
            });
            let now = now_ms();
            l.session.synced_at = Some(now);
            l.session.done_at = Some(now);
            cancel_idle(l);
            if l.pending.is_empty() {
                l.session.status = SessionStatus::Idle;
                rest(entry, l);
            } else {
                l.session.status = SessionStatus::Running;
                watchdog(entry, l);
            }
            return true;
        }
        _ => {}
    }
    false
}

/// R40: shown in the chat until answered; a cancel or the process ending is a Deny.
pub(super) fn approve(entry: &Arc<Entry>, a: Approval) {
    let id = uuid();
    let (answer, decided) = oneshot::channel();
    {
        let mut l = entry.lock();
        let (title, detail) = describe(&a.tool_name, &a.input, &l.session.cwd);
        let plan = (a.tool_name == "ExitPlanMode").then(|| match a.input.get("plan") {
            None | Some(Value::Null) => String::new(),
            plan => js_string(plan),
        });
        l.session.items.push(Item::Approval {
            id: id.clone(),
            tool: a.tool_name.clone(),
            title,
            detail,
            plan,
            decision: None,
        });
        l.approvals.insert(id.clone(), answer);
        changed(entry, &mut l);
    }
    let entry = entry.clone();
    sloppy_core::spawn(async move {
        let _ = save(&entry).await;
        let decision = tokio::select! {
            d = decided => d.unwrap_or(Decision::Deny),
            _ = a.cancelled.cancelled() => Decision::Deny,
        };
        {
            let mut l = entry.lock();
            l.approvals.remove(&id);
            if let Some(Item::Approval { decision: d, .. }) = l
                .session
                .items
                .iter_mut()
                .find(|i| matches!(i, Item::Approval { id: x, .. } if *x == id))
            {
                *d = Some(decision);
            }
            changed(&entry, &mut l);
        }
        let _ = save(&entry).await;
        let _ = a.answer.send(decision);
    });
}

/// R41: a subagent or a workflow of them. Background shells and monitors are tasks too, but a dev
/// server would keep the session busy for ever.
pub(super) fn is_agent(t: &Value) -> bool {
    let (ty, subagent) = (str_of(t, "task_type"), str_of(t, "subagent_type"));
    !truthy(&t["ambient"])
        && subagent != "main-session"
        && (ty == "local_agent" || ty == "local_workflow" || (ty.is_empty() && !subagent.is_empty()))
}

/// R41
pub(crate) fn follow_task(entry: &Arc<Entry>, l: &mut Live, m: &Value) {
    let id = str_of(m, "task_id");
    let tasks = l.session.tasks.get_or_insert_with(Vec::new);
    let found = tasks.iter().position(|t| t.id == id);
    let subtype = str_of(m, "subtype");
    if subtype == "task_started" {
        if found.is_some() || !is_agent(m) || truthy(&m["skip_transcript"]) {
            return;
        }
        tasks.push(Task {
            id: id.into(),
            tool_use_id: m["tool_use_id"].as_str().map(str::to_string),
            description: str_of(m, "description").into(),
            background: truthy(&m["is_backgrounded"]),
            doing: None,
        });
        return;
    }
    let Some(at) = found else { return };
    let task = &mut tasks[at];
    let finished = match subtype {
        "task_progress" => {
            if let Some(doing) = [str_of(m, "summary"), str_of(m, "last_tool_name")]
                .into_iter()
                .find(|d| !d.is_empty())
            {
                task.doing = Some(doing.into());
            }
            false
        }
        "task_updated" => {
            let patch = &m["patch"];
            if let Some(b) = patch["is_backgrounded"].as_bool() {
                task.background = b;
            }
            if !str_of(patch, "description").is_empty() {
                task.description = str_of(patch, "description").into();
            }
            !matches!(str_of(patch, "status"), "" | "running" | "pending")
        }
        _ => true,
    };
    if finished {
        tasks.remove(at);
        rest(entry, l);
    }
}

/// R42: the background ones as Claude Code has them, the set sent whole on each change, so one
/// whose end was missed doesn't look busy for ever.
pub(crate) fn follow_background(entry: &Arc<Entry>, l: &mut Live, m: &Value) {
    let mut live: IndexMap<&str, &Value> = IndexMap::new();
    for t in m["tasks"].as_array().into_iter().flatten().filter(|t| is_agent(t)) {
        live.insert(str_of(t, "task_id"), t);
    }
    let mut tasks: Vec<Task> = l
        .session
        .tasks
        .take()
        .unwrap_or_default()
        .into_iter()
        .filter(|t| !t.background || live.contains_key(t.id.as_str()))
        .collect();
    for (id, t) in live {
        match tasks.iter_mut().find(|k| k.id == id) {
            Some(known) => known.background = true,
            None => tasks.push(Task {
                id: id.into(),
                tool_use_id: None,
                description: str_of(t, "description").into(),
                background: true,
                doing: None,
            }),
        }
    }
    l.session.tasks = Some(tasks);
    rest(entry, l);
}
