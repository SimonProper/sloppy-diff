use super::*;

// ---- bodies (§6.9, §7.5, §7.6)

pub(super) fn card() -> El {
    let t = t();
    col()
        .w_full()
        .radius(t.radius(Radius::Xxl))
        .border(1.0, t.line)
        .fill(t.surface)
}

/// §7.6 Saved guides (every repo's), when there are any.
pub(super) fn saved(s: &AppState, d: &Derived) -> Option<El> {
    if d.data.guides.is_empty() {
        return None;
    }
    let t = t();
    let props = SavedGuidesProps {
        guides: &d.data.guides,
        repo: &d.data.repo,
        on_navigate: Rc::new(|_: &mut AppState, _: &mut Tx| {}),
    };
    let heading = text("Saved guides")
        .text_case(rune::TextCase::Uppercase)
        .font(ty::EYEBROW)
        .color(t.faint);
    Some(
        card()
            .key("page-saved-guides")
            .mt(24.0)
            .max_w(448.0)
            .padding(8.0)
            .child(row().pt(8.0).px(8.0).pb(6.0).child(heading))
            .child(saved_guides(s, s.shell.bridge(), props)),
    )
}

/// The full-page centred column of the error / no-changes / no-guide bodies.
pub(super) fn centred(content: Vec<El>) -> El {
    col().w_full().items_center().px(16.0).py(96.0).children(content)
}

pub(super) fn error_body(s: &AppState, d: &Derived) -> El {
    let t = t();
    let no_branches = d.data.branches.is_empty();
    let title = row()
        .gap(8.0)
        .items_center()
        .child(dot(t.del))
        .child(text("Couldn't read a diff").font(ty::TITLE_S).color(t.fg));
    let error = text(d.diff.error.clone().unwrap_or_default())
        .font(ty::UI.mono())
        .color(t.muted);
    let mut c = card()
        .key("page-error")
        .padding(20.0)
        .child(title)
        .child(error.wrap_anywhere().mt(6.0));
    if no_branches {
        c = c.child(
            text("Pick one of the repositories on this machine:")
                .font(ty::UI)
                .color(t.faint)
                .mt(12.0),
        );
    }
    let mut parts = vec![c];
    if no_branches {
        let props = RepoListProps {
            current: d.data.repo.clone(),
            on_pick: Rc::new(|s: &mut AppState, tx: &mut Tx, repo: String| {
                let mut to = Location::new(Route::Diff);
                to.set("repo", &repo);
                go_to(s, tx, to, Nav::default());
            }),
            height: 384.0,
        };
        let list = repo_list(s, s.shell.bridge(), "page-repos", props);
        parts.push(card().mt(12.0).clip_rounded(t.radius(Radius::Xxl)).child(list));
    }
    parts.extend(saved(s, d));
    centred(vec![col().w_full().max_w(448.0).children(parts)])
}

pub(super) fn no_changes(d: &Derived) -> El {
    let t = t();
    let muted = |x: &str| text(x).font(ty::UI).color(t.muted);
    let mono = |x: &str| text(x).font(ty::UI.mono()).color(t.muted);
    let line = if let Some(b) = d.branch_sel {
        let since = row().child(mono(&b.info.name)).child(muted(" has no changes since "));
        since.child(mono(&b.info.base)).child(muted("."))
    } else if let Some(c) = d.commit {
        row().child(mono(&c.sha)).child(muted(" changes no files."))
    } else if d.mode == DiffMode::Worktree {
        row().child(muted("Nothing uncommitted."))
    } else {
        row().child(muted("The two revisions are identical."))
    };
    col()
        .key("page-no-changes")
        .items_center()
        .child(text("No changes").font(ty::TITLE_S).color(t.fg))
        .child(line.mt(4.0).flex_wrap())
}

pub(super) fn no_guide(s: &AppState, d: &Derived) -> El {
    let t = t();
    let (title, detail) = if d.pr.is_some() {
        (
            "No guide for this pull request yet",
            "Your selected agent can split its changes into sections to review in order.",
        )
    } else {
        (
            "No guide for this range yet",
            "Your selected agent can split these changes into sections to review in order. Guides are saved per commit range, a branch keeps its guide through new commits and rebases.",
        )
    };
    let look = Look {
        variant: Variant::Solid,
        size: Size::Lg,
        ..Look::default()
    };
    let generate = button(look)
        .key("page-generate")
        .mt(16.0)
        .child(look.label("Generate a guide"));
    let mut c = col()
        .key("page-no-guide")
        .w_full()
        .max_w(576.0)
        .items_center()
        .child(text(title).font(ty::TITLE_S).color(t.fg))
        .child(text(detail).font(ty::UI).color(t.muted).mt(4.0))
        .child(generate.on_press_tx(guide_here));
    let job = &s.guide.job;
    if !job.failure.is_empty() && d.guiding_here() {
        let failure = text(&job.failure).font(ty::UI).color(t.del);
        c = c.child(row().gap(8.0).mt(12.0).items_center().child(dot(t.del)).child(failure));
    }
    let mut parts = vec![c];
    if d.pr.is_none() {
        parts.extend(saved(s, d));
    }
    centred(parts)
}

pub(super) fn guide_running_body(s: &AppState) -> El {
    let t = t();
    let look = Look {
        variant: Variant::Danger,
        size: Size::Lg,
        ..Look::default()
    };
    let cancel = button(look)
        .key("page-cancel-guide")
        .child(look.label("Cancel").font(TextStyle {
            weight: 500.0,
            ..look.font()
        }))
        .on_press(|s: &mut AppState| s.guide.job.cancel());
    let foot = row()
        .justify_between()
        .gap(8.0)
        .items_center()
        .child(
            text("It keeps going while you look elsewhere.")
                .font(ty::SMALL)
                .color(t.faint),
        )
        .child(cancel);
    let block = col()
        .key("page-guide-running")
        .w(576.0)
        .px(16.0)
        .py(48.0)
        .gap(16.0)
        .child(guide_running(s, t.canvas))
        .child(foot);
    col().w_full().items_center().child(block)
}

pub(super) fn body_el(s: &AppState, cx: &mut Cx<AppState>, d: &Derived, body: Body, window_w: f32) -> El {
    let layout = d.shown_layout(window_w);
    match body {
        Body::PrList => {
            let prs = if d.loading_list {
                d.seen_prs().map(Some)
            } else if s.page.pending {
                None
            } else {
                Some(d.diff.prs.as_deref())
            };
            let props = PrListProps {
                prs,
                href: d.pr_href(),
                compact: false,
                current: None,
                worktree: d.worktree_name(),
            };
            // the list scrolls itself, under its filter: the page doesn't
            bounded(BODY).child(pr_list(s, cx, ListSel::Main, props))
        }
        Body::PrSkeleton => {
            let summary = d.seen_prs().and_then(|l| l.iter().find(|p| Some(p.number) == d.headed));
            col().px(space::EDGE).py(16.0).child(pr_skeleton(s, cx, summary))
        }
        Body::Skeleton => {
            let toolbar = d
                .has_view_nav
                .then(|| view_toolbar(s, cx, d, band_column(s, window_w), window_w));
            diff_skeleton(s, layout, Some(d.sticky_top), Some(PANEL_TOP), toolbar)
        }
        Body::Nothing => el(),
        Body::Error => viewport(BODY).child(error_body(s, d)),
        Body::PrPicker => {
            let props = PrListProps {
                prs: Some(d.diff.prs.as_deref()),
                href: d.pr_href(),
                compact: false,
                current: None,
                worktree: d.worktree_name(),
            };
            // the band, then the list, which scrolls itself under its filter: the page doesn't
            let band = col().key("page-band").w_full().h(44.0).child(view_toolbar(
                s,
                cx,
                d,
                band_column(s, window_w),
                window_w,
            ));
            bounded(BODY).child(band).child(pr_list(s, cx, ListSel::Main, props))
        }
        Body::Guide => {
            let Some(guide) = d.diff.guide.as_ref() else {
                return el();
            };
            // the guide's SidebarLayout holds the toolbar in its middle column, as the files layout's does: sized
            // for the whole window, its right cluster ran past the edge by the rail's width
            let column = middle_column(column_cap(layout, s.page.width, true));
            let toolbar = view_toolbar(s, cx, d, column, window_w);
            let props = GuideViewProps {
                guide,
                files: d.diff.files.clone(),
                sticky_top: d.sticky_top,
                panel_top: PANEL_TOP,
                toolbar: Some(toolbar),
                layout,
                virtualize: true,
                threads: d.asking.then_some(&s.threads),
                review: d.pr.map_or(&[][..], |p| &p.threads),
                on_regenerate: Rc::new(guide_here),
                panel: d.docked.then(|| side_panel(s, cx, d)),
                panel_width: |s| &mut s.page.panel_width,
                on_panel_close: close_panel(),
            };
            guide_view(s, cx, props)
        }
        Body::GuideRunning => banded(s, cx, d, window_w, guide_running_body(s)),
        Body::NoGuide => banded(s, cx, d, window_w, no_guide(s, d)),
        Body::NoChanges => {
            let mut parts = vec![no_changes(d)];
            parts.extend(saved(s, d));
            banded(s, cx, d, window_w, centred(parts))
        }
        Body::Layout => files_layout(s, cx, d, window_w),
    }
}

pub(super) fn close_panel() -> Action {
    Rc::new(|s: &mut AppState, tx: &mut Tx| {
        if s.agents.terminal {
            crate::ui::agents::terminal_panel::flip(s, tx);
            return;
        }
        s.threads.close();
        let b = s.shell.bridge().clone();
        sync_threads(s, &b, tx);
    })
}

/// D1-R93 row 12 (§7.5): SidebarLayout around the files view or the PR overview.
pub(super) fn files_layout(s: &AppState, cx: &mut Cx<AppState>, d: &Derived, window_w: f32) -> El {
    let rev = d.range.map_or("", |r| r.to.as_str());
    let browsed = super::super::browse::shown(s, &d.data.repo, rev);
    let overview = d.view == View::Overview && d.pr.is_some() && browsed.is_none();
    let size_key = if overview { PR_SIDEBAR_KEY } else { SIDEBAR_KEY };
    // a file whole has one side
    let layout = if overview || browsed.is_some() {
        Layout::Unified
    } else {
        d.shown_layout(window_w)
    };
    let column = middle_column(column_cap(layout, s.page.width, true));
    let toolbar = view_toolbar(s, cx, d, column, window_w);
    let children = match d.pr {
        Some(pr) if overview => {
            let inner = if s.page.loading.current() {
                pr_skeleton(s, cx, None)
            } else {
                pr_overview(s, cx, pr, d.files(), &d.pr_href())
            };
            // the padding on a column inside: a scroll viewport's own bottom padding isn't in what it scrolls
            viewport("page-overview").child(col().w_full().gap(16.0).pt(8.0).px(space::EDGE).pb(96.0).child(inner))
        }
        _ if browsed.is_some() => {
            let b = browsed.unwrap();
            let note = b.note.map(|n| text(n).font(ty::ROW).color(t().muted));
            files_host::view(
                s,
                cx,
                FilesProps {
                    files: b.files,
                    files_version: b.files_version,
                    layout,
                    column: middle_column(column_cap(layout, s.page.width, false)),
                    commit: None,
                    no_changes: note,
                    // ponytail: no questions or review threads on a file outside the diff, they're keyed to its hunks
                    asking: false,
                    review: None,
                    repo: d.data.repo.clone(),
                    rev: None,
                },
            )
        }
        _ => files_host::view(
            s,
            cx,
            FilesProps {
                files: d.diff.files.clone(),
                files_version: d.diff.files_version,
                layout,
                column: middle_column(column_cap(layout, s.page.width, false)),
                commit: d.commit.cloned(),
                no_changes: Some(no_changes(d)),
                asking: d.asking,
                review: d.pr.map(|pr| Arc::from(pr.threads.as_slice())),
                repo: d.data.repo.clone(),
                rev: d
                    .diff
                    .selection
                    .as_ref()
                    .map(|_| d.range.map_or("", |r| r.to.as_str()).to_owned()),
            },
        ),
    };
    let mut p = SidebarProps::new(layout, children);
    p.sticky_top = d.sticky_top;
    p.panel_top = PANEL_TOP;
    p.toolbar = Some(toolbar);
    p.chars = sloppy_core::types::columns_of(d.files()) as u32;
    p.size_key = size_key.into();
    p.default_width = if overview { 340.0 } else { 272.0 };
    p.panel = d.docked.then(|| side_panel(s, cx, d));
    p.panel_width = s.page.panel_width;
    p.bind_panel_width = Some(|s| &mut s.page.panel_width);
    p.on_panel_close = Some(close_panel());
    if overview {
        let props = PrListProps {
            prs: prs(s),
            href: d.pr_href(),
            compact: true,
            current: d.headed.or(d.pr.map(|p| p.number)),
            worktree: d.worktree_name(),
        };
        p.aside = Some(pr_list(s, cx, ListSel::Sidebar, props));
    } else {
        p.aside = Some(file_sidebar(s, d));
        p.rail = Some(file_rail(s, d));
    }
    sidebar_layout(s, p)
}

/// A jump to a file from the sidebar or the rail: it is what's being read now, and an open rail closes
/// (D1-R115). FileList's `on_pick` has no Tx, so the scroll runs on the next commit (R136).
pub(super) fn jump_to_file(s: &mut AppState, id: &str) {
    s.page.browse.close();
    files_host::jump_later(s, id);
    // stepping through the files from the sidebar (⌃h, j): it stays open on them
    if s.shell.pane != crate::ui::shell::sidebar::Pane::Sidebar {
        close_sidebar(s, SIDEBAR_KEY);
    }
}

/// ⌃⌘J / ⌃⌘K: the file below or above the one being read, wrapping, as a press on the sidebar's row.
pub(super) fn file_steps(reading: &ScrollSpy) -> [actions::Action; 2] {
    use crate::actions::go;
    let ids = reading.ids().to_vec();
    let at = reading.current().and_then(|c| ids.iter().position(|id| id == c));
    go::pair((go::ITEM_NEXT, go::ITEM_PREVIOUS), "file", ids.len(), at, |i| {
        let id = ids[i].clone();
        Rc::new(move |s, _| jump_to_file(s, &id))
    })
}

pub(super) fn file_sidebar(s: &AppState, d: &Derived) -> El {
    let mut aside = col().w_full().h_full().min_h(0.0);
    if let Some(side) = d.sidebar() {
        let column = rune::memo::layout_size("sidebar/column").map_or(0.0, |r| r[1]);
        let panel = col().key("page-commits").w_full();
        let panel = match s.page.commits_height {
            Some(h) if column > 0.0 => panel.h(h.min(column - 96.0)),
            Some(h) => panel.h(h),
            None if column > 0.0 => panel.max_h(column * 0.4),
            None => panel,
        };
        let list = commit_list(
            s,
            "page-commits",
            CommitListProps {
                commits: side.commits,
                first: side.first,
                last: side.last,
                name: Some(side.name),
                can_show_all: side.whole,
                fill: true,
                on_select: Rc::new(pick_commits),
            },
        );
        let mut props = ResizeProps::new(
            "page-commits",
            "Resize the commit and file lists",
            s.page.commits_height,
            |s| &mut s.page.commits_height,
        );
        props.orientation = Orientation::Horizontal;
        // gaps/D1-WP6.md: the sidebar column's height less 96
        props.max = (column > 0.0).then_some(column - 96.0);
        aside = aside
            .child(panel.child(list))
            .child(resize_handle(keys::SIDEBAR_COMMITS_HEIGHT, props));
    }
    let list = file_list(
        s,
        d.files(),
        s.page.reading.current(),
        (|s: &AppState| &s.file_list, |s: &mut AppState| &mut s.file_list),
        Rc::new(jump_to_file),
    );
    aside.child(col().grow(1.0).min_h(0.0).w_full().child(list))
}

pub(super) fn file_rail(s: &AppState, d: &Derived) -> El {
    let t = t();
    let current = s.page.reading.current();
    let items = d.files().iter().map(|f| {
        let path = sloppy_diff::path::display_path(f).to_string();
        let id = f.id.clone();
        let mut item = el()
            .role("link")
            .focusable(true)
            .label(path.clone())
            .padding(4.0)
            .radius(t.radius(Radius::Full))
            .hover(t.subtle)
            .child(status_badge(f.status))
            .on_press(move |s: &mut AppState| jump_to_file(s, &id));
        if current == Some(f.id.as_str()) {
            item = item.fill(t.subtle).border(1.0, t.muted).description("current location");
        }
        // `/` in a key reads as a key path
        rail_tip(
            SIDEBAR_KEY,
            &format!("page-rail:{}", f.id.replace('/', "\\")),
            &path,
            item,
        )
    });
    col().gap(6.0).items_center().children(items)
}

/// The right-hand panel's tenant: the worktree's terminals while they're shown (⌘J), else the conversations.
pub(super) fn side_panel(s: &AppState, cx: &mut Cx<AppState>, d: &Derived) -> El {
    use crate::ui::agents::terminal_panel::{hide, terminal_panel};
    if s.agents.terminal {
        terminal_panel(s, cx, d.main, &d.data.repo, hide())
    } else {
        chats_panel(s, cx, d)
    }
}

/// §7.5 `chats_panel` (only when asking).
pub(super) fn chats_panel(s: &AppState, cx: &mut Cx<AppState>, d: &Derived) -> El {
    let b = s.shell.bridge();
    let Some(session) = d.docking() else {
        let sessions = d
            .open_sessions()
            .into_iter()
            .map(|x| {
                let sig = signal(x);
                SessionRow {
                    id: x.id.clone(),
                    title: x.title.clone(),
                    status: sig.title.into(),
                    dot: if sig.glyph == Glyph::Check {
                        "bg-accent".into()
                    } else {
                        sig.class_token.into()
                    },
                }
            })
            .collect();
        let opts = ChatsLensOpts {
            docked: true,
            guide: d.diff.guide.clone().filter(|_| d.view == View::Guide).map(Arc::new),
            sessions,
            on_session: Some(Rc::new(|s: &mut AppState, _: &mut Tx, id: &str| {
                follow_session(s, id);
                s.page.in_session = true;
            })),
            on_show: Some(Rc::new(show_in_diff)),
        };
        return chats_lens(s, b, cx, opts);
    };
    let branch = d.session_tree().and_then(|t| t.tree.branch.clone());
    let detail = [branch.clone().unwrap_or_default(), signal(session).title.to_string()]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let id = session.id.clone();
    let key = format!("session:{id}");
    let to = agents_location(d.main, &d.data.repo, Some(&id));
    let (attach_key, files) = (key.clone(), d.diff.files.clone());
    let header = chat_header(ChatHeader {
        title: session.title.clone(),
        detail,
        on_back: Some(Rc::new(|s: &mut AppState, tx: &mut Tx| {
            s.page.in_session = false;
            s.threads.back();
            let b = s.shell.bridge().clone();
            sync_threads(s, &b, tx);
        })),
        on_close: Some(close_panel()),
        expand: Some(Expand {
            title: "Open it on the Agents page".into(),
            on: Some(Rc::new(move |s: &mut AppState, tx: &mut Tx| {
                go_to(s, tx, to.clone(), Nav::default())
            })),
            href: None,
        }),
        ..ChatHeader::default()
    });
    let props = SessionViewProps {
        repo: d.main.to_string(),
        id: id.clone(),
        branch: branch.unwrap_or_else(|| d.data.repo.clone()),
        switch: None,
        review: String::new(),
        on_fork: Rc::new(|s: &mut AppState, _: &mut Tx, id: String| follow_session(s, &id)),
        docked: true,
        attached: Some(added_lines(&s.threads, &key, Rc::new(show_in_diff))),
        attach: Some(Rc::new(move |s: &mut AppState, text: &str| {
            let picked = s.threads.attached.remove(&attach_key).unwrap_or_default();
            let picked: Vec<Anchor> = picked.into_iter().map(|a| a.anchor).collect();
            sloppy_chat::with_picked(&files, &picked, text)
        })),
        on_jump: Rc::new(|s: &mut AppState, tx: &mut Tx, a: Anchor| show_in_diff(s, tx, &a)),
    };
    // keyed by the session id
    let session = col()
        .key(format!("chat-dock/session/{id}"))
        .grow(1.0)
        .min_h(0.0)
        .child(session_view(s, cx, props));
    col()
        .key("chat-dock/panel")
        .label("Agent")
        .h_full()
        .w_full()
        .on_key(|s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| {
            if ev.key != Key::Escape {
                return false;
            }
            if tx.focused().is_some_and(|k| k.ends_with("#field")) {
                tx.blur();
            } else {
                s.threads.close();
            }
            true
        })
        .child(header)
        .child(session)
}
