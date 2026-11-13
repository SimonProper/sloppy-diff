use super::*;

/// The guide's title and summary, the j/k hint, and the band of a guide written for an earlier version.
pub(crate) fn intro(c: &Ctx, on_regenerate: &Action) -> El {
    let t = t();
    let g = c.m.guide;
    let r = t.radius(Radius::Xxl);
    let mut card = col()
        .key("intro")
        .w_full()
        .max_w(c.cap())
        .self_center()
        .radius(r)
        .border(1.0, t.line)
        .fill(t.surface)
        .clip_rounded(r);
    if g.earlier {
        let mut band = row()
            .w_full()
            .flex_wrap()
            .items_center()
            .gaps(4.0, 8.0)
            .px(20.0)
            .py(8.0)
            .fill(t.subtle)
            .child(icon(Icon::History, 14.0, t.faint))
            .child(
                text("Written for an earlier version of this branch.")
                    .font(MEDIUM_12)
                    .color(t.fg),
            );
        if g.changed > 0 {
            band = band.child(
                text(format!(
                    " {} {} changed since, their descriptions may be out of date.",
                    g.changed,
                    if g.changed == 1 { "step has" } else { "steps have" }
                ))
                .font(ty::UI)
                .color(t.muted),
            );
        }
        let look = Look {
            size: Size::Sm,
            ..Look::default()
        };
        let regenerate = on_regenerate.clone();
        band = band.child(el().grow(1.0)).child(
            button(look)
                .key("guide/regenerate")
                .child(look.label("Regenerate").font(TextStyle {
                    weight: 500.0,
                    ..look.font()
                }))
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| regenerate(s, tx)),
        );
        card = card.child(band).child(el().h(1.0).w_full().fill(t.line));
    }
    let kbd = |k: &str| {
        el().radius(t.radius(Radius::Sm))
            .border(1.0, t.line)
            .px(4.0)
            .child(text(k).font(MONO_10).color(t.muted))
    };
    card.child(
        col()
            .w_full()
            .padding(20.0)
            .child(text(&g.title).font(ty::PAGE_TITLE).color(t.fg))
            .child(col().w_full().mt(8.0).child(prose(&g.summary)))
            .child(
                row()
                    .mt(16.0)
                    .gap(6.0)
                    .items_center()
                    .child(text("Use").font(ty::META).color(t.faint))
                    .child(kbd("j"))
                    .child(kbd("k"))
                    .child(text("to move between sections.").font(ty::META).color(t.faint)),
            ),
    )
}

/// Model-written Markdown through D5's widget.
pub(super) fn prose(md: &str) -> El {
    markdown(
        &model_markdown(md),
        MarkdownOpts {
            highlight: true,
            selectable: true,
            base_size: Some(13.5),
            ..MarkdownOpts::default()
        },
    )
}

/// Wide: what the step is about in a column of its own, staying beside its diffs.
pub(crate) fn step_column(c: &Ctx, s: &GuideSection, done: bool) -> El {
    let t = t();
    let n = c.m.sections.len();
    col()
        .key(format!("col-{}", s.id))
        .w(448.0)
        .gap(12.0)
        .pb(4.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(
                    text(format!("{:02} / {n:02}", c.m.number(&s.id)))
                        .font(ty::META.features(ty::TNUM))
                        .color(t.faint),
                )
                .child(el().grow(1.0))
                .children(badges(c, s)),
        )
        .child(
            text(&s.title)
                .font(ty::SECTION)
                .color(if done { t.muted } else { t.fg }),
        )
        .child(description(s))
        .child(col().w_full().children(file_rows(c, s)))
        .child(row().child(review_button(c, s, done)))
}

/// Narrow: the step's title bar, a card floating over the diffs that opens down for the description. Only the
/// `overlay` copy over the top of the rows offers the description: it's the one shown once that has scrolled away.
pub(crate) fn step_bar(c: &Ctx, s: &GuideSection, done: bool, overlay: bool) -> El {
    let t = t();
    let id = s.id.clone();
    let open = overlay && c.described == Some(s.id.as_str());
    let mut line = row()
        .h(40.0)
        .px(8.0)
        .gap(10.0)
        .items_center()
        .child(
            el().size(24.0, 24.0)
                .center()
                .radius(t.radius(Radius::Full))
                .border(1.0, t.line)
                .child(text(c.m.number(&s.id).to_string()).font(NUM_11).color(t.muted)),
        )
        .child({
            // back to the top of the step, for the description in place
            let id = id.clone();
            el().role("button")
                .focusable(true)
                .min_w(0.0)
                .shrink()
                .help(&s.title)
                .child(
                    text(&s.title)
                        .font(ty::STEP_TITLE)
                        .color(if done { t.muted } else { t.fg })
                        .truncate(),
                )
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| go_to(s, tx, &id, true))
        });
    if overlay && c.past.contains(&s.id) {
        let look = Look {
            variant: Variant::Ghost,
            size: Size::Sm,
            icon: true,
            pressed: open,
        };
        let (enter, press) = (id.clone(), id.clone());
        line = line.child(
            button(look)
                .key(format!("guide/info/{}", s.id))
                .expanded(open)
                .label(format!("Show the description of {}", s.title))
                .help("Show what this step is about")
                .child(look.icon(Icon::ChevronDown, 14.0).rotate(if open { PI } else { 0.0 }))
                // hover intent: open after 120 ms; a pass shorter than that never opens
                .hover_delays(Duration::from_millis(120), Duration::from_millis(200))
                .on_hover_change(move |s: &mut AppState, inside, _: &mut Tx| {
                    if inside {
                        let st = &mut s.guide.view;
                        st.described = Some(enter.clone());
                        st.by_hover = true;
                    }
                })
                .on_press(move |s: &mut AppState| {
                    let st = &mut s.guide.view;
                    st.described = if st.described.as_deref() == Some(press.as_str()) && !st.by_hover {
                        None
                    } else {
                        Some(press.clone())
                    };
                    st.by_hover = false;
                }),
        );
    }
    line = line
        .child(el().grow(1.0))
        .children(badges(c, s))
        .child(review_button(c, s, done));
    let r = t.radius(Radius::Xxl);
    let mut card = col().w_full().radius(r).border(1.0, t.line).fill(t.surface).child(line);
    card = depth(card, if open { Depth::Float } else { Depth::Card });
    if open {
        let tall = rune::memo::layout_size(ROWS).map_or(480.0, |v| v[1] * 0.6);
        card = card.child(
            col()
                .key(format!("{}-described", s.id))
                .w_full()
                .max_h(tall)
                .scroll(ScrollSpec { stick_bottom: false })
                .pr(16.0)
                .pb(16.0)
                .pl(43.0)
                .child(description(s)),
        );
    }
    // leaving the open card closes it after 200 ms; coming back in time keeps it
    let leave = id.clone();
    card = card
        .hover_delays(Duration::ZERO, Duration::from_millis(200))
        .on_hover_change(move |s: &mut AppState, inside, _: &mut Tx| {
            let st = &mut s.guide.view;
            if !inside && st.described.as_deref() == Some(leave.as_str()) {
                st.described = None;
            }
        });
    row()
        .w_full()
        .h(48.0)
        .fill(t.canvas)
        // the card floats over the diffs, so opening it doesn't grow the bar
        .child(el().w_full().h_full().max_w(c.cap()).self_center().child(card.pin(
            Some(0.0),
            Some(0.0),
            Some(0.0),
            None,
        )))
}

/// The `changed` badge and the kind chip.
pub(super) fn badges(c: &Ctx, s: &GuideSection) -> Vec<El> {
    let t = t();
    let mut out = Vec::new();
    if c.m.guide.earlier && s.changed {
        out.push(
            el().radius(t.radius(Radius::Sm))
                .border(1.0, t.line)
                .px(4.0)
                .help("Its code changed since the guide was written, the description may be out of date")
                .child(
                    text("changed")
                        .font(TextStyle::new(10.0, 500.0).lh(15.0))
                        .color(t.muted),
                ),
        );
    }
    let chip = el().radius(t.radius(Radius::Md)).px(6.0).py(2.0);
    let (chip, color) = match s.kind {
        SectionKind::Core => (chip.fill(alpha(t.accent, 10.0)), t.accent),
        SectionKind::Supporting => (chip.fill(t.subtle), t.muted),
        SectionKind::Chore => (chip, t.faint),
    };
    out.push(
        chip.child(
            text(kind_name(s.kind))
                .font(TextStyle::new(10.5, 500.0).lh(15.75))
                .color(color),
        ),
    );
    out
}

pub(super) fn review_button(c: &Ctx, s: &GuideSection, done: bool) -> El {
    let t = t();
    let m = c.m;
    let full = t.radius(Radius::Full);
    let (border, fill, fg) = if done {
        (alpha(t.add, 40.0), alpha(t.add, 10.0), t.add)
    } else {
        (t.line, t.surface, t.muted)
    };
    let mut b = depth(
        row()
            .key(format!("guide/review/{}", s.id))
            .role("button")
            .focusable(true)
            .h(28.0)
            .radius(full)
            .px(10.0)
            .gap(6.0)
            .items_center()
            .border(1.0, border)
            .fill(fill),
        Depth::Raised,
    );
    let mut tick = icon_sw(Icon::Check, 12.0, fg, 2.0);
    let mut label = text(if done { "Reviewed" } else { "Mark reviewed" })
        .font(MEDIUM_12)
        .color(fg);
    if !done {
        b = b.hover_group().child(hover_border(full, t.muted));
        tick = tick.group_color(t.fg);
        label = label.group_color(t.fg);
    }
    b.child(tick)
        .child(label)
        .on_press_tx(toggle_reviewed(m.mark(s, &m.groups(s), !done), s.id.clone()))
}

/// The rationale, and the commits it's from.
pub(crate) fn description(s: &GuideSection) -> El {
    let t = t();
    let mut out = col()
        .w_full()
        .child(col().w_full().max_w(768.0).child(prose(&s.rationale)));
    if !s.commits.is_empty() {
        out = out.child(
            row()
                .mt(8.0)
                .flex_wrap()
                .gap(6.0)
                .items_center()
                .child(text("from").font(ty::META).color(t.faint))
                .children(s.commits.iter().map(|sha| {
                    el().radius(t.radius(Radius::Sm))
                        .fill(t.subtle)
                        .px(4.0)
                        .child(text(sha).font(MONO_10).color(t.accent))
                })),
        );
    }
    out
}

/// A step's files, to jump to one in it and tick it reviewed.
pub(super) fn file_rows(c: &Ctx, s: &GuideSection) -> Vec<El> {
    let t = t();
    let m = c.m;
    m.groups(s)
        .into_iter()
        .map(|g| {
            let done = m.is_file_reviewed(s, &g);
            let path = display_path(g.file);
            let target = anchor(&s.id, &g.file.id);
            let mut out = row()
                .key(format!("guide/file/{}/{}", s.id, g.file.id))
                .w_full()
                .h(24.0)
                .gap(6.0)
                .items_center()
                .radius(t.radius(Radius::Md))
                .px(6.0)
                .hover(t.subtle)
                .child(status_badge(g.file.status))
                .child({
                    let target = target.clone();
                    el().role("link")
                        .focusable(true)
                        .grow(1.0)
                        .min_w(0.0)
                        .hover_group()
                        .help(path)
                        .child(
                            text(split_path(path).1)
                                .font(MONO_11)
                                .color(if done { t.faint } else { t.muted })
                                .group_color(t.fg)
                                .truncate_head(),
                        )
                        .on_press_tx(move |s: &mut AppState, tx: &mut Tx| go_to_file(s, tx, &target))
                });
            let (k, n) = (g.ids.len(), g.file.hunks.len());
            if k < n {
                out = out.child(
                    text(format!("{k}/{n}"))
                        .font(MONO_10)
                        .color(t.faint)
                        .help(format!("{k} of the file's {n} hunks are in this step")),
                );
            }
            for step in m.also(s, g.file) {
                let target = step.target.clone();
                out = out.child(step_chip(&step, move |s: &mut AppState, tx: &mut Tx| {
                    go_to_file(s, tx, &target)
                }));
            }
            let action = if done { "Mark as not reviewed" } else { "Mark reviewed" };
            let mark = m.mark(s, std::slice::from_ref(&g), !done);
            out.child(
                el().key(format!("guide/file-check/{}/{}", s.id, g.file.id))
                    .role("button")
                    .focusable(true)
                    .checked(done)
                    .label(format!("{action}: {path}"))
                    .help(action)
                    .size(16.0, 16.0)
                    .center()
                    .radius(t.radius(Radius::Sm))
                    .hover_group()
                    .child(
                        check_icon(12.0, if done { t.add } else { t.line }).group_color(if done {
                            alpha(t.add, 80.0)
                        } else {
                            t.muted
                        }),
                    )
                    .on_press(move |s: &mut AppState| apply(s, &mark)),
            )
        })
        .collect()
}
