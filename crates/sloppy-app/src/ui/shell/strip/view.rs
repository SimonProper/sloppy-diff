use super::*;

// ---- view (§7.2) ----

/// The strip as last drawn, for the frames before a route's data answers (no unmount, no replay). Its place is
/// the last page's, not the one loading, so it remembers nothing: else the new page's address would become the
/// old tab's last place (a PR tab opening the Agents page you went to from it).
pub fn held_strip(s: &AppState, cx: &Cx<AppState>, fetch: bool) -> Option<El> {
    let held = s.shell.strip.shown.borrow().clone()?;
    Some(worktree_strip(
        s,
        cx,
        s.shell.bridge(),
        &held.main,
        &held.place,
        fetch,
        false,
    ))
}

/// The window title bar: worktree / PR tabs (D1-R94..R103). `remembering`: the page shown is at `place`, so it's
/// where its tab was last (D1-R97) and what the tabs open or keep.
pub fn worktree_strip(
    s: &AppState,
    cx: &Cx<AppState>,
    b: &Bridge<AppState>,
    main: &str,
    place: &Place,
    fetch: bool,
    remembering: bool,
) -> El {
    let shown = Rc::new(Shown {
        main: main.to_string(),
        place: place.clone(),
        href: s.shell.location().to_href(),
    });
    *s.shell.strip.shown.borrow_mut() = Some((*shown).clone());
    let mut v = Strip::of(s, main, place);
    if remembering && remember(s, &v) {
        v = Strip::of(s, main, place);
    }
    let th = t();
    let st = &s.shell.strip;
    let choosing = st.choosing;
    let wide = rune::memo::layout_size("root").is_some_and(|z| z[0] >= 1351.0);

    // the drag groups: the keys other than main, worktrees and PRs each among their own
    let group_of = |key: &str| -> Vec<String> {
        let pr = key.starts_with('#');
        v.keys
            .iter()
            .filter(|k| *k != main && k.starts_with('#') == pr)
            .cloned()
            .collect()
    };
    let tabs: Vec<El> = v
        .keys
        .iter()
        .map(|key| {
            let tab = tab(&v, &shown, key);
            if key == main {
                return tab;
            }
            let group = Rc::new(group_of(key));
            let rects: Rc<Vec<[f32; 4]>> =
                Rc::new(group.iter().filter_map(|k| rune::memo::layout(&tab_key(k))).collect());
            let i = group.iter().position(|k| k == key).unwrap_or(0);
            let (dx, lifted, instant) = match &st.dragging {
                Some(g) if g.key == *key => (g.dx, true, !g.released),
                Some(g) if group.contains(&g.key) => (shift(g, i), false, false),
                _ => (0.0, false, false),
            };
            let k = key.clone();
            let tab = tab
                .offset(dx, 0.0)
                .on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| drag(s, d, tx, &k, &group, &rects));
            let tab = if instant {
                tab.offset_motion(Anim::INSTANT)
            } else {
                tab.offset_motion(TW_150_OUT)
            };
            if lifted { tab.raise() } else { tab }
        })
        .collect();

    let n = v.keys.len();
    let here = v.here.clone();
    // overflowing, an edge with tabs past it fades out instead of cutting one (the old app clipped hard)
    let scroller = row()
        .key(TABS)
        .min_w(0.0)
        .shrink()
        .scroll_x()
        .scroll_edge_fade(24.0)
        .child(
            // D1-R102: the tab on screen stays in sight when the tabs change
            row()
                .gap(2.0)
                .items_center()
                .children(tabs)
                .on_layout_tx(move |s: &mut AppState, _, tx: &mut Tx| {
                    if s.shell.strip.revealed == n {
                        return tx.live_only();
                    }
                    s.shell.strip.revealed = n;
                    tx.scroll_into_view_in(TABS, tab_key(&here));
                }),
        );

    let prs_on = v.here == "prs";
    let count = v.prs.flatten().map_or(0, <[PrSummary]>::len);
    // ⌘0: the pill left of tab 1, as tab 0
    let to_prs = Action::new("strip.prs", "Pull requests", {
        let shown = shown.clone();
        move |s, tx| {
            s.shell.pane = crate::ui::shell::sidebar::Pane::Main;
            go(s, tx, &shown, "prs")
        }
    })
    .keys(&["mod+0"])
    .when(move |_| !prs_on);
    let prs_button = pill(prs_on, false)
        .key("strip-prs")
        .help(to_prs.tooltip(s))
        .on_press_tx({
            let shown = shown.clone();
            move |s: &mut AppState, tx: &mut Tx| go(s, tx, &shown, "prs")
        })
        .child(ink(text("Pull requests").font(ty::ROW), prs_on))
        .children((count > 0).then(|| text(count.to_string()).font(ty::ROW.features(ty::TNUM)).color(th.faint)));

    let divider = || el().w(1.0).h(20.0).mx(6.0).fill(th.line);
    // while the chooser is open a press on the bar closes it, rather than dragging the window
    let drag_region = |e: El| if choosing { e } else { e.window_drag() };
    let feed_main = main.to_string();
    let feed = el()
        .key(format!("strip-feed:{main}:{fetch}"))
        .a11y_hidden()
        .on_layout_tx(move |s: &mut AppState, _, tx: &mut Tx| {
            let b = s.shell.bridge().clone();
            follow(s, &b, &feed_main, fetch);
            tx.live_only();
        });

    let bar = row()
        .key("title-bar")
        .w_full()
        .h(48.0)
        .items_center()
        .gap(4.0)
        // macOS: room for the traffic lights. POST-V1(PV3): the Windows caption buttons and drag regions
        .pl(TITLE_BAR_INSET_MAC)
        .pr(space::EDGE)
        .child(feed)
        .child(logo())
        .child(repo_button(s, b, main))
        .child(divider())
        .child(prs_button)
        .child(divider())
        .child(scroller)
        .child(chooser(s, &v, &shown))
        // room to drag the window by, however many tabs there are
        .child(drag_region(el().grow(1.0).min_w(40.0)))
        .child(theme_toggle(
            s,
            cx,
            (|s: &AppState| &s.theme, |s: &mut AppState| &mut s.theme),
            Rc::new(customize),
        ))
        // border-b: a 1 px rule over the bottom edge
        .child(el().pin(Some(0.0), None, Some(0.0), Some(0.0)).h(1.0).fill(th.line));
    s.actions.attach((1..=9).map(|n| {
        let key = if n == 9 { v.keys.last() } else { v.keys.get(n - 1) };
        let name = key.map(|k| v.name_of(k)).unwrap_or_default();
        go_to_tab(n, key.cloned().unwrap_or_default(), &name, key.map(|_| shown.clone()))
    }));
    s.actions.attach(tab_steps(&v.keys, &v.here, shown.clone()));
    s.actions.attach([to_prs]);
    depth(drag_region(bar), Depth::Strip)
}

/// ThemeToggle's "Customize": the /theme route.
pub(super) fn customize(s: &mut AppState, tx: &mut Tx) {
    let b = s.shell.bridge().clone();
    s.shell.navigate(Location::new(Route::Theme), Nav::default(), &b, tx);
}

/// What a tab of the dragged one's group slides by (D1-R99 step 3).
pub(super) fn shift(g: &DragState, i: usize) -> f32 {
    let (from, to) = (g.from, g.to);
    if from < to && i > from && i <= to {
        -g.room
    } else if to < from && i >= to && i < from {
        g.room
    } else {
        0.0
    }
}

/// The pill of tabs and the PR button: 32 tall, full radius, 1 px border, px 12, gap 6.
pub(super) fn pill(on: bool, tab: bool) -> El {
    let th = t();
    let e = row()
        .h(32.0)
        .items_center()
        .gap(6.0)
        .px(12.0)
        .radius(th.radius(Radius::Full))
        .role("button")
        .focusable(true)
        .hover_group()
        .border(1.0, if on { th.line } else { Color::TRANSPARENT });
    // tabs give way before they scroll
    let e = if tab { e.shrink().min_w(80.0) } else { e };
    if on {
        depth(e.fill(th.surface), Depth::Raised)
    } else {
        e.hover(th.subtle)
    }
}

/// A pill's text: `fg` when on, else `muted` turning `fg` under the pointer.
pub(super) fn ink(e: El, on: bool) -> El {
    let th = t();
    if on {
        e.color(th.fg)
    } else {
        e.color(th.muted).group_color(th.fg)
    }
}

/// The signal's colour (its class token's).
pub(super) fn tint(class: &str) -> Color {
    let th = t();
    match class {
        "bg-mod" => th.r#mod,
        "bg-del" => th.del,
        "bg-muted/50" => alpha(th.muted, 50.0),
        _ => th.accent,
    }
}

/// A session's status: a 12 px check or a 6 px dot, labelled `"{title}:"`.
pub(super) fn status(s: Option<&SessionSummary>) -> Option<El> {
    let sig = signal(s?);
    let glyph = match sig.glyph {
        Glyph::Check => icon(Icon::Check, 12.0, tint(sig.class_token)),
        Glyph::Dot => {
            let dot = el()
                .size(6.0, 6.0)
                .radius(t().radius(Radius::Full))
                .fill(tint(sig.class_token));
            if sig.class_token.contains("animate-pulse") {
                dot.looping(PULSE)
            } else {
                dot
            }
        }
    };
    Some(row().role("img").label(format!("{}:", sig.title)).child(glyph))
}

/// Text in `font` and `color`, truncated, at most `max` wide; italic for a preview.
pub(super) fn line(s: impl Into<String>, font: TextStyle, color: Color, max: Option<f32>, italic: bool) -> El {
    let s = s.into();
    let e = if italic {
        let len = s.len();
        rich(s, vec![Span::new(0, len).italic()])
    } else {
        text(s)
    };
    let e = e.font(font).color(color).truncate().min_w(0.0).shrink();
    match max {
        Some(w) => e.max_w(w),
        None => e,
    }
}

/// `+a −r` (U+2212), when either is non-zero.
pub(super) fn stat(t: &WorktreeStatus, font: TextStyle, color: Color) -> Option<El> {
    let (a, r) = (t.sync.added, t.sync.removed);
    (a > 0 || r > 0).then(|| text(format!("+{a} −{r}")).font(font.features(ty::TNUM)).color(color))
}

pub(super) fn mono(px: f32) -> TextStyle {
    TextStyle::new(px, 400.0).mono()
}

/// One tab: a PR's (`#n`), the main checkout's, or a worktree's (§7.2).
pub(super) fn tab(v: &Strip, shown: &Rc<Shown>, key: &str) -> El {
    let th = t();
    let on = key == v.here;
    let go_to = {
        let (shown, key) = (shown.clone(), key.to_string());
        move |s: &mut AppState, tx: &mut Tx| {
            // the press that ended a drag isn't a click
            if !std::mem::take(&mut s.shell.strip.dragged) {
                go(s, tx, &shown, &key);
            }
        }
    };
    let base = pill(on, true).key(tab_key(key)).on_press_tx(go_to);
    if let Some(n) = number_of(key) {
        // dashed, nothing to run in it: no worktree behind it; the preview in italics
        let pr = v.list().iter().find(|p| p.number == n);
        let preview = v.tabs.as_ref().is_some_and(|t| t.preview == Some(n));
        let name = pr.map_or_else(|| format!("#{n}"), |p| format!("#{n} {}", p.title));
        let keep_hint = if preview { ". Double-click to keep the tab" } else { "" };
        let border = if on { th.line } else { alpha(th.faint, 60.0) };
        let keeper = shown.clone();
        return base
            .border(1.0, border)
            .border_dash(3.0, 3.0)
            .help(format!("{name}, not checked out{keep_hint}{}", v.shortcut(key)))
            .on_double_press(move |s: &mut AppState| keep(s, &keeper, n))
            .child(line(format!("#{n}"), mono(11.5), th.faint, None, preview))
            .children(pr.map(|p| ink(line(p.title.clone(), ty::ROW, th.muted, Some(160.0), preview), on)))
            .child(closer(shown, on, &format!("#{n}"), key));
    }
    let tree = v.tree_at(key);
    let loud = tree.and_then(|t| loudest(&t.tree.sessions));
    let name = tree.map_or_else(|| key.rsplit('/').next().unwrap_or(key).to_string(), label);
    if key == v.main {
        // the main checkout's, always first and always there
        return base
            .help(format!("{key}, the main checkout{}", v.shortcut(key)))
            .children(status(loud))
            .child(ink(line(name, mono(12.0), th.muted, None, false), on));
    }
    let name_el = if !on && loud.is_some_and(|l| l.unread || l.waiting) {
        line(
            name.clone(),
            TextStyle::new(12.0, 500.0).mono(),
            th.fg,
            Some(176.0),
            false,
        )
    } else {
        ink(line(name.clone(), mono(12.0), th.muted, Some(176.0), false), on)
    };
    let linked = tree.and_then(|t| linked_pr(&t.tree, v.list()));
    base.help(format!("{key}{}", v.shortcut(key)))
        .children(status(loud))
        .child(name_el)
        .children(linked.map(|p| text(format!("#{}", p.number)).font(mono(11.0)).color(th.faint)))
        .children(tree.and_then(|t| stat(t, mono(10.5), th.faint)))
        .child(closer(shown, on, &name, key))
}

/// The tab's ×: on the tab you're on, on the others while hovered.
pub(super) fn closer(shown: &Rc<Shown>, on: bool, name: &str, key: &str) -> El {
    let th = t();
    let (shown, k) = (shown.clone(), key.to_string());
    let e = el()
        .key(keyed("strip-close", key))
        .size(20.0, 20.0)
        .mr(-6.0)
        .center()
        .radius(th.radius(Radius::Full))
        .role("button")
        .focusable(true)
        .hover_group()
        .hover(th.subtle)
        .label(format!("Close the tab of {name}"))
        .help(if on {
            "Close the tab, the worktree stays  ⌘W"
        } else {
            "Close the tab, the worktree stays"
        })
        .on_press_tx(move |s: &mut AppState, tx: &mut Tx| close(s, tx, &shown, &k))
        .child(icon(Icon::Close, 10.0, th.faint).group_color(th.fg));
    // ponytail: no keyboard-focus reveal on the others (`focus-visible`); Rune's group opacity is hover-only
    if on { e } else { e.group_opacity(0.0, 1.0) }
}

/// The "All worktrees" chooser: the open ones in their tabs' order, then the rest (§7.2).
pub(super) fn chooser(s: &AppState, v: &Strip, shown: &Rc<Shown>) -> El {
    let th = t();
    let choosing = s.shell.strip.choosing;
    let trees = v.trees.unwrap_or(&[]);
    // the worktrees without a tab, and what their agents are up to (D1-R103)
    let others: Vec<WorktreeStatus> = trees
        .iter()
        .filter(|t| !v.keys.contains(&t.tree.path))
        .cloned()
        .collect();
    let unseen: Vec<&SessionSummary> = others.iter().filter_map(|t| loudest(&t.tree.sessions)).collect();
    let needing = unseen.iter().filter(|s| s.waiting).count();
    let done = unseen.iter().filter(|s| !s.waiting && s.unread).count();

    let set_open = Rc::new(|s: &mut AppState, _: &mut Tx, open: bool| s.shell.strip.choosing = open);
    let mut props = PopoverProps::new("strip-chooser", choosing, set_open);
    props.panel = popover_panel().w(416.0).padding(4.0);
    let trigger = |_: TriggerProps| {
        let color = if choosing { th.fg } else { th.muted };
        let badge = (needing > 0 || done > 0).then(|| {
            let (n, fill, help) = if needing > 0 {
                (needing, th.r#mod, format!("{needing} without a tab need you"))
            } else {
                (done, th.muted, format!("{done} without a tab done, not looked at yet"))
            };
            row()
                .key("strip-chooser-badge")
                .h(16.0)
                .min_w(16.0)
                .px(4.0)
                .center()
                .radius(th.radius(Radius::Full))
                .fill(fill)
                .help(help)
                .child(text(n.to_string()).font(ty::TINY.features(ty::TNUM)).color(th.surface))
        });
        let need = if needing > 0 {
            format!(", {needing} without a tab need you")
        } else {
            String::new()
        };
        let e = row()
            .h(32.0)
            .px(8.0)
            .gap(4.0)
            .items_center()
            .radius(th.radius(Radius::Full))
            .role("button")
            .focusable(true)
            .hover_group()
            .help("All worktrees")
            .label(format!("All worktrees{need}"))
            .child(icon_sw(Icon::ChevronDown, 14.0, color, 1.75).group_color(th.fg))
            .children(badge);
        if choosing {
            e.fill(th.subtle)
        } else {
            e.hover(th.subtle)
        }
    };
    let body = || {
        let open: Vec<&WorktreeStatus> = v.keys.iter().filter_map(|k| v.tree_at(k)).collect();
        let order = v.tabs.as_ref().map(|t| t.order.clone()).unwrap_or_default();
        let rest = ordered(&others, &order);
        let section = |title: &str, list: Vec<&WorktreeStatus>| -> Vec<El> {
            if list.is_empty() {
                return Vec::new();
            }
            let heading = text(title.to_uppercase())
                .font(ty::EYEBROW)
                .color(th.faint)
                .px(12.0)
                .pt(8.0)
                .pb(4.0);
            std::iter::once(heading)
                .chain(list.into_iter().map(|t| choice(v, shown, t)))
                .collect()
        };
        let link = |label: &str| {
            row()
                .h(28.0)
                .px(12.0)
                .items_center()
                .radius(th.radius(Radius::Full))
                .role("button")
                .focusable(true)
                .hover_group()
                .hover(th.subtle)
                .child(ink(text(label).font(ty::UI), false))
        };
        let new_main = v.main.to_string();
        let shown = shown.clone();
        let footer =
            row()
                .mt(4.0)
                .gap(4.0)
                .padding(4.0)
                .pt(8.0)
                .child(el().pin(Some(0.0), Some(0.0), Some(0.0), None).h(1.0).fill(th.line))
                .child(link("New worktree").key("strip-new-worktree").on_press_tx(
                    move |s: &mut AppState, tx: &mut Tx| {
                        s.shell.strip.choosing = false;
                        let mut to = Location::new(Route::Agents);
                        to.set("repo", &new_main);
                        to.set("new", "");
                        let b = s.shell.bridge().clone();
                        s.shell.navigate(to, Nav::default(), &b, tx);
                    },
                ))
                .child(
                    link("Pull requests")
                        .key("strip-chooser-prs")
                        .on_press_tx(move |s: &mut AppState, tx: &mut Tx| go(s, tx, &shown, "prs")),
                );
        col()
            .w_full()
            .children(section("Open", open))
            .children(section("Not in a tab", rest))
            .child(footer)
    };
    popover(props, trigger, body)
}

/// A chooser row: status, label, `#n`, what its agent or PR is, then ↑ ↓ and `+a −r`.
pub(super) fn choice(v: &Strip, shown: &Rc<Shown>, t: &WorktreeStatus) -> El {
    let th = crate::ui::visual::t();
    let loud = loudest(&t.tree.sessions);
    let linked = linked_pr(&t.tree, v.list());
    let subtitle = match (loud, linked) {
        (Some(l), _) => Some(format!("{} · {}", l.title, signal(l).title.to_lowercase())),
        (None, Some(p)) => Some(p.title.clone()),
        (None, None) => None,
    };
    let ahead = t.sync.ahead.filter(|&n| n > 0).map(|n| format!("↑{n}"));
    let behind = t.sync.behind.filter(|&n| n > 0).map(|n| format!("↓{n}"));
    let path = t.tree.path.clone();
    let shown = shown.clone();
    let e = row()
        .key(keyed("strip-choice", &path))
        .w_full()
        .px(12.0)
        .py(6.0)
        .gap(8.0)
        .items_center()
        .radius(th.radius(Radius::Xl))
        .role("button")
        .focusable(true)
        .help(path.clone())
        .on_press_tx(move |s: &mut AppState, tx: &mut Tx| go(s, tx, &shown, &path))
        .child(el().size(12.0, 12.0).center().children(status(loud)))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    row()
                        .gap(6.0)
                        .items_center()
                        .child(line(label(t), mono(12.0), th.fg, None, false))
                        .children(linked.map(|p| text(format!("#{}", p.number)).font(mono(11.0)).color(th.faint))),
                )
                .children(subtitle.map(|s| line(s, ty::META, th.muted, None, false))),
        )
        .child(
            row()
                .gap(6.0)
                .items_center()
                .children(
                    ahead
                        .into_iter()
                        .chain(behind)
                        .map(|s| text(s).font(mono(11.0)).color(th.muted)),
                )
                .children(stat(t, mono(11.0), th.muted)),
        );
    if t.tree.path == v.here {
        e.fill(th.subtle)
    } else {
        e.hover(th.subtle)
    }
}
