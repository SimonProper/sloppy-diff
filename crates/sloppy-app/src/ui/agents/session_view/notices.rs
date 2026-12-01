use super::*;

/// R101 notices: the busy banner and the queued messages.
pub(super) fn notices(s: &AppState, prefix: &str, v: &View, on_fork: &On<String>) -> Vec<El> {
    let t = t();
    let sv = &s.agents.session_view;
    let mut out = Vec::new();
    if let Some(busy) = sv.busy {
        let sm = |variant| Look {
            variant,
            size: Size::Sm,
            ..Look::default()
        };
        let on_fork = on_fork.clone();
        let fork_button = disabled(
            button(sm(Variant::Solid))
                .key(format!("{prefix}/busy/fork"))
                .child(sm(Variant::Solid).label("Fork and send"))
                .on_press_tx(move |s: &mut AppState, _: &mut Tx| fork(s, on_fork.clone())),
            sv.sending,
        );
        let force_button = disabled(
            button(sm(Variant::Outline))
                .key(format!("{prefix}/busy/force"))
                .child(sm(Variant::Outline).label("It's closed, send"))
                .on_press_tx(|s: &mut AppState, _: &mut Tx| {
                    let Some((_, id)) = following(s) else { return };
                    let text = draft(s, &id).trim().to_string();
                    send(s, text, true);
                }),
            sv.sending,
        );
        let cancel = text("Cancel")
            .key(format!("{prefix}/busy/cancel"))
            .role("button")
            .focusable(true)
            .font(ty::SMALL)
            .color(t.muted)
            .group_color(t.fg)
            .hover_group()
            .on_press_tx(|s: &mut AppState, _: &mut Tx| s.agents.session_view.busy = None);
        out.push(
            col()
                .key(format!("{prefix}/busy"))
                .role("alert")
                .w_full()
                .mb(8.0)
                .radius(15.0)
                .border(1.0, alpha(t.r#mod, 40.0))
                .fill(alpha(t.r#mod, 8.0))
                .padding(12.0)
                .child(text(busy_text(busy)).font(ty::ROW).color(t.fg).wrap())
                .child(
                    row()
                        .mt(8.0)
                        .gap(8.0)
                        .items_center()
                        .child(fork_button)
                        .child(force_button)
                        .child(el().grow(1.0))
                        .child(cancel),
                ),
        );
    }
    let queued: Vec<&str> = v
        .session
        .map(|x| {
            x.items
                .iter()
                .filter_map(|i| match i {
                    Item::User { text, queued: true, .. } => Some(text.as_str()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    if !queued.is_empty() {
        // sent while it works, taken up once its turn is over; right-aligned, at most 85% wide
        let entries = queued.into_iter().map(|q| {
            row().w_full().child(el().w_frac(0.15)).child(el().grow(1.0)).child(
                row()
                    .min_w(0.0)
                    .shrink()
                    .gap(8.0)
                    .items_start()
                    .radius(12.5)
                    .border(1.0, t.line)
                    .border_dash(4.0, 3.0)
                    .px(12.0)
                    .py(6.0)
                    .child(
                        text("Queued")
                            .font(TextStyle {
                                weight: 500.0,
                                ..ty::META
                            })
                            .color(t.muted),
                    )
                    .child(text(q).font(ty::ROW).color(t.muted).truncate().min_w(0.0).shrink()),
            )
        });
        out.push(
            col()
                .key(format!("{prefix}/queued"))
                .w_full()
                .mb(8.0)
                .gap(4.0)
                .children(entries),
        );
    }
    out
}

/// R101: the field, its notices and the pickers.
/// `chrome`: the key prefix of the composer, the same for every session; `prefix`: this session's.
pub(super) fn field(
    s: &AppState,
    cx: &mut Cx<AppState>,
    p: &mut SessionViewProps,
    chrome: &str,
    prefix: &str,
    v: &View,
) -> El {
    let sv = &s.agents.session_view;
    let id = p.id.clone();
    let blank = draft(s, &id).trim().is_empty();
    let bag = Bag::Agent(id.clone());
    let attached = !s.images.of(&bag).is_empty();
    let spent = v.session.and_then(|x| {
        let parts: Vec<String> = [
            x.context_tokens
                .filter(|n| *n != 0)
                .map(|n| format!("{} tokens", tokens(n))),
            (x.cost != 0.0).then(|| money(x.cost)),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    });
    let attach = p.attach.clone();
    let on_stop: Option<Rc<dyn Fn(&mut AppState, &mut Tx)>> = if v.running && blank {
        Some(Rc::new(|s: &mut AppState, _: &mut Tx| stop(s)))
    } else {
        None
    };
    // how the agent works, beside the send button of the field it is told what to do in
    let shown = (v.session.map(|x| (x.mode, x.model.clone(), x.effort))).or_else(|| sv.pickers.clone());
    let below = shown.map(|(mode, model, effort)| {
        agent_pickers(
            s,
            cx,
            PickersProps {
                repo: p.repo.clone(),
                mode: Some(mode),
                model: model.unwrap_or_else(|| "default".into()),
                effort: effort.unwrap_or(Effort::Default),
                on_mode: Some(Rc::new(|s: &mut AppState, _: &mut Tx, mode: Mode| change_mode(s, mode))),
                on_model: Rc::new(|s: &mut AppState, _: &mut Tx, model: String| {
                    let Some((repo, id)) = following(s) else { return };
                    act(s, async move { sloppy_agents::change_model(&repo, &id, model).await });
                }),
                on_effort: Rc::new(|s: &mut AppState, _: &mut Tx, effort: Effort| {
                    let Some((repo, id)) = following(s) else { return };
                    act(s, async move { sloppy_agents::change_effort(&repo, &id, effort).await });
                }),
                shortcut: true,
                provider: AgentProvider::Claude,
            },
        )
    });
    let input = chat_field(
        &sv.field,
        |s: &mut AppState| &mut s.agents.session_view.field,
        ChatFieldOpts {
            key: prefix.to_string(),
            placeholder: if v.running {
                "Queue a message for the agent".into()
            } else {
                "Reply".into()
            },
            hints: [
                String::new(),
                if v.running { "⌘↵ to queue" } else { "⌘↵ to send" }.into(),
            ],
            busy: sv.sending,
            action: Some("Send".into()),
            // not while j / k step through the sidebar (⌃h): a focused field would take the next j
            autofocus: s.shell.pane == crate::ui::shell::sidebar::Pane::Main,
            commands: Commands::All,
            frame: Some(composer::frame(chrome)),
            bare: true,
            on_send: Some(Rc::new(move |s: &mut AppState, _: &mut Tx, text: String| {
                let text = match &attach {
                    Some(attach) => attach(s, &text),
                    None => text,
                };
                send(s, text, false);
            })),
            on_stop,
            on_change: Some(Rc::new(move |s: &mut AppState, _: &mut Tx, text: String| {
                if text.is_empty() {
                    s.agents.drafts.remove(&id);
                } else {
                    s.agents.drafts.insert(id.clone(), text);
                }
            })),
            on_shift_tab: Some(Rc::new(|s: &mut AppState, _: &mut Tx| cycle_mode(s))),
            on_paste: Some(images::on_paste(bag.clone())),
            attached,
            trailing: Some(images::add_button(prefix, bag.clone())),
            below,
            spent,
            ..ChatFieldOpts::default()
        },
    );
    // a stream error shows in `failure` too, and why an image couldn't be added
    let failure = if sv.failure.is_empty() {
        sv.live.q.error.clone().or_else(|| s.images.failure(&bag))
    } else {
        Some(sv.failure.clone())
    };
    // the lines it's sent with, then its images, over the field
    let above = match (p.attached.take(), images::strip(s, prefix, &bag)) {
        (Some(lines), Some(images)) => Some(col().child(lines).child(images)),
        (lines, images) => lines.or(images),
    };
    composer(Composer {
        key: chrome.to_string(),
        children: vec![input],
        above,
        error: failure,
        notices: notices(s, prefix, v, &p.on_fork),
        column: p.docked,
        drop: Some((bag.clone(), s.images.over.as_ref() == Some(&bag))),
        // ⇧⇥ outside the field's text; inside it the field's `on_shift_tab` does it
        on_key: Some(Rc::new(|s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| {
            let in_field = tx.focused().is_some_and(|k| k.ends_with("#field"));
            cycles_mode(ev.key == Key::Tab, ev.mods.shift, false, in_field) && cycle_mode(s)
        })),
    })
}
