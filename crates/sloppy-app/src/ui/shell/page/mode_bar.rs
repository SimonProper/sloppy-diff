use super::*;

// ---- mode bar (§7.3)

/// A compact RefPicker over the page's refs; `on_select` sets `param`.
pub(super) fn refs(d: &Derived, label: &str, value: &str, fallback: &str, param: &'static str) -> RefPickerProps {
    RefPickerProps {
        label: label.into(),
        compact: true,
        value: value.into(),
        fallback: fallback.into(),
        branches: d.data.branches.clone(),
        commits: d.data.commits.clone(),
        more: Vec::new(),
        more_label: String::new(),
        prs: Vec::new(),
        only: None,
        placeholder: String::new(),
        on_select: Rc::new(move |s: &mut AppState, tx: &mut Tx, v: String| {
            go(s, tx, &[(param, Some(&v))], false, Nav::default())
        }),
    }
}

/// A signal's class as a colour (places.ts SIGNALS).
pub(super) fn tint(class: &str) -> Color {
    let t = t();
    match class {
        "bg-mod" => t.r#mod,
        "bg-del" => t.del,
        "bg-muted/50" => alpha(t.muted, 50.0),
        _ => t.accent,
    }
}

pub(super) fn dot(c: Color) -> El {
    el().size(6.0, 6.0).radius(3.0).fill(c)
}

/// Whether the mode bar shows the Agents and comparisons row: the tab's place switch, else its views are.
pub(super) fn has_modes(d: &Derived) -> bool {
    !d.data.branches.is_empty() && !d.read_only() && d.place() != Place::Prs
}

pub(super) fn mode_bar(s: &AppState, d: &Derived, width: f32) -> El {
    let t = t();
    let wide = width >= 1351.0;
    let mut bar = row()
        .key("page-mode-bar")
        .h(44.0)
        .w_full()
        .items_center()
        .px(space::EDGE)
        .gap(if wide { 8.0 } else { 6.0 });
    if !d.data.branches.is_empty() {
        if has_modes(d) {
            let options = modes(d.own_pr())
                .into_iter()
                .map(|(value, label)| Opt {
                    value,
                    label,
                    title: None,
                })
                .collect();
            let mut seg = Segmented::new(options, tab_of(d.mode), Rc::new(set_mode));
            seg.label = Some("Agents and comparisons".into());
            s.actions.attach(seg.place_actions());
            s.actions.attach(seg.goto_actions());
            bar = bar.child(segmented(seg));
        }
        bar = bar.child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(6.0)
                .items_center()
                .children(mode_pickers(s, d)),
        );
    } else {
        bar = bar.child(el().grow(1.0));
    }
    let mut right = row().gap(8.0).items_center();
    if let Some(sp) = d.speaking() {
        let sig = signal(sp);
        let c = if sig.glyph == Glyph::Check {
            t.accent
        } else {
            tint(sig.class_token)
        };
        let to = agents_location(d.main, &d.data.repo, Some(&sp.id));
        let look = Look {
            size: Size::Lg,
            ..Look::default()
        };
        right = right.child(
            button(look)
                .key("page-speaking")
                .help(format!("{}: {}", sp.title, sig.title))
                .child(dot(c))
                .child(look.label(sp.title.clone()).max_w(192.0).truncate())
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| go_to(s, tx, to.clone(), Nav::default())),
        );
    }
    let files = d.files();
    if !files.is_empty() {
        let n = files.len();
        let (add, del) = files
            .iter()
            .fold((0, 0), |(a, r), f| (a + f.additions, r + f.deletions));
        let mono = ty::META.mono().features(ty::TNUM);
        right = right.child(
            row()
                .key("page-file-count")
                .gap(12.0)
                .child(
                    text(format!("{n} file{}", if n == 1 { "" } else { "s" }))
                        .font(mono)
                        .color(t.muted),
                )
                .child(text(format!("+{add}")).font(mono).color(t.add))
                .child(text(format!("\u{2212}{del}")).font(mono).color(t.del)),
        );
    }
    right = right
        .child(guides_button(s, d))
        .child(agent_picker(s, s.shell.bridge()));
    bar.child(right)
}

pub(super) fn guides_button(s: &AppState, d: &Derived) -> El {
    let t = t();
    let job = &s.guide.job;
    let failed = !job.failure.is_empty();
    let help = if job.running {
        "Writing a guide, open to follow or cancel it".to_string()
    } else if failed {
        job.failure.clone()
    } else {
        "Generate or open review guides".to_string()
    };
    let saved = d.data.guides.iter().filter(|g| g.repo == d.data.repo).count();
    let mut b = row()
        .key("guides-button")
        .role("button")
        .focusable(true)
        .h(32.0)
        .px(14.0)
        .gap(6.0)
        .items_center()
        .radius(t.radius(Radius::Full))
        .border(1.0, t.faint)
        .fill(alpha(t.accent, 8.0))
        // 14% on hover
        .hover(alpha(t.accent, 6.5))
        .help(help)
        .child(if job.running {
            spinner(Spinner::Accent, 14.0).label("Writing a guide")
        } else {
            icon(Icon::Sparkle, 14.0, t.accent)
        })
        .child(
            text("Guides")
                .font(TextStyle {
                    weight: 500.0,
                    ..ty::UI
                })
                .color(t.accent),
        )
        .on_press(|s: &mut AppState| s.page.dialog = Some(GuideDialogMode::Pick));
    if failed && !job.running {
        b = b.child(dot(t.del).label("The last guide failed"));
    }
    if saved > 0 {
        b = b.child(
            row()
                .h(16.0)
                .min_w(16.0)
                .px(4.0)
                .center()
                .radius(t.radius(Radius::Full))
                .fill(t.accent)
                .help(format!("{saved} saved for this repo"))
                .child(
                    text(saved.to_string())
                        .font(ty::TINY.features(ty::TNUM))
                        .color(t.surface),
                ),
        );
    }
    b
}

pub(super) fn icon_button(
    key: &str,
    name: Icon,
    label: &str,
    help: &str,
    off: bool,
    on: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let look = Look {
        size: Size::Lg,
        icon: true,
        ..Look::default()
    };
    let b = button(look)
        .key(key)
        .label(label)
        .help(help)
        .child(look.icon(name, 14.0));
    disabled(b.on_press_tx(on), off)
}

/// `Button tint sm` with a 12 px ×, titled `Show the whole branch`.
pub(super) fn whole_branch(key: &str, label: String, on: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let look = Look {
        variant: Variant::Tint,
        size: Size::Sm,
        ..Look::default()
    };
    button(look)
        .key(key)
        .help("Show the whole branch")
        .child(look.label(label).font(look.font().features(ty::TNUM)))
        .child(look.icon(Icon::Close, 12.0))
        .on_press_tx(on)
}

pub(super) fn mode_pickers(s: &AppState, d: &Derived) -> Vec<El> {
    match d.mode {
        DiffMode::Branch => branch_pickers(s, d),
        DiffMode::Commit => commit_pickers(s, d),
        DiffMode::Pr => pr_pickers(s, d),
        DiffMode::Range => {
            let inputs = &d.data.inputs;
            let (from, to) = (inputs.from.clone(), inputs.to.clone());
            let swap = icon_button(
                "page-swap",
                Icon::Swap,
                "Swap from and to",
                "Swap from and to",
                false,
                move |s, tx| {
                    let to_ = if from.is_empty() { "HEAD" } else { &from };
                    go(s, tx, &[("from", Some(&to)), ("to", Some(to_))], false, Nav::default())
                },
            );
            vec![
                ref_picker(s, "mode-from", refs(d, "from", &inputs.from, "HEAD", "from")),
                swap,
                ref_picker(s, "mode-to", refs(d, "to", &inputs.to, "", "to")),
            ]
        }
        DiffMode::Worktree => {
            let fallback = match d.data.branch.as_deref() {
                Some(b) if !b.is_empty() && b != "HEAD" => format!("HEAD · {b}"),
                _ => "HEAD".into(),
            };
            vec![ref_picker(
                s,
                "mode-vs",
                refs(d, "vs", &d.data.inputs.from, &fallback, "from"),
            )]
        }
    }
}

pub(super) fn branch_pickers(s: &AppState, d: &Derived) -> Vec<El> {
    let t = t();
    let value = d
        .branch_sel
        .map_or(d.data.inputs.branch.clone(), |b| b.info.name.clone());
    let mut p = refs(d, "branch", &value, "", "branch");
    p.only = Some(vec![RefTab::Branches]);
    p.placeholder = "Filter branches".into();
    p.on_select = Rc::new(|s, tx, v| go(s, tx, &[("branch", Some(&v)), ("commits", None)], false, Nav::default()));
    let mut out = vec![ref_picker(s, "mode-branch", p)];
    let Some(b) = d.branch_sel else { return out };
    let i = &b.info;
    let help = if i.merged {
        format!(
            "Merged into {}, shown against where it split off before the merge",
            i.base
        )
    } else {
        format!("Where {} split off {}, found from the history", i.name, i.base)
    };
    let mut span = row()
        .key("page-split")
        .h(32.0)
        .px(4.0)
        .gap(6.0)
        .items_center()
        .help(help)
        .child(text("from").font(ty::SMALL).color(t.faint))
        .child(text(&i.base).font(ty::SMALL.mono()).color(t.fg).truncate())
        .child(
            text(i.merge_base.chars().take(7).collect::<String>())
                .font(ty::SMALL.mono())
                .color(t.accent),
        );
    if i.merged {
        let badge = row().radius(t.radius(Radius::Sm)).border(1.0, t.line).px(4.0);
        span = span.child(badge.child(text("merged").font(ty::TINY).color(t.muted)));
    }
    out.push(span);
    // D1-R78
    let index = |sha: &Option<String>| {
        let sha = sha.as_ref()?;
        i.commits.iter().position(|c| same_sha(&c.sha, sha)).map(|n| n + 1)
    };
    if let (Some(first), Some(last)) = (index(&b.first), index(&b.last)) {
        let total = i.commits.len();
        let label = if first == last {
            format!("commit {first} of {total}")
        } else {
            format!("commits {first}\u{2013}{last} of {total}")
        };
        out.push(whole_branch("page-span", label, |s, tx| {
            go(s, tx, &[("commits", None)], false, Nav::default())
        }));
    }
    if unchecked_out(&i.name, &d.data.branches, trees(s)) {
        let help = "A worktree of its own on this branch, set up as a new one is";
        out.extend(check_out_button(s, help, Err(i.name.clone())));
    }
    out
}

/// `[` and `]` step to the older and newer commit, while their buttons are on screen (commit mode).
pub(super) fn commit_steps(steps: &Steps, shown: bool, lane: Option<&str>) -> [actions::Action; 2] {
    let step = |id: &str, label: &str, key: &str, to: &Option<String>, off: String| {
        let sha = to.clone();
        actions::Action::new(id, label, move |s, tx| {
            if let Some(sha) = &sha {
                go_commit(s, tx, sha);
            }
        })
        .keys(&[key])
        .description(to.is_none().then_some(off))
        .when({
            let some = to.is_some();
            move |_| some
        })
    };
    let pick = || "Pick a commit first".to_owned();
    let first = if shown {
        "This is the first commit".to_owned()
    } else {
        pick()
    };
    let newest = match (shown, lane) {
        (true, Some(l)) => format!("The newest commit on {l}"),
        (true, None) => "No newer commit on any branch".to_owned(),
        (false, _) => pick(),
    };
    [
        step("commit.older", "Older commit", "[", &steps.older, first),
        step("commit.newer", "Newer commit", "]", &steps.newer, newest),
    ]
}

pub(super) fn commit_pickers(s: &AppState, d: &Derived) -> Vec<El> {
    let t = t();
    let steps = d.steps();
    let lane_name = d.lane.map(|l| l.name.clone()).unwrap_or_default();
    let mut p = refs(d, "branch", &lane_name, "on no branch", "branch");
    p.only = Some(vec![RefTab::Branches]);
    p.placeholder = "Filter branches".into();
    p.on_select = Rc::new(|s, tx, v| go(s, tx, &[("branch", Some(&v)), ("view", None)], true, Nav::default()));
    let mut out = vec![ref_picker(s, "mode-lane", p)];
    let shown = d.commit.is_some();
    let [older, newer] = commit_steps(&steps, shown, d.lane.map(|l| l.name.as_str()));
    let look = Look {
        size: Size::Lg,
        icon: true,
        ..Look::default()
    };
    let chevron = |i: Icon| vec![look.icon_sw(i, 14.0, 1.75)];
    out.push(action_button(s, look, older, chevron(Icon::ChevronLeft)).key("page-older"));
    let mut p = refs(d, "commit", &d.data.inputs.commit, "", "commit");
    match d.lane {
        Some(l) => {
            p.commits = l.commits.iter().rev().cloned().collect();
            p.more = l.earlier.clone();
            p.more_label = l.base.as_ref().map_or(String::new(), |b| format!("Earlier on {b}"));
            p.only = Some(vec![RefTab::Commits]);
            p.placeholder = format!("Filter commits on {}", l.name);
        }
        None => {
            p.only = Some(vec![RefTab::Commits, RefTab::Branches, RefTab::Tags]);
            p.placeholder = "Filter commits, or pick a branch or tag".into();
        }
    }
    p.on_select = Rc::new(|s, tx, sha| go_commit(s, tx, &sha));
    out.push(ref_picker(s, "mode-commit", p));
    out.push(action_button(s, look, newer, chevron(Icon::ChevronRight)).key("page-newer"));
    if let (Some(l), Some(_)) = (d.lane, steps.at) {
        let label = match steps.position {
            Some((i, n)) => format!("commit {i} of {n}"),
            None => format!("before {}, on {}", l.name, l.base.as_deref().unwrap_or_default()),
        };
        if l.base.is_some() {
            let name = l.name.clone();
            out.push(whole_branch("page-position", label, move |s, tx| {
                go(s, tx, &[("branch", Some(&name)), ("view", None)], true, Nav::default())
            }));
        } else {
            out.push(
                row()
                    .px(4.0)
                    .child(text(label).font(ty::SMALL.features(ty::TNUM)).color(t.muted)),
            );
        }
    }
    out
}

pub(super) fn pr_pickers(s: &AppState, d: &Derived) -> Vec<El> {
    let t = t();
    let mut out = Vec::new();
    if let Some(pr) = d.pr {
        let mut p = refs(d, "PR", &pr.number.to_string(), "", "pr");
        p.prs = pr_choices(Some(pr), prs(s).flatten());
        p.only = Some(vec![RefTab::Prs]);
        p.placeholder = "Filter pull requests, or type a number".into();
        let href = d.pr_href();
        p.on_select = Rc::new(move |s, tx, v| match v.parse::<u64>() {
            Ok(n) => go_to(s, tx, href(n), Nav::default()),
            // a typed non-number gives pr=NaN, and the load reports the error
            Err(_) => go(s, tx, &[("pr", Some("NaN"))], false, Nav::default()),
        });
        out.push(ref_picker(s, "mode-pr", p));
    }
    if let (true, Place::Pr { number, .. }) = (d.read_only(), d.place()) {
        let help = "A worktree of its own with gh pr checkout, set up as a new one is";
        out.extend(check_out_button(s, help, Ok(number)));
    }
    out
}

/// "Check out", and under it what the last one here failed with.
fn check_out_button(s: &AppState, help: &str, what: Result<u64, String>) -> Vec<El> {
    let t = t();
    let busy = s.page.checking_out;
    let look = Look {
        size: Size::Lg,
        ..Look::default()
    };
    let b = button(look)
        .key("page-check-out")
        .help(help)
        .on_press(move |s: &mut AppState| check_out(s, what.clone()));
    let b = if busy {
        b.child(spinner(Spinner::Current, 12.0))
            .child(look.label("Checking out…"))
    } else {
        b.child(look.label("Check out"))
    };
    let mut out = vec![disabled(b, busy)];
    let href = s.shell.location().to_href();
    if let Some((_, e)) = s.page.checkout_failure.as_ref().filter(|(at, _)| *at == href) {
        out.push(
            text(e)
                .font(ty::SMALL)
                .color(t.del)
                .truncate()
                .role("alert")
                .help(e.clone()),
        );
    }
    out
}

/// The local name of a branch no worktree is on, once the worktrees are known: `origin/x` is `x`.
fn unchecked_out(name: &str, branches: &[sloppy_core::types::Branch], trees: Option<&[WorktreeStatus]>) -> bool {
    let remote = branches.iter().any(|b| b.name == name && b.kind == BranchKind::Remote);
    let local = if remote {
        name.split_once('/').map_or(name, |(_, b)| b)
    } else {
        name
    };
    trees.is_some_and(|ts| !ts.iter().any(|t| t.tree.branch.as_deref() == Some(local)))
}
