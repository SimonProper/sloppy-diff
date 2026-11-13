use super::*;

impl Threads {
    pub(super) fn commenting(&self) -> bool {
        self.review().is_some() && self.intent == Intent::Comment
    }

    /// D5-R54.
    pub fn select(&mut self, span: LineSpan, section: Option<String>, fresh: bool) {
        if self.commenting() {
            self.compose(Draft {
                span: Some(span),
                section,
                ..Default::default()
            });
        } else {
            self.add(AddOpts {
                span: Some(span),
                section,
                fresh,
                ..Default::default()
            });
        }
    }

    /// D5-R54; `at` is D3b's element key `chat-{anchor}`.
    pub fn select_whole(&mut self, path: &str, section: Option<String>, at: Option<String>) {
        if self.commenting() {
            self.compose(Draft {
                path: Some(path.to_string()),
                section,
                at,
                ..Default::default()
            });
        } else {
            self.add(AddOpts {
                path: Some(path.to_string()),
                section,
                ..Default::default()
            });
        }
    }

    /// D5-R55.
    pub fn add(&mut self, a: AddOpts) {
        let anchor = if let Some(span) = &a.span {
            let Some((file, hunk)) = find_hunk(&self.config.files, &span.hunk) else {
                return;
            };
            Anchor {
                hunk: Some(span.hunk.clone()),
                start: Some(span.start),
                end: Some(span.end),
                side: span.side,
                path: file.new_path.clone(),
                label: span_label(hunk, span),
                code: String::new(),
            }
        } else if let Some(path) = &a.path {
            Anchor {
                hunk: None,
                start: None,
                end: None,
                side: None,
                path: path.clone(),
                label: "whole file".into(),
                code: String::new(),
            }
        } else {
            return;
        };
        let added = Added {
            anchor,
            section: a.section,
        };

        if self.into.is_none() && (a.fresh || self.get(self.open.as_deref()).is_none()) {
            self.back_();
        }
        let id = self.into.clone().or_else(|| self.open.clone()).unwrap_or_default();
        let list = self.attached.entry(id.clone()).or_default();
        let a_ = &added.anchor;
        let same = |b: &Added| {
            let b = &b.anchor;
            (&a_.path, &a_.hunk, a_.start, a_.end, a_.side) == (&b.path, &b.hunk, b.start, b.end, b.side)
        };
        if !list.iter().any(same) {
            list.push(added);
        }
        let typed = a.text.trim();
        if !typed.is_empty() {
            let field = if id.is_empty() {
                &mut self.new_chat
            } else {
                self.replies.entry(id).or_default()
            };
            *field = [field.trim(), typed]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
        }

        self.put_away_();
        self.cursor = None;
        self.peek = None;
        self.panel = true;
        // straight to asking about them, in whichever field the panel shows
        self.focus_field = true;
        self.settle();
    }

    /// D5-R56: the comment open on lines or a whole file, the one put away there before or a new one.
    pub(super) fn compose(&mut self, about: Draft) {
        match &self.draft {
            Some(before) if same_about(before, &about) => {
                self.draft = Some(Draft {
                    text: before.text.clone(),
                    ..about
                });
            }
            _ => {
                self.put_away_();
                let kept = self
                    .drafts
                    .iter()
                    .position(|d| same_about(d, &about))
                    .map(|i| self.drafts.remove(i));
                self.draft = Some(Draft {
                    text: kept.map(|k| k.text).unwrap_or_default(),
                    ..about
                });
            }
        }
        self.composing = true;
        self.cursor = None;
        self.settle();
    }

    /// D5-R56: `compose(d without text)`.
    pub fn reopen(&mut self, d: &Draft) {
        self.compose(Draft {
            text: String::new(),
            ..d.clone()
        });
    }

    /// D5-R57.
    pub fn put_away(&mut self) {
        self.put_away_();
        self.settle();
    }

    pub(super) fn put_away_(&mut self) {
        if let Some(draft) = self.draft.take()
            && !draft.text.trim().is_empty()
        {
            self.drafts.retain(|d| !same_about(d, &draft));
            self.drafts.push(draft);
        }
        self.composing = false;
    }

    /// D5-R58.
    pub fn open_lens(&mut self, id: &str) {
        self.open_lens_(id);
        self.settle();
    }

    pub(super) fn open_lens_(&mut self, id: &str) {
        if self.get(Some(id)).is_none() {
            return;
        }
        self.open = Some(id.to_string());
        self.panel = true;
        self.peek = None;
    }

    pub fn show(&mut self) {
        if self.get(self.open.as_deref()).is_none() {
            self.open = None;
        }
        self.panel = true;
        self.settle();
    }

    pub fn back(&mut self) {
        self.back_();
        self.settle();
    }

    pub(super) fn back_(&mut self) {
        self.open = None;
        self.expanded = false;
    }

    pub fn close(&mut self) {
        self.panel = false;
        self.expanded = false;
    }
}
