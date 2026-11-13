use super::*;

/// The width of a mono 12.5 px `0`, as D1-R111 measures it.
pub(super) fn char_px() -> f32 {
    let w = rune::text::advance(&"0".repeat(100), ty::CODE) / 100.0;
    if w > 0.0 { w } else { 7.5 }
}

pub(super) fn kind_name(k: SectionKind) -> &'static str {
    match k {
        SectionKind::Core => "core",
        SectionKind::Supporting => "supporting",
        SectionKind::Chore => "chore",
    }
}

pub(super) fn check_icon(px: f32, c: rune::Color) -> El {
    icon_sw(Icon::Check, px, c, 2.5)
}

/// Header with progress, then each kind's steps (40 §7.5 aside).
pub(super) fn aside(c: &Ctx) -> El {
    let t = t();
    let m = c.m;
    let n = m.sections.len();
    let done = m.done();
    let progress = if n == 0 { 0.0 } else { done as f32 / n as f32 };
    let full = t.radius(Radius::Full);
    let header = col()
        .w_full()
        .padding(16.0)
        .child(
            // two lines at most, "…" ending the second: a long title clipped mid-word read as a fault
            text(&m.guide.title)
                .font(ty::TITLE_S.lh(13.0 * ty::LEADING_SNUG))
                .max_lines(2)
                .color(t.fg),
        )
        .child(
            text(format!(
                "{n} sections · {} · {} ago",
                m.guide.model,
                time_ago(&m.guide.created_at, now_ms())
            ))
            .font(ty::META)
            .color(t.faint)
            .mt(4.0),
        )
        .child(
            row()
                .mt(12.0)
                .gap(8.0)
                .items_center()
                .child(
                    el().h(4.0)
                        .grow(1.0)
                        .radius(full)
                        .fill(t.line)
                        .clip_rounded(full)
                        .child(
                            el().h_full()
                                .w_frac(progress)
                                .radius(full)
                                .fill(t.accent)
                                .animate_layout(),
                        ),
                )
                .child(
                    text(format!("{done}/{n}"))
                        .font(ty::META.features(ty::TNUM))
                        .color(t.muted),
                ),
        );
    let mut nav = col().w_full().padding(8.0).gap(12.0);
    for (kind, label) in KINDS {
        let group: Vec<&GuideSection> = m.sections.iter().filter(|s| s.kind == kind).collect();
        if group.is_empty() {
            continue;
        }
        let mut list = col().w_full().child(
            text(label.to_uppercase())
                .key(format!("guide/kind/{}", kind_name(kind)))
                .font(ty::EYEBROW)
                .color(t.faint)
                .px(8.0)
                .pt(4.0)
                .pb(6.0),
        );
        for s in group {
            list = list.child(step_row(c, s));
            if !c.wide && m.listed(s) {
                list = list.child(col().w_full().pl(30.0).pb(4.0).children(file_rows(c, s)));
            }
        }
        nav = nav.child(list);
    }
    col()
        .w_full()
        .child(header)
        .child(el().h(1.0).w_full().fill(t.line))
        .child(nav)
}

/// A step in the sidebar: its number doubling as the checkbox, its title and stats, the list toggle.
pub(super) fn step_row(c: &Ctx, s: &GuideSection) -> El {
    let t = t();
    let m = c.m;
    let done = m.is_reviewed(s);
    let cnt = m.counts(s);
    let full = t.radius(Radius::Full);
    let action = if done { "Mark as not reviewed" } else { "Mark reviewed" };
    let mut check = el()
        .key(format!("guide/check/{}", s.id))
        .role("button")
        .focusable(true)
        .checked(done)
        .label(format!("{action}: {}", s.title))
        .help(action)
        .size(18.0, 18.0)
        .center()
        .mt(1.0)
        .radius(full)
        .on_press_tx(toggle_reviewed(m.mark(s, &m.groups(s), !done), s.id.clone()));
    check = if done {
        // hover opacity 0.8 ≈ a 20% wash of the canvas
        check
            .border(1.0, t.add)
            .fill(t.add)
            .hover(alpha(t.canvas, 20.0))
            .child(check_icon(10.0, t.surface))
    } else {
        // hovering shows the tick it would set
        check
            .border(1.0, t.line)
            .hover_group()
            .child(hover_border(full, t.add))
            .child(
                text(m.number(&s.id).to_string())
                    .font(NUM_10)
                    .color(t.muted)
                    .group_opacity(1.0, 0.0),
            )
            .child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .center()
                    .group_opacity(0.0, 1.0)
                    .child(check_icon(10.0, t.add)),
            )
    };

    let mut title = text(&s.title).font(ty::ROW.lh(12.5 * ty::LEADING_SNUG)).max_lines(2);
    title = if done {
        title.color(t.muted).strike(0, s.title.len(), Some(t.faint))
    } else {
        title.color(t.fg)
    };
    let mut stats = row()
        .mt(2.0)
        .gap(4.0)
        .items_center()
        .child(text(format!("+{}", cnt.additions)).font(MONO_10).color(t.add))
        .child(text(format!("\u{2212}{}", cnt.deletions)).font(MONO_10).color(t.del));
    if m.guide.earlier && s.changed {
        stats = stats.child(
            text("· changed")
                .font(MONO_10)
                .color(t.faint)
                .help("Its code changed since the guide was written"),
        );
    }
    if let Some(threads) = c.threads {
        let hunks: Vec<&str> = s.hunks.iter().map(String::as_str).collect();
        let asked = threads.in_(&hunks);
        if !asked.is_empty() {
            stats = stats.child(
                text(format!("· {} ?", asked.len()))
                    .font(MONO_10)
                    .color(t.faint)
                    .help("Questions to AI in this section"),
            );
            if asked.iter().any(|q| threads.live.contains_key(&q.id)) {
                stats = stats.child(
                    el().size(6.0, 6.0)
                        .radius(3.0)
                        .fill(t.ink)
                        .looping(LoopSpec::opacity(1.2, 0.0, 0.25, 1.0)),
                );
            }
        }
    }
    let id = s.id.clone();
    let link = col()
        .key(format!("guide/link/{}", s.id))
        .role("link")
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .child(title)
        .child(stats)
        .on_press_tx(move |s: &mut AppState, tx: &mut Tx| go_to(s, tx, &id, false));

    let r = t.radius(Radius::Calc {
        base: Box::new(Radius::Xxl),
        minus: 8.0,
    });
    let mut out = row()
        .key(format!("guide/step/{}", s.id))
        .w_full()
        .items_start()
        .gap(10.0)
        .radius(r)
        .px(8.0)
        .py(6.0);
    out = if c.reading == Some(s.id.as_str()) {
        out.fill(t.subtle).child(
            el().key(format!("guide/here/{}", s.id))
                .pin(Some(0.0), Some(6.0), None, Some(6.0))
                .w(2.0)
                .radius(1.0)
                .fill(t.accent),
        )
    } else {
        out.hover(t.subtle)
    };
    out = out.child(check).child(link);
    if !c.wide {
        let listed = m.listed(s);
        let (key, id) = (lists_key(&m.key), s.id.clone());
        out = out.child(
            el().key(format!("guide/list/{}", s.id))
                .role("button")
                .focusable(true)
                .expanded(listed)
                .label(format!(
                    "{} the files of {}",
                    if listed { "Hide" } else { "Show" },
                    s.title
                ))
                .help(if listed { "Hide its files" } else { "Show its files" })
                .size(18.0, 18.0)
                .center()
                .mt(1.0)
                .radius(full)
                .hover(t.line)
                .hover_group()
                .child(
                    icon(Icon::ChevronDown, 12.0, t.faint)
                        .group_color(t.fg)
                        .rotate(if listed { 0.0 } else { -PI / 2.0 }),
                )
                .on_press(move |s: &mut AppState| {
                    let prefs = s.guide.view.prefs();
                    let mut lists: BTreeMap<String, bool> = prefs.get(&key).unwrap_or_default();
                    lists.insert(id.clone(), !listed);
                    prefs.set(&key, &lists);
                }),
        );
    }
    out
}

/// The progress, then each step's number to jump to it, reviewed ones ticked (40 §7.5 rail).
pub(super) fn rail(c: &Ctx) -> El {
    let t = t();
    let m = c.m;
    let (n, done) = (m.sections.len(), m.done());
    let full = t.radius(Radius::Full);
    let mut out = col().items_center().gap(4.0).child(rail_tip(
        SIZE_KEY,
        "guide/rail/progress",
        &format!("{done} of {n} reviewed"),
        text(format!("{done}/{n}"))
            .font(TextStyle::new(10.0, 400.0).features(ty::TNUM).lh(15.0))
            .color(t.muted)
            .pb(4.0),
    ));
    for (kind, label) in KINDS {
        let group: Vec<&GuideSection> = m.sections.iter().filter(|s| s.kind == kind).collect();
        if group.is_empty() {
            continue;
        }
        out = out.child(rail_tip(
            SIZE_KEY,
            &format!("guide/rail/kind/{}", kind_name(kind)),
            label,
            el().w(16.0).h(1.0).my(4.0).fill(t.line),
        ));
        for s in group {
            let done = m.is_reviewed(s);
            let here = c.reading == Some(s.id.as_str());
            let id = s.id.clone();
            let mut b = el()
                .role("button")
                .focusable(true)
                .label(&s.title)
                .size(18.0, 18.0)
                .center()
                .radius(full)
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| go_to(s, tx, &id, false));
            let number = text(m.number(&s.id).to_string()).font(NUM_10);
            b = if done {
                b.border(1.0, t.add)
                    .fill(t.add)
                    .hover(alpha(t.canvas, 20.0))
                    .child(check_icon(10.0, t.surface))
            } else if here {
                b.border(1.0, t.muted).fill(t.subtle).child(number.color(t.fg))
            } else {
                b.border(1.0, t.line)
                    .hover_group()
                    .child(hover_border(full, t.muted))
                    .child(number.color(t.muted).group_color(t.fg))
            };
            out = out.child(rail_tip(SIZE_KEY, &format!("guide/rail/{}", s.id), &s.title, b));
        }
    }
    out
}
