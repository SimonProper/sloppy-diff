//! Repo browsing (POC): ⌘P finds any file at the shown rev by fzf; the one picked is read whole and shown in
//! the files view as a diff of one hunk that changes nothing. Esc, or a file picked in the sidebar, goes back.
//! The agents page keeps its session and shows the file in a panel beside it (`panel`).

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use rune::{
    Cx, El, GrowthSpec, Key, KeyEvent, ScrollSpec, SelectionChange, TextEdit, TextSelection, TextStyle, Tx, col, rich,
    row, text, text_input,
};
use sloppy_agents::fuzzy::fzf;
use sloppy_core::types::{Anchor, DiffFile, DiffLine, WholeFile};

use super::files_host;
use crate::AppState;
use crate::actions::Action;
use crate::nav::Route;
use crate::ui::agents::palette::marked;
use crate::ui::chat::lines_chip::lines_chip;
use crate::ui::chat::{ChatHeader, Expand, chat_header};
use crate::ui::diff::model::ROW;
use crate::ui::diff::rows::code;
use crate::ui::diff::select::offer_place;
use crate::ui::visual::primitives::dialog;
use crate::ui::visual::{Radius, space, t, ty};

const LIST: &str = "page/files-finder/list";
const SHOWN: usize = 50;

/// A path that matched: the matched char positions in its folder and in its name.
struct Hit {
    dir: String,
    name: String,
    in_dir: Vec<usize>,
    in_name: Vec<usize>,
}

impl Hit {
    fn path(&self) -> String {
        if self.dir.is_empty() {
            self.name.clone()
        } else {
            format!("{}/{}", self.dir, self.name)
        }
    }
}

#[derive(Default)]
pub struct Browse {
    finding: bool,
    query: TextEdit,
    picked: usize,
    /// the (repo, rev) the paths and the file are of; "" is the working tree
    of: (String, String),
    /// None while they're listed
    paths: Option<Result<Arc<Vec<String>>, String>>,
    /// the paths changed (the diff's files, or what the working tree changed): first among equals, so they're
    /// what an empty query lists
    changed: HashSet<String>,
    /// the best of `paths` for `query`, kept so a view pass doesn't score every path
    hits: Rc<Vec<Hit>>,
    /// the file open: its path, then it as a diff (None while it's read)
    file: Option<(String, Option<Result<Arc<Vec<DiffFile>>, String>>)>,
    /// bumped per content shown, a file read again too: the host's `files_version`
    version: u64,
    /// bumped per file chosen: what the panel's rows and viewport are keyed by, so one read again stays mounted
    /// and where it's scrolled to
    chosen: u64,
    /// bumped per read started: only the last one's file is shown
    reading: u64,
    /// the agents page's panel, as dragged
    pub panel_width: Option<f32>,
    /// the agents page's file in the session's place, not beside it
    pub wide: bool,
    /// the lines selected in the panel: "Add to chat" is offered under them
    sel: Option<Anchor>,
    /// lines added for the agent, sent with the next message (`with_picks`)
    picks: Vec<Anchor>,
}

impl Browse {
    pub fn finding(&self) -> bool {
        self.finding
    }

    /// Back to the diff.
    pub fn close(&mut self) {
        self.file = None;
    }
}

/// What the files view shows in the diff's place.
pub struct Shown {
    pub files: Arc<Vec<DiffFile>>,
    pub files_version: u64,
    /// the same for as long as it's the same file, read again or not
    pub chosen: u64,
    /// in place of the file: it's being read, or why it can't be shown
    pub note: Option<String>,
}

/// The file open, when it's of this repo and rev.
pub fn shown(s: &AppState, repo: &str, rev: &str) -> Option<Shown> {
    let b = &s.page.browse;
    let (path, file) = b.file.as_ref().filter(|_| b.of.0 == repo && b.of.1 == rev)?;
    let (files, note) = match file {
        Some(Ok(files)) => (files.clone(), None),
        Some(Err(e)) => (Arc::default(), Some(format!("{path}: {e}"))),
        None => (Arc::default(), Some(format!("Reading {path}"))),
    };
    Some(Shown {
        files,
        // far from the diff's own versions
        files_version: u64::MAX - b.version,
        chosen: b.chosen,
        note,
    })
}

fn rehit(b: &mut Browse) {
    let Some(Ok(paths)) = &b.paths else {
        b.hits = Rc::default();
        return;
    };
    let m = fzf(&b.query.text);
    let mut hits: Vec<_> = paths.iter().filter_map(|p| Some((p, m(p)?))).collect();
    // among equals the changed files first, then the shorter path: `mod.rs` before `a/b/mod.rs`
    hits.sort_by_key(|(p, h)| (Reverse(h.score), !b.changed.contains(*p), p.len()));
    let hits = hits.into_iter().take(SHOWN).map(|(p, h)| {
        let (dir, name) = p.rsplit_once('/').unwrap_or(("", p));
        let n = if dir.is_empty() { 0 } else { dir.chars().count() + 1 };
        Hit {
            dir: dir.into(),
            name: name.into(),
            in_dir: h.positions.iter().copied().filter(|i| *i + 1 < n).collect(),
            in_name: h.positions.iter().filter(|i| **i >= n).map(|i| i - n).collect(),
        }
    });
    b.hits = Rc::new(hits.collect());
    b.picked = 0;
}

/// ⌘P: the finder opens on this repo and rev's files, listed again each time (the working tree's change).
fn toggle(s: &mut AppState, repo: &str, rev: &str, diff: &[DiffFile]) {
    let b = &mut s.page.browse;
    b.finding = !b.finding;
    if !b.finding {
        return;
    }
    b.query = TextEdit::default();
    b.query.focused = true;
    let of = (repo.to_string(), rev.to_string());
    if b.of != of {
        (b.paths, b.file) = (None, None);
        b.of = of.clone();
    }
    let changed: HashSet<String> = diff.iter().map(|f| f.new_path.clone()).collect();
    b.changed = changed.clone();
    rehit(b);
    s.shell.bridge().clone().command(
        async move {
            let root = sloppy_git::repo_root(&of.0).await?;
            let paths = sloppy_git::list_files(&root, &of.1).await?;
            // without a diff (the agents page), what the working tree changed and added
            let changed = if changed.is_empty() && of.1.is_empty() {
                let args = ["ls-files", "-z", "--modified", "--others", "--exclude-standard"];
                let out = sloppy_git::git(&root, &args).await.unwrap_or_default();
                out.split('\0').map(str::to_string).collect()
            } else {
                changed
            };
            Ok((of, paths, changed))
        },
        |s: &mut AppState, _, got| {
            let b = &mut s.page.browse;
            match got {
                Ok((of, paths, changed)) if of == b.of => {
                    b.paths = Some(Ok(Arc::new(paths)));
                    b.changed = changed;
                }
                Ok(_) => return,
                Err(e) => b.paths = Some(Err(e.to_string())),
            }
            rehit(b);
        },
    );
}

fn choose(s: &mut AppState, path: String) {
    let b = &mut s.page.browse;
    b.finding = false;
    b.version += 1;
    b.chosen += 1;
    b.sel = None;
    b.file = Some((path.clone(), None));
    read(s, path, true);
}

/// The working trees at these paths changed: the file open from one is read again. What's shown stays until it's
/// read, and stays where it's scrolled to.
pub fn reread(s: &mut AppState, changed: &[String]) {
    let b = &s.page.browse;
    // one still being read is read as it is now
    let Some((path, Some(_))) = &b.file else { return };
    if b.of.1.is_empty() && changed.contains(&b.of.0) {
        read(s, path.clone(), false);
    }
}

/// Reads the file open; `top`: it's another file, shown from its first line.
fn read(s: &mut AppState, path: String, top: bool) {
    let b = &mut s.page.browse;
    b.reading += 1;
    let ((repo, rev), reading) = (b.of.clone(), b.reading);
    s.shell.bridge().clone().command(
        // ponytail: the whole file is read and highlighted whatever its size; cap it (1 MB, as the others do)
        // in `read_file_at` once a generated file stalls this
        async move { sloppy_diff::get_whole_file(&repo, &rev, &path).await.map(|w| (path, w)) },
        move |s: &mut AppState, tx, got| landed(s, tx, reading, top, got.map_err(|e| e.to_string())),
    );
}

/// The read numbered `reading` is done: its file shown, unless another was started since or the file was closed.
fn landed(s: &mut AppState, tx: &mut Tx, reading: u64, top: bool, got: Result<(String, WholeFile), String>) {
    let b = &mut s.page.browse;
    if b.reading != reading || b.file.is_none() {
        return;
    }
    let got = got.and_then(|(path, w)| {
        if w.text.iter().any(|l| l.contains('\0')) {
            return Err("a binary file, not shown".to_string());
        }
        Ok((Arc::new(vec![sloppy_chat::whole_as_diff(&path, &w)]), path))
    });
    // read again and as it was: nothing to show anew
    if let (Ok((files, _)), Some((_, Some(Ok(shown))))) = (&got, &b.file)
        && files == shown
    {
        return;
    }
    b.version += 1;
    b.file = match got {
        Ok((files, path)) => Some((path, Some(Ok(files)))),
        Err(e) => b.file.take().map(|(path, _)| (path, Some(Err(e)))),
    };
    if top && s.shell.location().route == Route::Diff {
        tx.scroll_to_instant(files_host::VIEWPORT, 0.0, 0.0);
    }
}

/// ⌘P finds a file (global, so it closes the finder it opened); Esc leaves the file open for the diff.
/// `diff`: the files of the diff shown, the first listed.
pub fn actions(repo: &str, rev: &str, diff: Arc<Vec<DiffFile>>) -> (Action, Action) {
    let (repo, rev) = (repo.to_string(), rev.to_string());
    let find = Action::new("files.find", "Find a file", move |s, _| toggle(s, &repo, &rev, &diff)).keys(&["mod+p"]);
    let close = Action::new("files.close", "Back to the diff", |s, _| s.page.browse.close())
        .keys(&["escape"])
        .when(|s| s.page.browse.file.is_some());
    (find, close)
}

/// The lines a selection in the panel covers, as the diff's picked lines are: both ends in code rows (keyed
/// `…/{line}/code`). Ending at the very start of a later row (a triple click) leaves that row out.
fn picked(sel: &TextSelection, path: &str, lines: &[DiffLine]) -> Option<Anchor> {
    let at = |t: &rune::SelectedText| {
        t.key()?
            .strip_suffix("/code")?
            .rsplit('/')
            .next()?
            .parse::<usize>()
            .ok()
    };
    let (first, last) = (sel.texts().first()?, sel.texts().last()?);
    let (a, mut b) = (at(first)?, at(last)?);
    if b > a && last.range() == (0..0) {
        b -= 1;
    }
    let code: Vec<String> = lines.get(a..=b)?.iter().map(|l| format!(" {}", l.text)).collect();
    Some(Anchor {
        hunk: None,
        start: Some(a as u32 + 1),
        end: Some(b as u32 + 1),
        side: None,
        path: path.into(),
        label: if a == b {
            format!("line {}", a + 1)
        } else {
            format!("lines {}–{}", a + 1, b + 1)
        },
        code: code.join("\n"),
    })
}

/// "Add to chat", hung under the selection as the diff's offer is: pressing it keeps the selection until the
/// lines are taken.
fn add_offer() -> El {
    let th = t();
    row()
        .key("browse-panel/add")
        .role("button")
        .label("Add to chat")
        .h(26.0)
        .items_center()
        .radius(13.0)
        .border(1.0, th.line)
        .fill(th.surface)
        .px(10.0)
        .raise()
        .keeps_text_selection()
        .child(text("Add to chat").font(TextStyle::new(12.0, 500.0)).color(th.fg))
        .on_press_tx(|s: &mut AppState, tx: &mut Tx| {
            let b = &mut s.page.browse;
            if let Some(a) = b.sel.take()
                && !b.picks.contains(&a)
            {
                b.picks.push(a);
            }
            tx.clear_text_selection();
        })
}

/// The lines added for the agent as chips, above its field; × takes one out.
pub fn picks(s: &AppState) -> El {
    let chips = s.page.browse.picks.iter().enumerate().map(|(n, a)| {
        let remove = Rc::new(move |s: &mut AppState, _: &mut Tx| {
            if n < s.page.browse.picks.len() {
                s.page.browse.picks.remove(n);
            }
        });
        lines_chip(format!("browse-picks/{n}"), a, None, Some(remove))
    });
    let chips: Vec<El> = chips.collect();
    if chips.is_empty() {
        return rune::el();
    }
    row().key("browse-picks").flex_wrap().gap(6.0).pb(8.0).children(chips)
}

/// `text` as it's sent: the added lines before it, written as the diff's are so they read back as chips.
pub fn with_picks(s: &mut AppState, text: &str) -> String {
    let parts = std::mem::take(&mut s.page.browse.picks)
        .into_iter()
        .map(|a| format!("{} of `{}`:\n\n```diff\n{}\n```", a.label, a.path, a.code));
    parts.chain([text.to_string()]).collect::<Vec<_>>().join("\n\n")
}

/// The file open as a panel's card, for a page that keeps its own body beside it (the agents page's session):
/// its name and folder, then its lines, wrapped to the panel.
pub fn panel(s: &AppState, cx: &Cx<AppState>, repo: &str, rev: &str) -> Option<El> {
    let b = shown(s, repo, rev)?;
    let th = t();
    let path = &s.page.browse.file.as_ref()?.0;
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    let header = chat_header(ChatHeader {
        key: "browse-panel".into(),
        title: name.into(),
        detail: dir.into(),
        on_close: Some(Rc::new(|s: &mut AppState, _: &mut Tx| s.page.browse.close())),
        expand: Some(Expand {
            title: if s.page.browse.wide {
                "Show it beside the session".into()
            } else {
                "Show it in the session's place".into()
            },
            on: Some(Rc::new(|s: &mut AppState, _: &mut Tx| {
                s.page.browse.wide = !s.page.browse.wide
            })),
            href: None,
        }),
        ..ChatHeader::default()
    });
    let lines = b
        .files
        .first()
        .and_then(|f| f.hunks.first())
        .map_or(0, |h| h.lines.len());
    let body = if let Some(note) = b.note {
        col()
            .padding(16.0)
            .child(text(note).font(ty::ROW).color(th.muted).wrap())
    } else {
        let (files, version, chosen) = (b.files.clone(), b.files_version, b.chosen);
        let (of, path) = (b.files.clone(), path.clone());
        let gutter = lines.to_string().len();
        // "Add to chat" just under where the selection ends on screen, as the diff's offer (R41): placed from the
        // selection's own boxes, so a wrapped line or a narrower panel doesn't move it off the selection. It's
        // a child of the last line's row, so it scrolls with it: (row index, left, top) inside that row.
        let offer = s.page.browse.sel.as_ref().and_then(|a| {
            let i = a.end? as usize - 1;
            let r = cx.window_layout(&format!("browse-panel/{chosen}/{i}"))?;
            // the lowest box, the rightmost of those: where the selection ends. Out of sight: the row's end
            let ends = cx.selection_rects().into_iter().map(|x| (x[1] + x[3], x[0] + x[2]));
            let (bottom, right) = ends
                .fold(None, |m: Option<(f32, f32)>, p| {
                    Some(m.map_or(p, |m| if p > m { p } else { m }))
                })
                .unwrap_or((r[1] + r[3], r[0] + r[2]));
            let (top, left) = offer_place(bottom, right, r[0], r[0] + r[2], false);
            Some((i, left - r[0], top - r[1]))
        });
        let list = col()
            .key("browse-panel/rows")
            .w_full()
            .py(8.0)
            .selection_group(true)
            .on_selection_change(move |s: &mut AppState, ch: &SelectionChange, tx: &mut Tx| {
                let sel = ch
                    .selection()
                    .filter(|_| !ch.dragging())
                    .and_then(|sel| picked(sel, &path, &of[0].hunks[0].lines));
                // offered once the drag ends, gone with the selection (the diff's R39 / R45)
                if s.page.browse.sel != sel {
                    s.page.browse.sel = sel;
                } else {
                    tx.live_only();
                }
            })
            .growth(GrowthSpec::default())
            .virtual_rows(
                lines,
                ROW,
                move |_, i| Cow::Owned(format!("browse-panel/{chosen}/{i}")),
                move |s: &AppState, i| {
                    let th = t();
                    let c = code(&th, &files[0].hunks[0].lines[i], false, &[]);
                    let offer = offer.filter(|o| o.0 == i).map(|o| add_offer().absolute(o.1, o.2));
                    row()
                        .key(format!("browse-panel/{chosen}/{i}"))
                        .w_full()
                        .items_start()
                        .child(
                            text(format!("{:>gutter$}", i + 1))
                                .font(ty::CODE)
                                .color(th.faint)
                                .pl(12.0)
                                .selectable(false)
                                .a11y_hidden(),
                        )
                        .child(
                            rich(c.text, c.spans)
                                .key(format!("browse-panel/{chosen}/{i}/code"))
                                .font(ty::CODE)
                                .color(th.fg)
                                .pl(12.0)
                                .pr(12.0)
                                .selectable(true)
                                .wrap_anywhere()
                                .grow(1.0)
                                .shrink()
                                .min_w(0.0),
                        )
                        .children(offer)
                },
            )
            .virtual_rows_version(version);
        // keyed by the file: another one starts at its top
        col()
            .key(format!("browse-panel/viewport/{chosen}"))
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .scroll(ScrollSpec { stick_bottom: false })
            .child(list)
    };
    Some(col().w_full().h_full().min_h(0.0).child(header).child(body))
}

/// Shown while `finding`: the agents page's palette, over paths.
pub fn finder(s: &AppState) -> [El; 2] {
    let t = t();
    let b = &s.page.browse;
    let hits = b.hits.clone();
    let n = hits.len();
    let picked = b.picked.min(n.saturating_sub(1));
    let all = hits.clone();
    let field = text_input(&b.query, TextStyle::new(14.0, 400.0))
        .single_line()
        .key("page/files-finder#field")
        .role("combobox")
        .label("Find a file")
        .placeholder("Find a file, by its path", t.faint)
        .w_full()
        .py(space::centre_y(48.0, TextStyle::new(14.0, 400.0)))
        .px(16.0)
        .on_edit(|s: &mut AppState| &mut s.page.browse.query)
        .on_input_change(|s: &mut AppState, _: &mut Tx| rehit(&mut s.page.browse))
        .on_input_key(move |s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| {
            let ctrl = ev.mods.ctrl && !ev.mods.cmd;
            let step = match &ev.key {
                Key::Down => 1,
                Key::Up => -1,
                Key::Text(c) if ctrl && c == "n" => 1,
                Key::Text(c) if ctrl && c == "p" => -1,
                Key::Enter => {
                    let i = s.page.browse.picked.min(n.saturating_sub(1));
                    if let Some(h) = all.get(i) {
                        choose(s, h.path());
                    }
                    return true;
                }
                _ => return false,
            };
            if n > 0 {
                let i = (s.page.browse.picked.min(n - 1) as i64 + step).rem_euclid(n as i64) as usize;
                s.page.browse.picked = i;
                // unscoped: the scope is matched against one path segment, and LIST has slashes; the row key is unique
                tx.scroll_into_view(format!("{LIST}/{i}"));
            }
            true
        });
    let rows: Vec<El> = hits
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let on = i == picked;
            let mut r = row()
                .key(format!("{LIST}/{i}"))
                .role("option")
                .w_full()
                .gap(10.0)
                .items_center()
                .px(10.0)
                .py(6.0)
                .radius(t.radius(Radius::Lg))
                .child(marked(&h.name, &h.in_name, ty::ROW).color(if on { t.fg } else { t.muted }))
                .child(
                    marked(&h.dir, &h.in_dir, TextStyle::new(11.0, 400.0).mono())
                        .color(t.muted)
                        .grow(1.0)
                        .min_w(0.0),
                );
            if on {
                r = r.fill(t.subtle);
            }
            let path = h.path();
            r.on_hover(move |s: &mut AppState| s.page.browse.picked = i)
                .on_press_tx(move |s: &mut AppState, _: &mut Tx| choose(s, path.clone()))
        })
        .collect();
    let list = if rows.is_empty() {
        let what = match &b.paths {
            None => "Listing the files".to_string(),
            Some(Err(e)) => e.clone(),
            Some(Ok(_)) => "No file matches".to_string(),
        };
        col()
            .w_full()
            .px(12.0)
            .py(24.0)
            .items_center()
            .child(text(what).key("page/files-finder/empty").font(ty::ROW).color(t.muted))
    } else {
        col()
            .key(LIST)
            .role("listbox")
            .w_full()
            .max_h(448.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .padding(6.0)
            .children(rows)
    };
    let foot = row()
        .w_full()
        .px(16.0)
        .py(8.0)
        .gap(12.0)
        .children(["↑↓ to pick", "↵ to open", "esc to close"].map(|x| text(x).font(ty::META).color(t.muted)));
    let rule = || rune::el().w_full().h(1.0).fill(t.line).a11y_hidden();
    let card = col()
        .label("Find a file")
        .child(field)
        .child(rule())
        .child(list)
        .child(rule())
        .child(foot);
    dialog("page/files-finder", Some(2.0 * 44.0 + space::GAP), 768.0, card, |s| {
        s.page.browse.finding = false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_split_the_path_and_put_the_shorter_first() {
        let mut b = Browse {
            paths: Some(Ok(Arc::new(vec![
                "a/b/mod.rs".into(),
                "mod.rs".into(),
                "a/other.rs".into(),
            ]))),
            ..Browse::default()
        };
        b.query.text = "mod".into();
        rehit(&mut b);
        let got: Vec<String> = b.hits.iter().map(Hit::path).collect();
        assert_eq!(got, ["mod.rs", "a/b/mod.rs"]);
        assert_eq!(b.hits[1].in_name, [0, 1, 2]);
        assert!(b.hits[1].in_dir.is_empty());
        // nothing typed: the changed file first, however deep
        b.query.text.clear();
        b.changed = HashSet::from(["a/other.rs".to_string()]);
        rehit(&mut b);
        assert_eq!(b.hits[0].path(), "a/other.rs");
    }

    /// 400 lines, the 151st as given: long enough to scroll.
    fn whole(line: &str) -> Result<(String, WholeFile), String> {
        let mut text: Vec<String> = (1..=400).map(|i| format!("line {i}")).collect();
        text[150] = line.into();
        Ok(("a.rs".into(), WholeFile { text, tokens: vec![] }))
    }

    #[test]
    fn a_file_read_again_stays_mounted_and_where_its_scrolled_to() {
        use crate::testing::Headless;
        sloppy_core::init_for_tests();
        fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
            col().size(600.0, 400.0).children(panel(s, cx, "/r", ""))
        }
        let mut h = Headless::new(AppState::default(), view, (600.0, 400.0));
        let b = &mut h.state_mut().page.browse;
        b.of = ("/r".into(), String::new());
        b.file = Some(("a.rs".into(), None));
        h.rt.update(|s, tx| landed(s, tx, 0, true, whole("as it was")));
        h.frame();
        h.scroll("browse-panel/viewport/0", -150.0 * ROW);
        h.frame();
        let row = |h: &Headless<AppState>| h.find_key("browse-panel/0/150").map(|e| e["rect"].clone());
        let at = row(&h).expect("scrolled to line 151");
        assert!(h.find_text("as it was").is_some());

        // the agent's edit: the same file, read again
        h.rt.update(|s, tx| landed(s, tx, 0, false, whole("as the agent left it")));
        h.frame();
        h.frame();
        assert!(h.find_text("as the agent left it").is_some(), "the new text is shown");
        assert!(h.find_text("as it was").is_none());
        assert_eq!(row(&h), Some(at), "the same row, mounted where it was");
        assert!(
            h.find_key("browse-panel/viewport/0").is_some(),
            "the viewport wasn't remounted"
        );
        // read again and found as it was: nothing shown anew
        let version = h.state().page.browse.version;
        h.rt.update(|s, tx| landed(s, tx, 0, false, whole("as the agent left it")));
        assert_eq!(h.state().page.browse.version, version);
    }

    #[test]
    fn picks_are_sent_as_the_diffs_lines_and_read_back() {
        let mut s = AppState::default();
        s.page.browse.picks.push(Anchor {
            hunk: None,
            start: Some(2),
            end: Some(3),
            side: None,
            path: "a/b.rs".into(),
            label: "lines 2–3".into(),
            code: " one\n two".into(),
        });
        let sent = with_picks(&mut s, "why?");
        assert!(s.page.browse.picks.is_empty());
        let (picked, rest) = sloppy_chat::split_picked(&sent);
        assert_eq!(rest, "why?");
        assert_eq!(
            (
                picked[0].path.as_str(),
                picked[0].label.as_str(),
                picked[0].code.as_str()
            ),
            ("a/b.rs", "lines 2–3", " one\n two")
        );
    }
}
