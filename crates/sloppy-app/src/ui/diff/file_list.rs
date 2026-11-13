//! owner: D3b-WP5 — 31 R62–R66: FileList, FileListState
#![allow(clippy::type_complexity)] // the 31 §3 `Rc<dyn Fn(&mut S, ..)>` callback shapes (gaps/D3b-WP0.md 4)

use std::collections::HashSet;
use std::rc::Rc;

use rune::{
    Curve, El, Key, LiveRegion, ScrollSpec, Shadow, Span, TextEdit, TextStyle, Tx, col, edit_access, el, rich, row,
    text, text_input,
};
use sloppy_core::prefs::{Prefs, keys, prefs};
use sloppy_core::types::DiffFile;
use sloppy_diff::TreeNode;
use sloppy_diff::path::{display_path, split_path};

use super::view_state::Lens;
use crate::ui::visual::current::t;
use crate::ui::visual::icons::{Icon, icon};
use crate::ui::visual::motion::{TW_DEFAULT, TW_DURATION};
use crate::ui::visual::primitives::button::{Look, Size, Variant, button};
use crate::ui::visual::primitives::path_text::path_text;
use crate::ui::visual::primitives::search_field;
use crate::ui::visual::primitives::segmented::{Opt, Segmented, segmented};
use crate::ui::visual::primitives::status_badge::status_badge;
use crate::ui::visual::theme::{Radius, Theme};
use crate::ui::visual::type_ as ty;

/// Folders stick at the top while their files scroll, nested ones stacked under their parent;
/// capped so the stack can't take over the list (R65).
const STICKY_DEPTH: usize = 3;
/// A folder row's height, what each level of the stack is offset by.
const ROW: f32 = 28.0;
/// The widest a list row's file name holds before it gives way too.
const NAME_MAX: f32 = 160.0;
/// The scrolling list (R66 reveals inside it only).
const LIST: &str = "file-list-rows";
const STATS: TextStyle = TextStyle::new(10.5, 400.0).mono().features(ty::TNUM).lh(15.75);

/// `AppState.file_list` (31 §3).
pub struct FileListState {
    pub query: String,
    pub view: ListView,
    pub folded: HashSet<String>,
    pub search_folded: HashSet<String>,
    /// the search field's model; `query` follows its text
    edit: TextEdit,
    /// None = the app's `prefs()`
    prefs: Option<&'static Prefs>,
}

/// The `file-list-view` pref (R62): `"list"` or anything else = tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ListView {
    List,
    #[default]
    Tree,
}

impl Default for FileListState {
    /// Reads the `file-list-view` pref (a per-browser preference in the old app).
    fn default() -> Self {
        Self::load(None)
    }
}

impl FileListState {
    /// A state over another `Prefs` (tests).
    pub fn with_prefs(prefs: &'static Prefs) -> Self {
        Self::load(Some(prefs))
    }

    fn load(store: Option<&'static Prefs>) -> Self {
        let stored = store.unwrap_or_else(prefs).get_str(keys::FILE_LIST_VIEW);
        FileListState {
            query: String::new(),
            view: if stored.as_deref() == Some("list") {
                ListView::List
            } else {
                ListView::Tree
            },
            folded: HashSet::new(),
            search_folded: HashSet::new(),
            edit: TextEdit::default(),
            prefs: store,
        }
    }

    /// R63: a new query clears the search folds.
    fn search(&mut self, value: &str) {
        if self.edit.text != value {
            self.edit.replace_text(value);
        }
        self.query = value.to_owned();
        self.search_folded.clear();
    }

    fn choose(&mut self, view: ListView) {
        self.view = view;
        let value = if view == ListView::List { "list" } else { "tree" };
        self.prefs.unwrap_or_else(prefs).set_str(keys::FILE_LIST_VIEW, value);
    }

    /// R64: a click toggles the folder in the folds in use (the search ones while filtering).
    fn fold(&mut self, path: &str) {
        let folds = if filter_of(&self.query).is_empty() {
            &mut self.folded
        } else {
            &mut self.search_folded
        };
        if !folds.remove(path) {
            folds.insert(path.to_owned());
        }
    }
}

fn filter_of(query: &str) -> String {
    sloppy_core::js::js_trim(query).to_lowercase()
}

/// R63: indices of the files whose new or old path contains the filter, in input order.
fn matching(files: &[DiffFile], filter: &str) -> Vec<usize> {
    (0..files.len())
        .filter(|&i| {
            let f = &files[i];
            filter.is_empty()
                || f.new_path.to_lowercase().contains(filter)
                || f.old_path.to_lowercase().contains(filter)
        })
        .collect()
}

/// GAP(D3b-WP5-1): `s` is new (31 §3 has no way to read the state); house style `(s, .., props)`.
pub fn file_list<S: 'static>(
    s: &S,
    files: &[DiffFile],
    current: Option<&str>,
    state: Lens<S, FileListState>,
    on_pick: Rc<dyn Fn(&mut S, &str /*file id*/)>,
) -> El {
    let t = t();
    let (get, get_mut) = state;
    let st = get(s);
    let filter = filter_of(&st.query);
    let shown = matching(files, &filter);

    // 40.png: as tall as the panel's Fold row, the switch on the panel's right inset (where Fold and the field
    // end), the title on the rows' text
    let header = row()
        .h(44.0)
        .pl(16.0)
        .pr(8.0)
        .items_center()
        .child(
            text(format!("Files · {}", files.len()).to_uppercase())
                .font(ty::EYEBROW)
                .color(t.faint),
        )
        .child(el().grow(1.0))
        .child(segmented(Segmented {
            size: Size::Sm,
            text: Size::Sm,
            label: Some("File list view".into()),
            icon_only: true,
            before: Some(view_icon),
            ..Segmented::new(
                vec![
                    Opt {
                        value: ListView::List,
                        label: "Flat list".into(),
                        title: None,
                    },
                    Opt {
                        value: ListView::Tree,
                        label: "Folder tree".into(),
                        title: None,
                    },
                ],
                st.view,
                Rc::new(move |s: &mut S, _: &mut Tx, v| get_mut(s).choose(v)),
            )
        }))
        .children(current.map(|id| reveal_marker::<S>(id)));

    let mut field = search_field(
        st.edit.focused,
        text_input(&st.edit, ty::UI)
            .single_line()
            .key("file-list/search#field")
            .label("Find a changed file by name or path")
            .placeholder("Find file…", t.faint)
            .color(t.fg)
            .grow(1.0)
            .min_w(0.0)
            .on_edit(edit_access(move |s: &mut S| &mut get_mut(s).edit))
            .on_input_change(move |s: &mut S, _: &mut Tx| {
                let st = get_mut(s);
                let value = st.edit.text.clone();
                st.search(&value);
            })
            .on_input_key(move |s: &mut S, ev: &rune::KeyEvent, _: &mut Tx| {
                let st = get_mut(s);
                if ev.key != Key::Escape || st.edit.preedit.is_some() {
                    return false;
                }
                st.search("");
                true
            }),
    );
    if !st.query.is_empty() {
        let look = Look {
            variant: Variant::Ghost,
            size: Size::Xs,
            icon: true,
            pressed: false,
        };
        field = field.child(
            button(look)
                .key("file-list/clear")
                .label("Clear file search")
                .on_press(move |s: &mut S| {
                    let st = get_mut(s);
                    st.search("");
                    st.edit.focused = true;
                })
                .child(look.icon(Icon::Close, 12.0)),
        );
    }
    let mut search = col().px(8.0).pb(8.0).child(field);
    if !filter.is_empty() {
        search = search.child(
            text(format!("Showing {} of {} files", shown.len(), files.len()))
                .key("file-list/status")
                .font(ty::EYEBROW)
                .color(t.faint)
                .px(4.0)
                .pt(6.0)
                .live_region(LiveRegion::Polite),
        );
    }

    let rows = Rows {
        files,
        current,
        on_pick: &on_pick,
        t: &t,
        get_mut,
    };
    let list = if shown.is_empty() {
        let msg = if filter.is_empty() {
            "No changed files.".to_owned()
        } else {
            format!("No files match “{}”.", st.query)
        };
        vec![
            text(msg)
                .key("file-list/empty")
                .font(ty::UI)
                .color(t.muted)
                .px(12.0)
                .py(20.0),
        ]
    } else if st.view == ListView::List {
        shown
            .iter()
            .map(|&i| {
                let (dir, name) = split_path(display_path(&files[i]));
                rows.file(i, 0, name, dir.trim_end_matches('/'))
            })
            .collect()
    } else if shown.len() == files.len() {
        rows.nodes(&sloppy_diff::file_tree(files), 0, &|i| i, st, &filter)
    } else {
        // only what file_tree reads: the hunks would be cloned for nothing
        let light: Vec<DiffFile> = shown
            .iter()
            .map(|&i| {
                let f = &files[i];
                DiffFile {
                    id: f.id.clone(),
                    old_path: f.old_path.clone(),
                    new_path: f.new_path.clone(),
                    status: f.status,
                    binary: f.binary,
                    hunks: vec![],
                    additions: f.additions,
                    deletions: f.deletions,
                    language: None,
                    changes: None,
                }
            })
            .collect();
        rows.nodes(&sloppy_diff::file_tree(&light), 0, &|i| shown[i], st, &filter)
    };

    col()
        .key("file-list")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(header)
        .child(search)
        .child(
            col()
                .key(LIST)
                .label("Changed files")
                .scroll(ScrollSpec { stick_bottom: false })
                .grow(1.0)
                .min_h(0.0)
                .px(8.0)
                .pb(8.0)
                .gap(1.0)
                .children(list),
        )
}

/// R66: a zero-size element per `current`, so its first layout (once per new `current`) scrolls
/// only the list to the row, clear of the folders stuck over it, the minimum distance.
fn reveal_marker<S: 'static>(id: &str) -> El {
    let row_key = row_key(id);
    el().size(0.0, 0.0)
        .key(format!("file-list/at:{id}"))
        .on_layout_tx(move |_: &mut S, _, tx: &mut Tx| tx.scroll_into_view_in(LIST, row_key.clone()))
}

fn row_key(file_id: &str) -> String {
    format!("fl:{file_id}")
}

fn view_icon(o: &Opt<ListView>) -> El {
    let name = if o.value == ListView::List {
        Icon::List
    } else {
        Icon::Tree
    };
    icon(name, 12.0, t().muted)
}

fn stats(t: &Theme, adds: u32, dels: u32, opacity: f32) -> El {
    let (a, d) = (format!("+{adds}"), format!("−{dels}"));
    let content = format!("{a} {d}");
    let spans = vec![
        Span {
            start: 0,
            end: a.len() as u32,
            color: Some(t.add),
            ..Span::default()
        },
        Span {
            start: a.len() as u32 + 1,
            end: content.len() as u32,
            color: Some(t.del),
            ..Span::default()
        },
    ];
    rich(content, spans).font(STATS).opacity(opacity)
}

struct Rows<'a, S> {
    files: &'a [DiffFile],
    current: Option<&'a str>,
    on_pick: &'a Rc<dyn Fn(&mut S, &str)>,
    t: &'a Theme,
    get_mut: fn(&mut S) -> &mut FileListState,
}

impl<S: 'static> Rows<'_, S> {
    fn radius(&self) -> f32 {
        self.t.radius(Radius::Calc {
            base: Box::new(Radius::Xxl),
            minus: 8.0,
        })
    }

    /// R64 file row: badge, name, dir (list view), the file's totals.
    fn file(&self, i: usize, depth: usize, name: &str, dir: &str) -> El {
        let t = self.t;
        let file = &self.files[i];
        let here = self.current == Some(file.id.as_str());
        // the name keeps its width (up to NAME_MAX) and the dir gives way from its start (user, 2026-11-13)
        let bold = TextStyle {
            weight: 500.0,
            ..ty::ROW
        };
        let mut label = row().grow(1.0).min_w(0.0).shrink().items_center().gap(4.0).child(
            text(name)
                .font(bold)
                .color(t.fg)
                .truncate_head()
                .min_w(rune::text::advance(name, bold).min(NAME_MAX)),
        );
        if !dir.is_empty() {
            label = label.child(path_text(dir).font(TextStyle { size: 11.0, ..ty::ROW }).color(t.faint));
        }
        let on_pick = self.on_pick.clone();
        let id = file.id.clone();
        let mut el = row()
            .key(row_key(&file.id))
            .role("link")
            .focusable(true)
            .focus_ring(2.0, 1.0, t.accent)
            .items_center()
            .gap(8.0)
            .py(6.0)
            .pr(8.0)
            .pl(8.0 + depth as f32 * 12.0)
            .radius(self.radius())
            .hover(t.subtle)
            .help(display_path(file))
            .on_press(move |s: &mut S| on_pick(s, &id))
            .child(status_badge(file.status))
            .child(label)
            .child(stats(t, file.additions, file.deletions, 1.0));
        if here {
            // aria-current="location" has no Rune counterpart; the value carries it
            el = el
                .fill(t.subtle)
                .a11y_value("location")
                .child(el_bar().key("file-list/current").fill(t.accent).radius(1.0));
        }
        el
    }

    /// R64/R65 tree rows; `index` maps a tree file index back into `files`.
    fn nodes(
        &self,
        nodes: &[TreeNode],
        depth: usize,
        index: &dyn Fn(usize) -> usize,
        st: &FileListState,
        filter: &str,
    ) -> Vec<El> {
        let folds = if filter.is_empty() {
            &st.folded
        } else {
            &st.search_folded
        };
        nodes
            .iter()
            .map(|node| match node {
                TreeNode::File { name, file } => self.file(index(*file), depth, name, ""),
                TreeNode::Dir {
                    name,
                    path,
                    children,
                    additions,
                    deletions,
                } => {
                    let open = !folds.contains(path);
                    let t = self.t;
                    let get_mut = self.get_mut;
                    let at = path.clone();
                    let mut folder = row()
                        .key(format!("fl-dir:{path}"))
                        .role("button")
                        .focusable(true)
                        .focus_ring(2.0, 1.0, t.accent)
                        .h(ROW)
                        .items_center()
                        .gap(6.0)
                        .pr(8.0)
                        .pl(8.0 + depth as f32 * 12.0)
                        .radius(self.radius())
                        .fill(t.sidebar)
                        .hover(t.subtle)
                        .hover_group()
                        .help(path.clone())
                        .expanded(open)
                        .on_press(move |s: &mut S| get_mut(s).fold(&at))
                        .child(
                            icon(Icon::ChevronDown, 12.0, t.faint)
                                .rotate(if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 })
                                .rotate_motion(Curve::tween(TW_DURATION, TW_DEFAULT)),
                        )
                        .child(
                            text(name.clone())
                                .font(ty::ROW)
                                .color(t.muted)
                                .group_color(t.fg)
                                .truncate_head()
                                .grow(1.0)
                                .min_w(0.0),
                        )
                        .child(stats(t, *additions, *deletions, 0.7));
                    if depth < STICKY_DEPTH {
                        // R65's square corners while stuck are dropped (optional); the 1 px edge stays
                        folder = folder.sticky_top(depth as f32 * ROW).stuck_shadow(Shadow {
                            y: 1.0,
                            color: t.line,
                            ..Shadow::default()
                        });
                    }
                    // the folder wraps its contents, so its sticky row lets go when they end
                    let mut wrap = col().gap(1.0).child(folder);
                    if open {
                        wrap = wrap.children(self.nodes(children, depth + 1, index, st, filter));
                    }
                    wrap
                }
            })
            .collect()
    }
}

/// The current row's 2 px bar at the left edge, inset 6 px top and bottom.
fn el_bar() -> El {
    el().pin(Some(0.0), Some(6.0), None, Some(6.0)).w(2.0)
}
