use super::*;

impl<S: 'static> FileDiff<S> {
    /// The live header, built again for the host's sticky overlay (R30).
    pub fn header(&self, s: &S, cx: &mut Cx<S>, overlay: bool) -> El {
        let th = t();
        let file = self.file();
        let key = self.key();
        let open = self.is_open(s);
        let hunks = self.shown();
        let lens = self.state;
        let look = Look {
            variant: Variant::Ghost,
            size: Size::Sm,
            icon: true,
            pressed: false,
        };
        let words = Look { icon: false, ..look };
        let header = self.row_key(&RowItem::Header);

        // R5 chevron
        let chevron = {
            let (key, header) = (key.clone(), header.clone());
            let (remember, path) = (self.remember.clone(), display_path(file).to_owned());
            let starts = model::starts_open(file, self.expanded);
            let identity = self.page_file().identity();
            button(look)
                .key(format!("{key}/toggle"))
                .label(if open { "Collapse file" } else { "Expand file" })
                .expanded(open)
                .ml(-4.0)
                .child(
                    look.icon(Icon::ChevronDown, 14.0)
                        .rotate(if open { 0.0 } else { -FRAC_PI_2 })
                        .rotate_motion(motion::TW),
                )
                .on_press_tx(move |s: &mut S, tx| {
                    keep_header(tx, &header, overlay);
                    let st = (lens.1)(s);
                    if let Some(scope) = &remember {
                        st.folds.store_open(scope, &path, !open, starts);
                    }
                    set_open(st, &key, !open, identity);
                })
        };
        let mut bar = row()
            .w(self.column)
            .h(model::HEADER)
            .px(12.0)
            .gap(10.0)
            .items_center()
            .fill(th.surface)
            .child(chevron)
            .child(status_badge(file.status));

        // R6 path, R7
        let mono = |weight| TextStyle::new(12.5, weight).mono();
        let mut path = row().min_w(0.0).shrink();
        if matches!(file.status, FileStatus::Renamed | FileStatus::Copied) {
            path = path
                .child(path_text(&file.old_path).font(mono(400.0)).color(th.muted))
                .child(text("→").font(mono(400.0)).color(th.faint).px(4.0));
        }
        bar = bar.child(
            path.child(
                path_text_split(display_path(file), th.muted, 500.0)
                    .font(mono(400.0))
                    .color(th.fg),
            ),
        );
        if file.changes.is_some_and(|c| c.formatting_only) {
            bar = bar.child(
                text("formatting only")
                    .font(TextStyle::new(10.5, 500.0))
                    .color(th.r#mod)
                    .fill(alpha(th.r#mod, 10.0))
                    .radius(th.radius(Radius::Md))
                    .px(6.0)
                    .py(2.0)
                    .help("Only reformatted: the same code with different whitespace or line breaks"),
            );
        }
        let faint = TextStyle::new(11.0, 400.0);
        let (n, total) = (hunks.len(), file.hunks.len());
        if self.only.is_some() && n < total {
            bar = bar.child(
                text(format!("{n}/{total}"))
                    .font(faint.features(ty::TNUM))
                    .color(th.faint)
                    .help(format!("{n} of the file's {total} hunks are in this step")),
            );
        }
        if !self.also.is_empty() {
            let mut also = row()
                .gap(4.0)
                .items_center()
                .child(text("also in").font(faint).color(th.faint));
            for step in &self.also {
                let target = step.target.clone();
                also = also.child(step_chip(step, move |_: &mut S, tx| tx.scroll_into_view(&target)));
            }
            bar = bar.child(also);
        }

        // R6 right group
        let mut right = row().gap(12.0).items_center();
        if let Some(tlens) = self.threads {
            let at = format!("chat-{key}");
            let (path, section, at_key) = (file.new_path.clone(), self.section.clone(), at.clone());
            right = right.child(
                button(words)
                    .key(at)
                    .label("Ask")
                    .help("Ask AI about this whole file")
                    .child(words.label("Ask"))
                    .on_press(move |s: &mut S| {
                        (tlens.1)(s).select_whole(&path, section.clone(), Some(at_key.clone()));
                    }),
            );
            // whole-file threads, then `threads.in_(shown hunk ids)`
            let threads = (tlens.0)(s);
            let ids: Vec<&str> = hunks.iter().map(|h| h.id.as_str()).collect();
            let whole = threads
                .list
                .iter()
                .filter(|t| !t.outdated && t.anchor.hunk.is_none() && t.anchor.path == file.new_path);
            let lines = threads
                .list
                .iter()
                .filter(|t| !t.outdated && t.anchor.hunk.as_deref().is_some_and(|h| ids.contains(&h)));
            let asked: Vec<_> = whole.chain(lines).collect();
            if let Some(first) = asked.first() {
                let (id, n) = (first.id.clone(), asked.len());
                let tip = match n {
                    1 => format!("{n} question to AI in this file, open the first"),
                    _ => format!("{n} questions to AI in this file, open the first"),
                };
                right = right.child(
                    button(words)
                        .key(format!("{key}/questions"))
                        .label(&tip)
                        .help(tip)
                        .child(look.icon(Icon::Comment, 12.0))
                        .child(words.label(n.to_string()))
                        .on_press(move |s: &mut S| {
                            (tlens.1)(s).open_lens(&id);
                        }),
                );
            }
        }
        if self.can_whole() && open {
            right = right.child(self.whole_button(s, cx, look, overlay));
        }
        if let Some(lang) = &file.language {
            right = right.child(text(lang).font(faint).color(th.faint));
        }
        let (add, del) = hunks.iter().flat_map(|h| &h.lines).fold((0, 0), |(a, d), l| {
            (
                a + u32::from(l.kind == LineKind::Add),
                d + u32::from(l.kind == LineKind::Del),
            )
        });
        let count = faint.mono().features(ty::TNUM);
        right = right
            .child(text(format!("+{add}")).font(count).color(th.add))
            .child(text(format!("−{del}")).font(count).color(th.del))
            .child(change_bar(add, del));
        if let Some(target) = &self.href {
            let target = target.clone();
            right = right.child(
                button(look)
                    .key(format!("{key}/view"))
                    .label("View file")
                    .help("View the file in the diff")
                    .child(look.icon(Icon::Expand, 14.0))
                    .on_press_tx(move |_: &mut S, tx| {
                        // GAP(D3b-WP3-6): a generic S reaches no router; in-page anchors still scroll
                        tx.scroll_into_view(target.trim_start_matches('#'));
                    }),
            );
        }
        if let Some((reviewed, on)) = &self.reviewed {
            let (on, next, header, key) = (on.clone(), !reviewed, header.clone(), key.clone());
            let check = match reviewed {
                true => icon(Icon::Check, 14.0, th.add),
                false => el().size(14.0, 14.0).border(1.0, th.muted).radius(3.0),
            };
            right = right.child(
                button(words)
                    .key(format!("{key}/reviewed"))
                    .role("checkbox")
                    .checked(*reviewed)
                    .label("Reviewed")
                    .child(check)
                    .child(words.label("Reviewed"))
                    .on_press_tx(move |s: &mut S, tx| {
                        keep_header(tx, &header, overlay);
                        on(s, next);
                        let st = (lens.1)(s);
                        if let Some(f) = st.files.get_mut(&key) {
                            (f.open, f.open_for) = (None, None);
                        }
                        st.version += 1;
                    }),
            );
        }

        // R32: rounded top, and bottom too while closed
        let r = th.radius(Radius::Xxl);
        let low = if open { 0.0 } else { r };
        let bar = depth(
            bar.child(el().grow(1.0))
                .child(right)
                .border(1.0, th.line)
                .corners([r, r, low, low]),
            Depth::Strip,
        );
        let mut out = col().w(self.column).sticky_left(0.0);
        if self.floating {
            out = out.child(el().w_full().h(BAND).fill(th.canvas));
        }
        // the stuck overlay is see-through at the bar's rounded corners: back it with the canvas
        // so the rows scrolling under it don't show there
        let bar = if overlay { col().fill(th.canvas).child(bar) } else { bar };
        out.child(bar).key(if overlay { "sticky".to_owned() } else { header })
    }
}
