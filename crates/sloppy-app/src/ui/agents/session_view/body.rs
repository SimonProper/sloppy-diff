use super::*;

// ---------------------------------------------------------------------------------------------
// The view

thread_local! {
    /// (key prefix, repo, id) of the SessionView being built, for the `fn` steps renderer `Subagent` gets.
    pub(super) static BUILDING: RefCell<(String, String, String)> = RefCell::default();
}

pub(super) const MONO_11: TextStyle = TextStyle::new(11.0, 400.0).mono().lh(11.0 * 1.5);
pub(super) const MONO_115: TextStyle = TextStyle::new(11.5, 400.0).mono().lh(11.5 * 1.5);
pub(super) const DIFF: TextStyle = TextStyle::new(11.5, 400.0).mono().lh(11.5 * 1.55);

/// R99 `diff_lines`: `+` lines in `add`, `-` lines in `del`, scrolling sideways.
pub(super) fn diff_lines(src: &str) -> El {
    let t = t();
    let lines = src.split('\n').map(|line| {
        let (bg, fg) = if line.starts_with('+') {
            (alpha(t.add, 12.0), t.add)
        } else if line.starts_with('-') {
            (alpha(t.del, 12.0), t.del)
        } else {
            (Color::TRANSPARENT, t.fg)
        };
        let shown = if line.is_empty() { " " } else { line };
        row().w_full().px(8.0).fill(bg).child(text(shown).font(DIFF).color(fg))
    });
    col().w_full().scroll_x().child(col().w_full().children(lines))
}

/// The tool detail `pre`: max height 288 (192 for an agent's prompt), scrolling, pre-wrap.
pub(super) fn pre(src: &str, max_h: f32, color: Color) -> El {
    let t = t();
    col()
        .w_full()
        .max_h(max_h)
        .scroll(ScrollSpec { stick_bottom: false })
        .radius(7.5)
        .fill(t.subtle)
        .px(8.0)
        .py(6.0)
        .child(text(src).font(MONO_11).color(color).wrap_anywhere().selectable(true))
}

/// The session being built is running: its transcript is being written.
fn running(s: &AppState) -> bool {
    let (_, repo, id) = BUILDING.with_borrow(Clone::clone);
    derive(&s.agents.session_view, &repo, &id).running
}

/// One tool step (R99), with its detail when opened.
pub(super) fn tool(s: &AppState, cx: &mut Cx<AppState>, item: &Item) -> El {
    let Item::Tool {
        id,
        name,
        title,
        detail,
        output,
        failed,
        done,
    } = item
    else {
        return el();
    };
    let t = t();
    let sv = &s.agents.session_view;
    let (_, repo, session) = BUILDING.with_borrow(Clone::clone);
    let tasks = sv
        .live
        .q
        .current
        .as_ref()
        .and_then(|x| x.tasks.as_deref())
        .unwrap_or_default();
    let agent = name == "Agent" || name == "Task";
    let failed = failed.unwrap_or(false);
    let open = sv.open_steps.contains(id);
    let detail = detail.as_deref().filter(|d| !d.is_empty());
    let output = output.as_deref().filter(|o| !o.is_empty());
    let has_detail = detail.is_some() || output.is_some() || agent;
    let body = (has_detail && open).then(|| {
        let mut out = col().w_full().gap(6.0);
        if let Some(d) = detail {
            out = out.child(if name == "Edit" {
                col()
                    .w_full()
                    .max_h(288.0)
                    .scroll(ScrollSpec { stick_bottom: false })
                    .radius(7.5)
                    .fill(t.subtle)
                    .py(4.0)
                    .child(diff_lines(d))
            } else {
                pre(d, if agent { 192.0 } else { 288.0 }, t.fg)
            });
        }
        // read once opened, and followed while it's open
        if agent {
            out = out.child(subagent(s, cx, &repo, &session, id, render_steps));
        }
        if let Some(o) = output {
            out = out.child(pre(o, 288.0, if failed { t.del } else { t.fg }));
        }
        out
    });
    let tool_id = id.clone();
    step(StepProps {
        live: running(s),
        key: format!("{}/step/{id}", BUILDING.with_borrow(|b| b.0.clone())),
        kind: StepKind::Tool,
        text: step_text(name, title, id, tasks),
        latest: !done,
        failed,
        detail: has_detail.then(|| body.unwrap_or_else(col)),
        open,
        on_toggle: Some(Rc::new(move |s: &mut AppState, _: &mut Tx| {
            open_step(s, &tool_id, agent)
        })),
    })
}

/// The renderer a Subagent gets for its steps, so its own agents open the same way. The open/folded choice is
/// kept per key: the run's first tool, else its first thought (a subagent's steps are read whole, not streamed).
pub(super) fn render_steps(s: &AppState, cx: &mut Cx<AppState>, list: &[Step]) -> El {
    let first = list
        .iter()
        .find_map(|x| match x {
            Item::Tool { id, .. } => Some(id.clone()),
            _ => None,
        })
        .unwrap_or_else(|| {
            let mut h = DefaultHasher::new();
            list.first().map(|x| format!("{x:?}")).hash(&mut h);
            format!("{:x}", h.finish())
        });
    steps_run(s, cx, list, &first, false)
}

/// R99 Steps: a run of tool calls and thinking as one line, open for each step. `name` is its place in the
/// transcript, the same from its first step to its last: a key from what's in it would change as it's written
/// (a thought's text, then the first tool's id), and the run would be taken out and put back each time.
/// `working`: it's what the agent is on, so it's open, and a thought at its end is being written.
pub(super) fn steps_run(s: &AppState, cx: &mut Cx<AppState>, list: &[Step], name: &str, working: bool) -> El {
    let prefix = BUILDING.with_borrow(|b| b.0.clone());
    let failed = list
        .iter()
        .filter(|x| matches!(x, Item::Tool { failed: Some(true), .. }))
        .count();
    let mut summary = summarize(list);
    if failed > 0 {
        summary.push_str(&format!(" · {failed} failed"));
    }
    let children = list
        .iter()
        .enumerate()
        .map(|(i, x)| match x {
            Item::Thinking { text } => step(StepProps {
                kind: StepKind::Thinking,
                text: text.clone(),
                latest: working && i + 1 == list.len(),
                ..StepProps::default()
            }),
            _ => tool(s, cx, x),
        })
        .collect();
    steps(Steps {
        key: format!("{prefix}/steps/{name}"),
        summary,
        working,
        prefer_open: prefs().get_or(keys::CHAT_TRAIL, false),
        live: running(s),
        children,
    })
}

/// R100 Approval card.
pub(super) fn approval(prefix: &str, item: &Item, open: bool) -> El {
    let Item::Approval {
        id,
        tool,
        title,
        detail,
        plan,
        decision,
    } = item
    else {
        return el();
    };
    let t = t();
    let plan_mode = tool == "ExitPlanMode";
    let detail = detail.as_deref().filter(|d| !d.is_empty());
    let mut card = col()
        .key(format!("{prefix}/approval/{id}"))
        .w_full()
        .radius(15.0)
        .padding(12.0)
        .border(
            1.0,
            if decision.is_some() {
                t.line
            } else {
                alpha(t.accent, 50.0)
            },
        );
    if decision.is_none() {
        card = card.fill(alpha(t.accent, 5.0));
    }
    let heading = if plan_mode {
        "Start on this plan?".to_string()
    } else {
        format!("Allow {tool}?")
    };
    card = card.child(
        text(heading)
            .font(TextStyle {
                weight: 500.0,
                ..ty::ROW
            })
            .color(t.fg),
    );
    if !title.is_empty() {
        // all of it when it's all there is: what's allowed shouldn't be cut short
        let top = if detail.is_none() { 6.0 } else { 4.0 };
        card = card.child(
            col()
                .mt(top)
                .child(text(title.clone()).font(MONO_115).color(t.muted).wrap_anywhere()),
        );
    }
    if let Some(p) = plan.as_deref().filter(|p| !p.is_empty()) {
        card = card.child(
            col()
                .mt(8.0)
                .max_h(384.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(markdown(
                    &model_markdown(p),
                    MarkdownOpts {
                        selectable: true,
                        base_size: Some(13.0),
                        ..Default::default()
                    },
                )),
        );
    } else if let Some(d) = detail {
        let inner = if tool == "Edit" {
            diff_lines(d)
        } else {
            col()
                .px(10.0)
                .child(text(d).font(MONO_115).color(t.fg).wrap_anywhere().selectable(true))
        };
        card = card.child(
            col()
                .mt(8.0)
                .max_h(288.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .radius(7.5)
                .border(1.0, t.line)
                .fill(t.surface)
                .py(6.0)
                .child(inner),
        );
    }
    let mut actions = row().mt(10.0).gap(8.0).items_center();
    let note = |s: &str| text(s).font(ty::SMALL).color(t.muted);
    if let Some(d) = decision {
        actions = actions.child(note(match d {
            Decision::Deny => "Denied",
            Decision::Always => "Always allowed",
            Decision::Allow => "Allowed",
        }));
    } else if !open {
        actions = actions.child(note("The session ended before this was answered"));
    } else {
        let act_button = |variant: Variant, name: &str, label: &str, decision: Decision| {
            let look = Look {
                variant,
                size: Size::Sm,
                ..Look::default()
            };
            let approval = id.clone();
            button(look)
                .key(format!("{prefix}/approval/{id}/{name}"))
                .child(look.label(label))
                .on_press_tx(move |s: &mut AppState, _: &mut Tx| answer(s, approval.clone(), decision))
        };
        actions = actions.child(act_button(
            Variant::Solid,
            "allow",
            if plan_mode { "Start" } else { "Allow" },
            Decision::Allow,
        ));
        if !plan_mode {
            actions = actions.child(
                act_button(Variant::Outline, "always", "Always allow", Decision::Always)
                    .help("Allows calls like this one for the rest of the session"),
            );
        }
        actions = actions.child(act_button(
            Variant::Danger,
            "deny",
            if plan_mode { "Keep planning" } else { "Deny" },
            Decision::Deny,
        ));
    }
    card.child(actions)
}

pub(super) fn stop_button(s: &AppState, prefix: &str, task: &Task) -> El {
    let look = Look {
        variant: Variant::Danger,
        size: Size::Xs,
        ..Look::default()
    };
    let id = task.id.clone();
    let b = button(look)
        .key(format!("{prefix}/stop/{}", task.id))
        .label(format!("Stop {}", task.description))
        .child(look.label("Stop"))
        .on_press_tx(move |s: &mut AppState, _: &mut Tx| stop_task(s, id.clone()));
    disabled(b, s.agents.session_view.stopping.contains(&task.id))
}

/// The turns (R96): each User item starts one; queued ones wait above the field. Items by index.
pub(super) fn turns(items: &[Item]) -> Vec<(Option<&Item>, Vec<usize>)> {
    let mut out: Vec<(Option<&Item>, Vec<usize>)> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        match item {
            Item::User { queued: true, .. } => {}
            Item::User { .. } => out.push((Some(item), Vec::new())),
            _ => match out.last_mut() {
                Some(turn) => turn.1.push(i),
                None => out.push((None, vec![i])),
            },
        }
    }
    out
}

/// A message sent, with the lines it was sent with from the diff and its images.
pub(super) fn sent(s: &AppState, text: &str, images: &[String], first: bool, on_jump: &On<Anchor>) -> El {
    let (picked, text) = sloppy_chat::split_picked(text);
    let on_jump = on_jump.clone();
    user_message(UserMessage {
        text,
        context: picked,
        on_jump: Some(Rc::new(move |s: &mut AppState, tx: &mut Tx, a: &Anchor| {
            on_jump(s, tx, a.clone())
        })),
        first,
        images: images::sent(s, images),
    })
}

/// R99: the transcript's turns.
pub(super) fn turns_shown(
    s: &AppState,
    cx: &mut Cx<AppState>,
    p: &SessionViewProps,
    prefix: &str,
    v: &View,
) -> Vec<Vec<El>> {
    let t = t();
    let sv = &s.agents.session_view;
    let mut all: Vec<Vec<El>> = Vec::new();
    let Some(session) = v.session else {
        return all;
    };
    let items = &session.items;
    let turns = turns(items);
    // the StreamText states first, so none moves while the view holds them
    {
        let mut texts = sv.texts.borrow_mut();
        for (i, item) in items.iter().enumerate() {
            if matches!(item, Item::Text { .. }) {
                texts.entry(i).or_default();
            }
        }
    }
    let texts = sv.texts.borrow();
    for (n, (user, indices)) in turns.iter().enumerate() {
        let mut out = Vec::new();
        if let Some(Item::User { text, images, .. }) = user {
            out.push(sent(s, text, images, n == 0, &p.on_jump));
        }
        let raw: Vec<Item> = indices.iter().map(|&i| items[i].clone()).collect();
        // fold_steps keeps the other items in order: the k-th shown item is the k-th non-step index
        let mut others = indices
            .iter()
            .copied()
            .filter(|&i| !matches!(items[i], Item::Tool { .. } | Item::Thinking { .. }));
        let copy = raw
            .iter()
            .filter_map(|x| match x {
                Item::Text { text, .. } if !text.trim().is_empty() => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        let folded = fold_steps(&raw);
        // what shows nothing yet doesn't end a run: a text that's still blank
        let blank = |x: &Shown| matches!(x, Shown::Item(Item::Text { text, .. }) if text.trim().is_empty());
        let mut runs = 0;
        for (k, shown) in folded.iter().enumerate() {
            let item = match shown {
                Shown::Steps(list) => {
                    // the agent's on it until something shows after it. Not "its last step is the session's last
                    // item": an empty thought between two tools is the last item and in no run, and the run
                    // folded and opened again around each one
                    let on_it = v.running && n + 1 == turns.len() && folded[k + 1..].iter().all(blank);
                    out.push(steps_run(s, cx, list, &format!("{n}.{runs}"), on_it));
                    runs += 1;
                    continue;
                }
                Shown::Item(item) => item,
            };
            let at = others.next().unwrap_or_default();
            match &item {
                Item::Text { text, refs } if !text.trim().is_empty() => {
                    let st = texts.get(&at).expect("added above");
                    // 29b2e3d: from the worktree, and from the diff it's docked beside
                    let files = if p.docked {
                        s.threads.config.files.clone()
                    } else {
                        Default::default()
                    };
                    let go = p.on_jump.clone();
                    let refs = AnswerRefs::new(s, format!("session:{}/{at}", p.id), refs.clone(), files)
                        .source(session.cwd.clone(), String::new())
                        .on_jump(Some(Rc::new(move |s: &mut AppState, tx: &mut Tx, a: &Anchor| {
                            go(s, tx, a.clone())
                        })));
                    out.push(col().w_full().child(stream_text(
                        st,
                        move |s: &mut AppState| s.agents.session_view.texts.get_mut().entry(at).or_default(),
                        StreamText {
                            text: text.clone(),
                            streaming: v.running && v.last == Some(&items[at]),
                            display: None,
                            fresh: sv.opened.is_some_and(|o| at >= o),
                            refs: Some(refs),
                        },
                    )));
                }
                Item::Approval { .. } => out.push(approval(prefix, item, v.open)),
                Item::Turn {
                    duration_ms,
                    cost,
                    error,
                } => {
                    let mut parts = vec![seconds(*duration_ms)];
                    if let Some(c) = cost.filter(|c| *c != 0.0) {
                        parts.push(money(c));
                    }
                    out.push(turn_meta(TurnMeta {
                        key: format!("{prefix}/meta/{at}"),
                        parts,
                        error: error.clone(),
                        copy: (!copy.is_empty()).then(|| copy.clone()),
                        children: Vec::new(),
                    }));
                }
                Item::Notice { text: n } => out.push(
                    col()
                        .w_full()
                        .items_center()
                        .child(text(n.clone()).font(ty::SMALL).color(t.muted).wrap()),
                ),
                _ => {}
            }
        }
        all.push(out);
    }
    if let Some(o) = sv.outgoing.as_deref().filter(|_| !v.running) {
        all.push(vec![sent(s, o, &sv.outgoing_images, turns.is_empty(), &p.on_jump)]);
    }
    if v.working {
        if all.is_empty() {
            all.push(Vec::new());
        }
        let out = all.last_mut().expect("pushed above");
        // one row from the send to the turn's end, what it's on changing in place
        let mut row_children = Vec::new();
        if v.background && v.tasks.len() == 1 {
            row_children.push(stop_button(s, prefix, &v.tasks[0]));
        }
        out.push(working(Working {
            label: label(v, sv),
            activity: activity(v, sv),
            children: row_children,
        }));
        if v.background && v.tasks.len() > 1 {
            let entries = v.tasks.iter().map(|task| {
                row()
                    .h(24.0)
                    .gap(8.0)
                    .items_center()
                    .min_w(0.0)
                    .child(
                        text(doing(task))
                            .font(ty::UI)
                            .color(t.muted)
                            .truncate()
                            .min_w(0.0)
                            .shrink()
                            .help(doing(task)),
                    )
                    .child(stop_button(s, prefix, task))
            });
            out.push(
                row()
                    .ml(6.0)
                    .mb(4.0)
                    .items_stretch()
                    .child(col().w(2.0).fill(t.line).a11y_hidden())
                    .child(col().pl(12.0).min_w(0.0).shrink().children(entries)),
            );
        }
    }
    all
}
