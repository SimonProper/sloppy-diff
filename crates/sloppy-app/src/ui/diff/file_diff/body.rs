use super::*;

impl<S: 'static> FileDiff<S> {
    /// The rows.rs body of each item (an empty El for the ones `place` builds), from one `Rows` (R28).
    pub(super) fn body(&self, s: &S, cx: &mut Cx<S>, items: &[RowItem]) -> Vec<El> {
        let key = self.key();
        let hunks = self.shown();
        // split_rows only for the hunks these rows are in
        let splits: Vec<Vec<SplitRow>> = hunks
            .iter()
            .enumerate()
            .map(|(h, hunk)| {
                let line_of_h = |i: &RowItem| matches!(i, RowItem::Line { hunk, .. } if *hunk == h);
                match self.layout == Layout::Split && items.iter().any(line_of_h) {
                    true => split_rows(hunk),
                    false => Vec::new(),
                }
            })
            .collect();
        let st = (self.state.0)(s);
        let fv = st.files.get(&key);

        // R35, R47, R48: the chats layer's maps
        let threads = self.threads.map(|lens| ((lens.0)(s), lens));
        let ids: Vec<&str> = hunks.iter().map(|h| h.id.as_str()).collect();
        let maps = threads.map(|(t, _)| {
            let asked = t
                .list
                .iter()
                .filter(|th| !th.outdated && th.anchor.hunk.as_deref().is_some_and(|h| ids.contains(&h)));
            let marks = model::marks(&hunks, self.layout, asked.map(|th| (th, t.status(th))));
            let drafts = model::draft_marks(&hunks, self.layout, t.drafts.iter().map(|d| d.span.as_ref()));
            let adding: Vec<LineSpan> = t.adding().iter().filter_map(|a| lines_of(&a.anchor)).collect();
            (marks, drafts, adding)
        });
        let picked = fv
            .and_then(|f| f.dragged.clone().or_else(|| f.offer.as_ref().map(|o| o.span.clone())))
            .or_else(|| {
                let t = threads?.0;
                let cursor = t.cursor.as_ref().map(|c| span(&c.hunk, c.anchor, c.head, c.side));
                cursor.or_else(|| t.draft.as_ref()?.span.clone())
            });
        let ask = threads
            .zip(maps.as_ref())
            .map(|((threads, lens), (marks, drafts, adding))| Chats {
                threads,
                lens,
                marks,
                drafts,
                picked: picked.as_ref(),
                adding,
            });
        let find = (st.find.open && !st.find.query.is_empty()).then(|| Find {
            query: &st.find.query,
            current: st.find.at.and_then(|i| st.find.matches.get(i)),
        });
        let gaps = self.whole(s).and_then(|w| w.gaps.as_ref());
        let rows = Rows {
            file: &key,
            hunks: &hunks,
            splits: &splits,
            layout: self.layout,
            col_w: self.column,
            wrap: st.wrap,
            whole: gaps.is_some(),
            gaps,
            notes: &self.notes,
            ask,
            find,
            flashes: &st.flashes,
            now: Instant::now(),
            hooks: self.hooks(s, cx, &hunks),
        };
        items.iter().map(|i| rows.item(i).unwrap_or_else(el)).collect()
    }

    /// Decorators on rows this file doesn't build. D3b-WP4 adds `gutter` and `code` here.
    pub(super) fn hooks(&self, s: &S, cx: &mut Cx<S>, hunks: &[&Hunk]) -> Hooks {
        let mut hooks = Hooks::default();
        self.select_hooks(s, cx, &mut hooks);
        let Some(app) = as_app(s) else { return hooks };
        let placed = self.placed(hunks);
        if placed.marks.is_empty() {
            return hooks;
        }
        // R51: D7 draws the bar and bubble; the bubble sits on a thread's last line
        let open = app
            .pr
            .card
            .card
            .as_ref()
            .map(|c| c.thread_ids.clone())
            .unwrap_or_default();
        let mut pr = cx.retype::<AppState>();
        let marks: HashMap<String, (El, bool)> = placed
            .marks
            .iter()
            .map(|(k, m)| {
                let mark = crate::ui::pr::review_card::review_mark(app, &mut pr, m, &open);
                (k.clone(), (mark, !m.threads.is_empty()))
            })
            .collect();
        cx.absorb(pr);
        hooks.review = Some(Rc::new(move |k| marks.get(k).cloned()));
        hooks
    }

    /// One row as the list shows it: the header, D7's unplaced threads, or a body row in the card frame.
    pub(super) fn place(&self, s: &S, cx: &mut Cx<S>, item: &RowItem, body: El) -> El {
        let th = t();
        let w = self.column;
        let body = match item {
            RowItem::Header => return self.header(s, cx, false),
            RowItem::Unplaced => match as_app(s) {
                Some(app) => {
                    let unplaced = self.placed(&self.shown()).unplaced;
                    let mut pr = cx.retype::<AppState>();
                    let view = crate::ui::pr::unplaced::unplaced_threads(app, &mut pr, &unplaced);
                    cx.absorb(pr);
                    col().w(w).sticky_left(0.0).child(view)
                }
                None => el(),
            },
            // R32: the floating body's rounded bottom; the clip keeps the box's top border out of sight
            RowItem::End => {
                let r = th.radius(Radius::Xxl);
                let edge = el().w_full().h(BAND * 2.0).absolute(0.0, -BAND).fill(th.surface);
                let edge = edge.border(1.0, th.line).corners([0.0, 0.0, r, r]);
                return el()
                    .w(w)
                    .h(BAND)
                    .sticky_left(0.0)
                    .clip_rounded(0.0)
                    .child(edge)
                    .key(self.row_key(item));
            }
            _ => body,
        };
        // R24 A: the card surface, with its left and right borders pinned to the column (laid out there too:
        // `sticky_left` does nothing in a host without sideways scroll)
        let side = |x: f32| {
            el().w(1.0)
                .h_full()
                .fill(th.line)
                .absolute(x, 0.0)
                .sticky_left(x)
                .a11y_hidden()
        };
        col()
            .w_full()
            .fill(th.surface)
            .child(body)
            .child(side(0.0))
            .child(side(w - 1.0))
            .key(self.row_key(item))
    }

    /// R18 toggle; R19 starts the read, R20 holds the reading position when folding back while stuck.
    pub(super) fn whole_button(&self, s: &S, cx: &mut Cx<S>, look: Look, overlay: bool) -> El {
        let key = self.key();
        let lens = self.state;
        let shown = (lens.0)(s).files.get(&key).is_some_and(|f| f.show_whole);
        let busy = shown && self.whole(s).is_none();
        let source = self.source.clone().map(|(repo, rev)| Source {
            repo,
            rev,
            files: self.files.clone(),
            index: self.index,
            version: self.files_version,
        });
        // the point just under the stuck header, and each hunk's first row
        let under = match overlay && shown {
            true => cx.window_layout_with("sticky", |r| [r[0] + r[2] * 0.75, r[1] + r[3] + 1.0]),
            false => None,
        };
        let anchors = under.map(|_| Rc::new(self.fold_rows()));
        let rows_in = self.rows_in;
        let mut b = button(Look { pressed: shown, ..look })
            .key(format!("{key}/whole"))
            .label("Show the whole file")
            .help(if shown {
                "Show only the changed lines"
            } else {
                "Show the whole file"
            })
            .checked(shown)
            .child(look.icon(if shown { Icon::Fold } else { Icon::Unfold }, 14.0))
            .on_press_tx(move |s: &mut S, tx| {
                if let (Some([x, y]), Some(anchors)) = (under, anchors.clone()) {
                    let pick = move |_: &mut S, picked: Option<rune::Picked>, tx: &mut Tx| {
                        let (heads, last) = &*anchors;
                        if let Some(k) = picked.and_then(|p| fold_anchor(p.key()?, heads, last)) {
                            tx.keep_on_screen(k);
                        }
                    };
                    // past the full-window layers over the page (`chat-layer`)
                    match rows_in {
                        Some(list) => tx.element_at_in(list, x, y, pick),
                        None => tx.element_at(x, y, pick),
                    }
                }
                let st = (lens.1)(s);
                let f = st.files.entry(key.clone()).or_default();
                f.show_whole = !shown;
                if !shown && let Some(src) = &source {
                    request(f, src);
                    tx.wake_after(FRAME);
                }
                st.version += 1;
            });
        if busy {
            b = b.looping(motion::PULSE).description("Loading the whole file");
        }
        b
    }
}
