use super::*;

/// Two 60-line files and a guide with a step over each.
pub(super) fn long_guide() -> (Arc<Vec<DiffFile>>, sloppy_core::types::Guide) {
    let body = |n: &str| {
        (0..60)
            .map(|i| format!("+{n} line {i} {}\n", "x".repeat(300)))
            .collect::<String>()
    };
    let diff = ["src/a.ts", "src/b.ts"]
        .map(|p| {
            format!(
                "diff --git a/{p} b/{p}\nnew file mode 100644\n--- /dev/null\n+++ b/{p}\n@@ -0,0 +1,60 @@\n{}",
                body(p)
            )
        })
        .join("");
    let files = Arc::new(sloppy_diff::parse_diff(&diff));
    let hunk = |f: usize| files[f].hunks[0].id.clone();
    let section = |id: &str, title: &str, h: String| {
        json!({
            "id": id, "title": title, "kind": "core", "rationale": "Why.", "commits": [], "hunks": [h.clone()],
        "notes": [{"hunk": h, "text": "`ocpdRange` and the new label sort have no test in the final diff: `loadTree.test.ts` gained cases in 1be3a011a and ac4484fd4, but 0d3c2b5b3 removed 85 lines of them again, so nothing covers either now. ".repeat(4)}]
        })
    };
    let guide = serde_json::from_value(json!({
        "version": 1, "repo": "/r", "start": "a", "stop": "b", "createdAt": "t", "model": "m",
        "title": "T", "summary": "S",
        "sections": [section("s1", "The first step, with a title long enough to need room", hunk(0)), section("s2", "Second", hunk(1))]
    }))
    .unwrap();
    let guide = sloppy_ai::prepare_guide(guide, &files);
    (files, guide)
}

/// Item 11 (21.png): in a narrow guide whose lines scroll sideways, the step bar was `w_full` of the scrolled
/// list, so its right end (the kind chip, Mark reviewed) lay past the card. Each sticky copy (the step overlay,
/// the file header's) has its original's rect and right-most child, and the step bar ends inside the viewport.
#[test]
fn the_guide_sticky_copies_match_their_originals() {
    for w in [1000.0, 1440.0, 1800.0, 2200.0] {
        for layout in [Layout::Split, Layout::Unified] {
            let (files, guide) = long_guide();
            let mut s = page(DiffMode::Range, "/?repo=r&view=guide");
            s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
            s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
            s.page.diff.payload.files = files;
            s.page.diff.payload.guide = Some(guide);
            s.page.prefs_read = true;
            s.page.layout = layout;
            let mut h = connected_at(s, (w, 700.0));
            for _ in 0..10 {
                h.frame();
            }
            h.scroll(crate::ui::guide::view::ROWS, -400.0);
            for _ in 0..10 {
                h.frame();
            }
            let els = h.rt.elements();
            let at = |k: &str| els.iter().find(|e| e.key.as_deref() == Some(k) && !e.exiting);
            // the left, the width and the right end of the right-most child (a sticky copy sits at its own y)
            let shape = |k: &str| {
                at(k).map(|e| {
                    let right = els
                        .iter()
                        .filter(|c| c.path.starts_with(&e.path) && c.path != e.path && !c.exiting)
                        .map(|c| c.rect[0] + c.rect[2])
                        .fold(0.0f32, f32::max);
                    (e.rect[0], e.rect[2], right)
                })
            };
            let case = format!("{layout:?} at {w}");
            let header = shape("s1-file-0/Header").expect("the file header");
            assert_eq!(shape("sticky"), Some(header), "{case}: the file header's sticky copy");
            let rows = at(crate::ui::guide::view::ROWS).expect("the rows").rect;
            if let Some(overlay) = shape("step-overlay") {
                let step = shape("step-s1").expect("the step bar");
                assert_eq!(step, overlay, "{case}: the step overlay");
                assert!(
                    step.2 <= rows[0] + rows[2],
                    "{case}: the step bar ends at {} past the rows",
                    step.2
                );
            }
        }
    }
}

/// Item 12 (22.png): scrolled to its end, the overview's comment field keeps the old page's 96 px under it.
#[test]
fn the_overview_ends_with_room_under_the_comment_field() {
    let pr = sloppy_gh::to_pull_request(sloppy_gh::fake::RAW.clone());
    let mut s = page(DiffMode::Pr, &format!("/?repo=r&pr={}&view=overview", pr.number));
    s.shell.data.as_mut().unwrap().inputs.pr = pr.number.to_string();
    let mut sel = selection(Some(("a", "b")));
    sel.pr = Some(pr);
    s.page.diff.payload.selection = Some(sel);
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = files();
    let mut h = connected_at(s, (1200.0, 700.0));
    for _ in 0..10 {
        h.frame();
    }
    h.scroll("page-overview", -100000.0);
    for _ in 0..10 {
        h.frame();
    }
    let els = h.rt.elements();
    let rect = |k: &str| {
        els.iter()
            .find(|e| e.key.as_deref() == Some(k) && !e.exiting)
            .unwrap_or_else(|| panic!("{k}"))
            .rect
    };
    let (page, activity) = (rect("page-overview"), rect("pr-activity"));
    let room = page[1] + page[3] - (activity[1] + activity[3]);
    assert!((room - 96.0).abs() < 1.0, "{room} px under the comment field");
}

/// Item 14c (24.png): widened in Unified, then Split in a window too narrow for it: the docked sidebar is
/// squeezed, and its content (the commit list's header, the file list's) lays out at the squeezed width.
#[test]
fn a_squeezed_sidebar_lays_its_content_out_at_its_width() {
    let commits = (0..8)
        .map(|i| sloppy_core::types::Commit {
            sha: format!("{i}{i}{i}{i}{i}{i}{i}aaa"),
            subject: format!("Sidebar: Drag items between the lists, number {i}"),
            author: "Ann".into(),
            date: String::new(),
            refs: Vec::new(),
            parents: Vec::new(),
        })
        .collect();
    let mut s = page(DiffMode::Range, "/?repo=r");
    let mut sel = selection(Some(("a", "b")));
    sel.branch = Some(sloppy_core::types::BranchSelection {
        info: sloppy_core::types::BranchInfo {
            name: "feat/sidebar-redesign".into(),
            base: "main".into(),
            merge_base: "m".into(),
            merged: false,
            tip: "t".into(),
            commits,
        },
        first: None,
        last: None,
    });
    s.page.diff.payload.selection = Some(sel);
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = files();
    s.page.prefs_read = true;
    s.page.layout = Layout::Unified;
    let mut h = connected_at(s, (1300.0, 800.0));
    // the route has swapped in (a segmented pill measures from its own layout again)
    h.rt.update(|s, tx| {
        crate::ui::shell::router::poll(s, 0.0, tx);
    });
    let settle = |h: &mut crate::testing::Headless<AppState>| {
        for _ in 0..5 {
            h.rt.settle_all();
            h.frame();
        }
    };
    settle(&mut h);
    let sb = h.state_mut().shell.sidebars.get_mut(SIDEBAR_KEY).unwrap();
    sb.stored = Some(420.0);
    sb.docked = true;
    settle(&mut h);
    h.state_mut().page.layout = Layout::Split;
    settle(&mut h);
    let els = h.rt.elements();
    let rect = |k: &str| {
        els.iter()
            .find(|e| e.key.as_deref() == Some(k) && !e.exiting)
            .unwrap_or_else(|| panic!("{k}"))
            .rect
    };
    let (aside, content) = (rect("sidebar/aside"), rect("sidebar/sidebar-width/content"));
    assert!(aside[2] < 300.0, "squeezed: {aside:?}");
    assert_eq!(content[2], aside[2], "the content is the panel's width");
    let right = aside[0] + aside[2];
    let over: Vec<_> = els
        .iter()
        .filter(|e| e.path.contains("sidebar-width/content/") && !e.exiting && e.rect[0] + e.rect[2] > right + 0.5)
        .map(|e| (e.key.clone(), e.text.clone(), e.rect))
        .collect();
    assert!(over.is_empty(), "past the panel's edge at {right}: {over:?}");
    assert_eq!(
        h.state().shell.sidebars[SIDEBAR_KEY].stored,
        Some(420.0),
        "the user's width is kept"
    );
}

/// The guide page over `long_guide`, settled at `w` wide.
pub(super) fn guide_at(w: f32, layout: Layout) -> crate::testing::Headless<AppState> {
    let (files, guide) = long_guide();
    let mut s = page(DiffMode::Range, "/?repo=r&view=guide");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = files;
    s.page.diff.payload.guide = Some(guide);
    s.page.prefs_read = true;
    s.page.layout = layout;
    let mut h = connected_at(s, (w, 700.0));
    for _ in 0..10 {
        h.frame();
    }
    h
}

/// 27.png: a long guide note wraps at the visible width, however far the code scrolls sideways.
#[test]
fn a_long_guide_note_wraps_at_the_viewport() {
    for (layout, w) in [Layout::Unified, Layout::Split]
        .into_iter()
        .flat_map(|l| [1000.0, 1440.0, 2000.0].map(|w| (l, w)))
    {
        let mut h = guide_at(w, layout);
        let (x, y) = h.rt.find("s1-file-0/Header").unwrap();
        h.rt.wheel_event(rune::WheelEvent::new(-100000.0, 0.0).at(x, y + 80.0));
        for _ in 0..10 {
            h.frame();
        }
        let els = h.rt.elements();
        let rows = els
            .iter()
            .find(|e| e.key.as_deref() == Some(crate::ui::guide::view::ROWS))
            .unwrap()
            .rect;
        let note = els
            .iter()
            .find(|e| e.key.as_deref().is_some_and(|k| k.contains("/note/")) && !e.exiting)
            .unwrap_or_else(|| panic!("{layout:?}: a note row"));
        assert!(
            note.rect[0] + note.rect[2] <= rows[0] + rows[2] + 0.5,
            "{layout:?}: {:?}",
            note.rect
        );
        assert!(note.rect[3] > 61.0, "{layout:?}: one line tall: {:?}", note.rect);
    }
}

/// 30.png: a deep path ellipsizes (its directory first) and the header's right cluster keeps its size: no two of
/// the header's leaves overlap, and none ends past it.
#[test]
fn a_long_path_truncates_in_the_file_header() {
    let path = format!(
        "{}/lists/item.ts",
        "web/src/routes/workspace/reports/config/export/".repeat(4)
    );
    let diff = format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1 +1 @@\n-a\n+b\n");
    let mut s = page(DiffMode::Range, "/?repo=r");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = Arc::new(sloppy_diff::parse_diff(&diff));
    s.page.prefs_read = true;
    let mut h = connected_at(s, (900.0, 700.0));
    for _ in 0..10 {
        h.frame();
    }
    let els = h.rt.elements();
    let header = els
        .iter()
        .find(|e| e.key.as_deref().is_some_and(|k| k.ends_with("/Header")) && e.rect[3] >= 40.0 && !e.exiting)
        .expect("the file header");
    let mut leaves: Vec<_> = els
        .iter()
        .filter(|e| e.path.starts_with(&header.path) && e.path != header.path && e.rect[2] > 1.0)
        // below the canvas band that backs a floating header
        .filter(|e| e.rect[1] > header.rect[1] + 20.0)
        .filter(|e| {
            !els.iter()
                .any(|c| c.path.starts_with(&e.path) && c.path != e.path && c.rect[2] > 1.0)
        })
        .map(|e| e.rect)
        .collect();
    leaves.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let end = header.rect[0] + header.rect[2];
    assert!(leaves.len() > 3, "{leaves:?}");
    for w in leaves.windows(2) {
        assert!(w[0][0] + w[0][2] <= w[1][0] + 0.5, "overlap: {:?} {:?}", w[0], w[1]);
    }
    assert!(
        leaves.iter().all(|r| r[0] + r[2] <= end + 0.5),
        "past the header's end {end}: {leaves:?}"
    );
}

/// 25.png: while the diffs scroll sideways (a little, then all the way), the guide's own rows (the intro, a
/// step's bar and description) start at the viewport's left edge and show whole: nothing of them scrolls off.
#[test]
fn the_guide_rows_show_whole_while_the_diffs_scroll_sideways() {
    for w in [1000.0, 1440.0, 2000.0] {
        for layout in [Layout::Unified, Layout::Split] {
            let mut h = guide_at(w, layout);
            let mut lefts: HashMap<&str, f32> = HashMap::new();
            for dx in [0.0, -150.0, -100000.0] {
                let (x, y) = h.rt.find("s1-file-0/Header").unwrap();
                h.rt.wheel_event(rune::WheelEvent::new(dx, 0.0).at(x, y + 80.0));
                for _ in 0..10 {
                    h.frame();
                }
                let els = h.rt.elements();
                let at = |k: &str| els.iter().find(|e| e.key.as_deref() == Some(k) && !e.exiting);
                let rows = at(crate::ui::guide::view::ROWS).expect("the rows").rect;
                let case = format!("{layout:?} at {w}, scrolled {dx}");
                // wide, a step's bar and description are its column beside the rows: only the intro is a row
                for k in ["intro", "step-s1", "desc-s1"] {
                    let Some(e) = at(k).filter(|e| e.rect[2] > 1.0) else {
                        continue;
                    };
                    // where it starts unscrolled, inside the viewport, and it stays there
                    let left = *lefts.entry(k).or_insert(e.rect[0]);
                    assert_eq!(e.rect[0], left, "{case}: {k} moved sideways: {:?}", e.rect);
                    assert!(
                        e.rect[0] >= rows[0],
                        "{case}: {k} starts left of the viewport: {:?}",
                        e.rect
                    );
                    assert!(
                        e.rect[0] + e.rect[2] <= rows[0] + rows[2] + 0.5,
                        "{case}: {k} ends inside: {:?}",
                        e.rect
                    );
                    assert_eq!(e.visible, e.rect, "{case}: {k} shows whole");
                    // and so does everything in it
                    let cut = els.iter().find(|c| {
                        c.path.starts_with(&e.path) && !c.exiting && c.rect[2] > 0.0 && c.rect[0] < e.rect[0] - 0.5
                    });
                    assert!(
                        cut.is_none(),
                        "{case}: {k} has {:?} left of itself",
                        cut.map(|c| (&c.path, c.rect))
                    );
                }
            }
        }
    }
}

/// 26.png: a stuck step bar shows whole over the file header copy under it, whose canvas band runs under the
/// bar's foot: the topmost element at the foot is the step bar's.
#[test]
fn the_stuck_step_bar_is_drawn_over_the_file_header() {
    for layout in [Layout::Unified, Layout::Split] {
        let mut h = guide_at(1000.0, layout);
        h.scroll(crate::ui::guide::view::ROWS, -400.0);
        for _ in 0..10 {
            h.frame();
        }
        let els = h.rt.elements();
        let bar = els
            .iter()
            .find(|e| e.key.as_deref() == Some("step-overlay") && !e.exiting)
            .expect("stuck");
        let card = els
            .iter()
            .filter(|e| e.path.starts_with(&bar.path) && e.path != bar.path && e.rect[3] > 30.0)
            .map(|e| e.rect)
            .next_back()
            .expect("the bar's card");
        let header = els
            .iter()
            .find(|e| e.key.as_deref() == Some("sticky"))
            .expect("the header copy")
            .rect;
        assert!(
            header[1] < card[1] + card[3],
            "the header copy's band runs under the bar: {header:?} {card:?}"
        );
        let (x, y) = (card[0] + card[2] / 2.0, card[1] + card[3] - 3.0);
        let top =
            h.rt.element_at_in("guide-sticky", x, y)
                .expect("something at the bar's foot");
        assert!(
            top.path().contains("step-overlay"),
            "{layout:?}: {} is over the bar's foot",
            top.path()
        );
    }
}

/// 28.png: in the Guide view a comment bubble opens its ReviewCard (the shared popover) under it; Esc closes it.
#[test]
fn a_comment_bubble_opens_its_card_in_the_guide() {
    let (files, guide) = long_guide();
    let mut pr = sloppy_gh::to_pull_request(sloppy_gh::fake::RAW.clone());
    pr.threads =
        vec![serde_json::from_value(json!({
        "id": "T1", "path": "src/a.ts", "file": false, "line": 3, "startLine": null, "side": "new",
        "isResolved": false, "isOutdated": false, "canResolve": true, "diffHunk": "@@ -0,0 +1,3 @@",
        "comments": [{
            "id": "C1", "author": "ada", "avatar": "", "body": "needs a test", "createdAt": "2020-01-01T00:00:00Z",
            "url": "https://github.com/o/r/pull/1#c", "pending": false, "bodyMd": "needs a test",
        }],
    }))
    .unwrap()];
    let mut s = page(DiffMode::Pr, &format!("/?repo=r&pr={}&view=guide", pr.number));
    s.shell.data.as_mut().unwrap().inputs.pr = pr.number.to_string();
    let mut sel = selection(Some(("a", "b")));
    sel.pr = Some(pr);
    s.page.diff.payload.selection = Some(sel);
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = files;
    s.page.diff.payload.guide = Some(guide);
    s.page.prefs_read = true;
    s.page.layout = Layout::Unified;
    let mut h = connected_at(s, (1440.0, 900.0));
    h.rt.on_key = Some(crate::ui::shell::router::window_key);
    for _ in 0..10 {
        h.frame();
    }
    assert!(h.find_key("rv:T1").is_some(), "the bubble is drawn in the guide");
    h.click("rv:T1");
    for _ in 0..3 {
        h.frame();
    }
    assert_eq!(
        h.state().pr.card.card.as_ref().map(|c| c.anchor.as_str()),
        Some("rv:T1")
    );
    let els = h.rt.elements();
    let rect = |k: &str| {
        els.iter()
            .find(|e| e.key.as_deref() == Some(k) && !e.exiting)
            .unwrap_or_else(|| panic!("{k}"))
            .rect
    };
    let (marker, card) = (rect("rv:T1"), rect("review-card"));
    assert!(
        (card[1] - (marker[1] + marker[3] + 6.0)).abs() < 1.0,
        "under its bubble: {card:?} {marker:?}"
    );
    assert!(h.find_text("needs a test").is_some());
    h.key("escape");
    assert!(h.state().pr.card.card.is_none(), "Esc closes it");
}

/// Item 10 (20.png): in the Guide view the toolbar sat in the guide's middle column but was sized for the whole
/// window, so its right cluster (View, Agent) ran past the edge. Every view's toolbar ends inside the window.
#[test]
fn the_toolbar_ends_inside_the_window_in_every_view() {
    let views = [
        ("", 1000.0),
        ("&view=guide", 1000.0),
        ("", 760.0),
        ("&view=guide", 760.0),
        ("", 560.0),
        ("&view=guide", 560.0),
    ];
    for (view, w) in views {
        let mut s = page(DiffMode::Range, &format!("/?repo=r{view}"));
        s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
        s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
        s.page.diff.payload.files = files();
        s.page.diff.payload.guide = Some(guide());
        let mut h = connected_at(s, (w, 700.0));
        for _ in 0..10 {
            h.frame();
        }
        assert!(h.find_key("page-agent").is_some(), "{view} at {w}: Agent shows");
        let right =
            h.rt.elements()
                .into_iter()
                .filter(|e| e.path.contains("/view-toolbar/") && !e.exiting && e.role == "button")
                .map(|e| e.rect[0] + e.rect[2])
                .fold(0.0f32, f32::max);
        // the right cluster sits at the right, inside the window
        let reaches = right > w - 100.0;
        assert!(
            reaches && right <= w - 8.0,
            "{view} at {w}: the toolbar ends at {right}"
        );
    }
}

/// §7.4: the band's toolbar shows the tabs and the Agent button while asking; §7.5 the files layout.
#[test]
fn files_layout_and_toolbar() {
    let mut s = page(DiffMode::Range, "/?repo=r");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = files();
    let h = connected(s);
    assert!(h.find_key(files_host::VIEWPORT).is_some(), "the files host");
    assert!(h.find_key("view-toolbar").is_some());
    assert!(h.find_key("page-agent").is_some());
    assert!(h.find_text("Agent").is_some());
    assert!(
        h.find_key("page-band").is_none(),
        "SidebarLayout holds the toolbar itself"
    );
    assert!(h.find_text("+1").is_some() && h.find_text("\u{2212}1").is_some());
}

/// UI-fixes #5: a mouse drag over diff code in the real window selects it, and the chat offer shows on release.
/// Through the window root (no `on_drag` above the text) and the files host's virtual rows (the offer's
/// rects are read through the host view's `cx`).
#[test]
fn pointer_drag_selects_code_and_offers() {
    let mut s = page(DiffMode::Range, "/?repo=r");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = files();
    let mut h = connected(s);
    // the title bar's strip grows in, moving the rows down: let it land first
    for _ in 0..60 {
        h.frame();
    }
    let code = h.tree()["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["key"].as_str().is_some_and(|k| k.contains("/code/")))
        .cloned()
        .expect("a line's code text");
    let r: Vec<f32> = serde_json::from_value(code["rect"].clone()).unwrap();
    let (x, y) = (r[0] + 1.0, r[1] + r[3] / 2.0);
    h.rt.pointer_move(x, y);
    h.rt.pointer_down(x, y);
    h.frame();
    h.rt.pointer_move(x + 40.0, y);
    h.frame();
    h.rt.pointer_up(x + 40.0, y);
    for _ in 0..4 {
        h.frame();
    }
    let (path, range) = h.rt.text_selection().expect("the drag selects the code");
    assert!(
        path.ends_with(code["key"].as_str().unwrap()) && range == (0..1),
        "{path} {range:?}"
    );
    let file = &h.state().diff.page[0].key;
    assert!(h.state().diff.files[file].offer.is_some());
    assert!(h.find_key(&format!("{file}/offer")).is_some(), "the offer is drawn");
}

/// "Show the whole file" keeps the row under the stuck header on screen: the point it reads sits under the
/// full-window chats layer, so only a pick scoped to the rows list finds a code row there.
#[test]
fn whole_file_anchor_is_picked_past_the_chat_layer() {
    let body: String = (0..80).map(|i| format!("-a{i}\n+b{i}\n")).collect();
    let mut s = page(DiffMode::Range, "/?repo=r");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = Arc::new(sloppy_diff::parse_diff(&format!(
        "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1,80 +1,80 @@\n{body}"
    )));
    let mut h = connected(s);
    for _ in 0..60 {
        h.frame();
    }
    assert!(h.find_key("chat-layer").is_some());
    h.rt.wheel(700.0, 500.0, -400.0);
    h.frame();
    for _ in 0..10 {
        h.frame();
    }
    let els = h.rt.elements();
    let sticky = els
        .iter()
        .find(|e| matches!(e.key.as_deref(), Some("sticky" | "pin/file-0/Header")))
        .expect("the stuck header")
        .rect;
    let (x, y) = (sticky[0] + sticky[2] * 0.75, sticky[1] + sticky[3] + 1.0);
    let key = |e: Option<rune::Picked>| e.and_then(|e| e.key().map(str::to_owned)).unwrap_or_default();
    assert!(key(h.rt.element_at_in("files-rows", x, y)).contains("/code/"));
    assert!(
        !key(h.rt.element_at(x, y)).contains("/code/"),
        "an unscoped pick lands on a layer"
    );
}

/// R37 in the real window, under the full-window chats layer: a press in a line's gutter dragged down the same
/// side picks the lines between, and the release asks about them.
#[test]
fn gutter_drag_picks_lines_in_the_window() {
    let mut s = page(DiffMode::Range, "/?repo=r");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = Arc::new(sloppy_diff::parse_diff(
        "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n",
    ));
    let mut h = connected(s);
    for _ in 0..60 {
        h.frame();
    }
    assert!(h.find_key("chat-layer").is_some(), "the layer the pick must see past");
    let (file, hk) = {
        let p = &h.state().diff.page[0];
        (p.key.clone(), p.file().hunks[0].id.clone())
    };
    // split at this width: line 0 and line 3 on the old side
    let mid = |h: &Headless<AppState>, i: usize| {
        let e = h.find_key(&format!("{file}/gutter/{hk}/{i}/old")).expect("a gutter");
        let r: Vec<f32> = serde_json::from_value(e["rect"].clone()).unwrap();
        (r[0] + 4.0, r[1] + r[3] / 2.0)
    };
    let ((x0, y0), (x3, y3)) = (mid(&h, 0), mid(&h, 3));
    h.rt.pointer_move(x0, y0);
    h.rt.pointer_down(x0, y0);
    h.frame();
    h.rt.pointer_move(x3, y3);
    h.frame();
    h.frame();
    let d = h.state().diff.files[&file].dragged.clone().expect("still dragging");
    assert_eq!((d.hunk.as_str(), d.start, d.end), (hk.as_str(), 0, 3));
    h.rt.pointer_up(x3, y3);
    h.frame();
    let added: Vec<_> = h
        .state()
        .threads
        .adding()
        .iter()
        .filter_map(|a| sloppy_core::types::lines_of(&a.anchor))
        .map(|s| (s.start, s.end))
        .collect();
    assert_eq!(added, vec![(0, 3)], "the release asks about the pick");
}

/// The old app's rule (FileDiff's document pointerdown): an offer goes on any press outside it, on blank space
/// or on other code, whether a text selection or a gutter drag made it.
#[test]
fn a_press_beside_the_pick_clears_it() {
    let mut s = page(DiffMode::Range, "/?repo=r");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = Arc::new(sloppy_diff::parse_diff(
        "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1,3 +1,3 @@\n alpha\n-beta\n+BETA\n gamma\n",
    ));
    let mut h = connected(s);
    for _ in 0..60 {
        h.frame();
    }
    let (file, hk) = {
        let p = &h.state().diff.page[0];
        (p.key.clone(), p.file().hunks[0].id.clone())
    };
    let at = |h: &Headless<AppState>, key: &str| {
        let e = h.find_key(key).unwrap_or_else(|| panic!("no {key}"));
        let r: Vec<f32> = serde_json::from_value(e["rect"].clone()).unwrap();
        (r[0] + 2.0, r[1] + r[3] / 2.0)
    };
    let offered = |h: &Headless<AppState>| h.state().diff.files.get(&file).is_some_and(|f| f.offer.is_some());
    let pick = |h: &mut Headless<AppState>| {
        let (x, y) = at(h, &format!("{file}/code/{hk}/0/old"));
        h.rt.pointer_move(x, y);
        h.rt.pointer_down(x, y);
        h.frame();
        h.rt.pointer_move(x + 30.0, y);
        h.frame();
        h.rt.pointer_up(x + 30.0, y);
        for _ in 0..4 {
            h.frame();
        }
        assert!(offered(h), "the selection offers");
    };
    let press = |h: &mut Headless<AppState>, (x, y): (f32, f32)| {
        h.rt.pointer_move(x, y);
        h.rt.pointer_down(x, y);
        h.frame();
        h.rt.pointer_up(x, y);
        for _ in 0..4 {
            h.frame();
        }
    };
    pick(&mut h);
    // blank space under the rows
    let (_, y) = at(&h, &format!("{file}/code/{hk}/3/old"));
    press(&mut h, (700.0, y + 200.0));
    assert!(!offered(&h), "a press on blank space clears the pick");
    pick(&mut h);
    let other = at(&h, &format!("{file}/code/{hk}/3/new"));
    press(&mut h, other);
    assert!(!offered(&h), "a press on other code clears the pick");

    // a gutter drag's offer (on a pull request) has no text selection to go with
    let dragged = |h: &mut Headless<AppState>| {
        let (file, hk) = (file.clone(), hk.clone());
        run(h, move |s, _| {
            s.diff.files.entry(file).or_default().offer = Some(crate::ui::diff::view_state::Offer {
                span: crate::ui::chats::rows::span(&hk, 0, 1, Some(sloppy_core::types::Side::Old)),
                top: f32::NAN,
                left: 300.0,
            })
        });
        h.frame();
        assert!(offered(h));
    };
    dragged(&mut h);
    press(&mut h, (700.0, y + 200.0));
    assert!(!offered(&h), "a press on blank space clears a dragged pick");
    dragged(&mut h);
    press(&mut h, other);
    assert!(!offered(&h), "a press on code clears a dragged pick");

    // a double click selects a word: the press that makes the pick keeps it
    let (x, y) = at(&h, &format!("{file}/code/{hk}/0/old"));
    press(&mut h, (x + 4.0, y));
    press(&mut h, (x + 4.0, y));
    assert!(h.rt.text_selection().is_some(), "a double click selects");
    assert!(offered(&h), "and offers");
}

/// §7.6: error card; with no branches it offers the repositories.
#[test]
fn error_card_states() {
    let mut s = page(DiffMode::Worktree, "/?repo=r");
    s.page.diff.payload.error = Some("not a git repository".into());
    s.shell.data.as_mut().unwrap().branches = vec![sloppy_core::types::Branch {
        name: "main".into(),
        kind: BranchKind::Local,
        sha: "s".into(),
        current: true,
        date: String::new(),
        subject: String::new(),
    }];
    let h = connected(s);
    assert!(h.find_text("Couldn't read a diff").is_some());
    assert!(h.find_text("not a git repository").is_some());
    assert!(h.find_text("Pick one of the repositories on this machine:").is_none());
    assert!(h.find_key("view-toolbar").is_none(), "no view nav on an error");
}

/// D1-R86 ⟂ D1-R85: the no-guide block opens the dialog over the range on screen.
#[test]
fn generate_opens_the_dialog_on_screen() {
    let mut s = page(DiffMode::Range, "/?repo=r&view=guide");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    let mut h = connected(s);
    assert!(h.find_text("No guide for this range yet").is_some());
    h.click("page-generate");
    assert_eq!(h.state().page.dialog, Some(GuideDialogMode::OnScreen));
    assert!(h.find_key("stub/GuideDialog").is_some() || h.find_key("guide-dialog").is_some());
}

/// Find sits in the view toolbar's row, before View: a round search button that widens into the field. Below the
/// toolbar it hung over the body, where a guide's stuck step title (raised) covered it beside the agent panel.
#[test]
fn find_widens_in_the_toolbar_before_view() {
    for (view, w) in [("", 1400.0), ("&view=guide", 1400.0), ("&view=guide", 900.0)] {
        let mut s = page(DiffMode::Range, &format!("/?repo=r{view}"));
        s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
        s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
        s.page.diff.payload.files = files();
        s.page.diff.payload.guide = Some(guide());
        s.threads.panel = true;
        let mut h = connected_at(s, (w, 800.0));
        let rect = |h: &Headless<AppState>, k: &str| {
            h.rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some(k) && !e.exiting)
                .unwrap_or_else(|| panic!("{view} at {w}: {k}"))
                .rect
        };
        let case = format!("{view} at {w}");
        let (bar, closed, menu) = (
            rect(&h, "view-toolbar"),
            rect(&h, "find"),
            rect(&h, "changes-toolbar/trigger"),
        );
        assert_eq!((closed[2], closed[3]), (32.0, 32.0), "{case}: a round button");
        // every button in the row is the segmented control's 32 tall track
        for k in ["changes-toolbar/trigger", "page-agent"] {
            assert_eq!(rect(&h, k)[3], 32.0, "{case}: {k}");
        }
        assert!(h.find_key("find-bar").is_none(), "{case}");
        run(&mut h, |s, tx| crate::ui::diff::find_bar::open(&mut s.diff, tx));
        for _ in 0..30 {
            h.frame();
        }
        let (open, field) = (rect(&h, "find"), rect(&h, "find#field"));
        assert!(open[2] > 200.0, "{case}: widened, {open:?}");
        let close = rect(&h, "find/close");
        assert_eq!(
            (close[3], open[0] + open[2] - close[0] - close[2], close[1] - open[1]),
            (24.0, 4.0, 4.0),
            "{case}: the close button a UNIT inside the border, {close:?} {open:?}"
        );
        assert!(field[2] >= 96.0, "{case}: room to type, {field:?}");
        assert!(
            open[1] >= bar[1] && open[1] + open[3] <= bar[1] + bar[3],
            "{case}: in the toolbar's row, {open:?} {bar:?}"
        );
        assert!(
            open[0] + open[2] <= menu[0] - 8.0,
            "{case}: before View, {open:?} {menu:?}"
        );
        assert_eq!(open[0] + open[2], closed[0] + closed[2], "{case}: it widens leftwards");
    }
}
