use super::*;

impl DiffViewState {
    /// Scrolls a row into view, honouring the 194/40 px margins (R33).
    /// The margins are the host viewport's `scroll_margin` (gaps/D3b-WP3.md 7).
    pub fn scroll_row(&self, tx: &mut Tx, hunk: &str, index: usize, side: Option<Side>, align: Align) {
        let Some(f) = locate(self, hunk, index, side, Side::New, false) else {
            return;
        };
        let key = f.row_key();
        match align {
            Align::Center => tx.scroll_center(key),
            Align::Nearest => tx.scroll_into_view(key),
        }
    }
    /// Old scrollIntoView on [data-path]: the file's section top to the viewport top (block start).
    pub fn scroll_to_file(&self, tx: &mut Tx, path: &str) {
        let found = self.page.iter().find(|p| p.file().new_path == path);
        let Some((key, jump)) = found.map(|p| (p.key.clone(), p.jump)) else {
            return;
        };
        // R31: mount the header row, then land it at the file's jump line
        let header = row_key(&key, &RowItem::Header);
        tx.scroll_into_view(&header);
        tx.scroll_key_to(header, jump - VIEWPORT_TOP);
    }
    /// find.ts revealLine: opens the file, builds the line's row, scrolls to it (R50). None when no source has the hunk.
    /// The row exists after this handler's commit; the caller scrolls to it (`scroll_row`, D5-R86).
    pub async fn reveal_line(&mut self, hunk: &str, index: usize) -> Option<RowRef> {
        let f = locate(self, hunk, index, None, Side::New, false)?;
        let (key, identity) = (f.page.key.clone(), f.page.identity());
        let found = RowRef {
            hunk: hunk.to_owned(),
            index,
            side: f.side,
            kind: f.kind,
            file: key.clone(),
        };
        self.files.entry(key.clone()).or_default().near = true;
        set_open(self, &key, true, identity);
        Some(found)
    }
    /// The 900 ms wash on every row of span.hunk with index in [start, end], side-filtered (R34).
    pub fn flash(&mut self, span: &LineSpan) {
        let rows: Vec<RowAddr> = {
            let mut rows = Vec::new();
            for r in &self.page {
                let hunks = r.shown();
                let Some(hunk) = hunks.into_iter().find(|h| h.id == span.hunk) else {
                    continue;
                };
                // split rows count only span.side when set; a cell-less address washes both cells
                let side = span.side.filter(|_| r.layout == Layout::Split);
                let (start, end) = (span.start as usize, span.end as usize);
                for (index, line) in hunk.lines.iter().enumerate().take(end + 1).skip(start) {
                    if side.is_none_or(|s| on_side(line, s)) {
                        let (file, hunk) = (r.key.clone(), span.hunk.clone());
                        rows.push(RowAddr {
                            file,
                            hunk,
                            index,
                            side,
                        });
                    }
                }
            }
            rows
        };
        let now = Instant::now();
        self.flashes.extend(rows.into_iter().map(|r| (r, now)));
    }
    // (no open_review: the review card's open state is D7's `PrUi.card`; D7-R59a opens it via the `rv:<id>` marker)

    /// GAP(D3b-WP3-2): the host's `AppSpec::poll` calls this every frame. It delivers finished whole-file reads
    /// (R19) and paces the flash wash (R34); true when the view must run again.
    pub fn poll(&mut self, tx: &mut Tx) -> bool {
        self.select_poll(tx);
        let wanted: Vec<(FileKey, u64, String)> = (self.page.iter())
            .map(|r| (r.key.clone(), r.files_version, r.file().id.clone()))
            .collect();
        let (mut landed, mut reading) = (false, false);
        {
            let loads = loads();
            for (key, version, id) in wanted {
                let Some(f) = self.files.get_mut(&key) else { continue };
                if !f.show_whole || f.whole.as_ref().is_some_and(|w| w.file_version == version) {
                    continue;
                }
                match loads.iter().find(|l| l.0 == version && l.1 == id) {
                    Some((_, _, Some(w))) => {
                        f.whole = Some(copy(w));
                        landed = true;
                    }
                    Some((_, _, None)) => reading = true,
                    None => {}
                }
            }
        }
        if landed {
            self.version += 1;
        }
        let flashing = !self.flashes.is_empty();
        self.flashes.retain(|_, at| at.elapsed().as_secs_f32() < motion::FLASH);
        if reading || !self.flashes.is_empty() {
            tx.wake_after(FRAME);
        }
        landed || flashing
    }
}
