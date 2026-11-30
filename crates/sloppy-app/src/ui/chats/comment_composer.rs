//! owner: D5-WP7 — 50 §7.7: CommentComposer (a PR comment, floating by its lines)
//! Keyed `chat-composer`; its field is the D5-WP9 ChatField. Mounted by the ChatsLayer.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rune::{El, Tx, col, el, row, text};
use sloppy_chat::{section_label, short_lines};
use sloppy_core::types::{DiffFile, LineSpan, Suggestion, find_hunk, span_label};
use sloppy_gh::About;

use super::lens::{field, field_lens, on_mount};
use super::rows;
use super::threads::{Draft, sync};
use crate::AppState;
use crate::bridge::Bridge;
use crate::ui::chat::editor::field::{ChatFieldOpts, Frame, chat_field};
use crate::ui::chat::extension_of;
use crate::ui::diff::Rect;
use crate::ui::visual::primitives::button::disabled;
use crate::ui::visual::primitives::shadows;
use crate::ui::visual::{Depth, Look, Size, Variant, button, t, ty};

/// The comment field's key in `Threads::fields`; its text lives in `Threads::draft`.
const FIELD: &str = "composer";

thread_local! {
    static SENDING: Cell<bool> = const { Cell::new(false) };
    static FAILURE: RefCell<String> = RefCell::default();
    /// the box's last laid-out height, 48 before the first
    static HEIGHT: Cell<f32> = const { Cell::new(48.0) };
}

fn comment_on(files: &[DiffFile], d: &Draft, body: &str) -> Option<Suggestion> {
    let about = About {
        span: d.span.clone(),
        path: d.path.clone(),
    };
    sloppy_gh::comment_on(files, &about, body)
}

fn suggestion_for(files: &[DiffFile], span: &LineSpan) -> Option<String> {
    sloppy_gh::suggestion_for(files, span)
}

/// Where it floats: (left, top, width, cut); None hides it (its lines scrolled out of a virtualised diff).
fn place(s: &AppState, d: &Draft) -> Option<(f32, f32, f32, f32)> {
    let [win_w, win_h] = rune::memo::layout_size("root").unwrap_or([0.0, 0.0]);
    let Some(span) = &d.span else {
        // a whole file: under the button it was asked from
        let [x, y, w, h]: Rect = rune::memo::window_layout(d.at.as_deref()?)?;
        let width = 460f32.min(win_w - 16.0);
        return Some(((x + w - width).max(8.0), y + h + 6.0, width, 0.0));
    };
    let ix = rows::index(s);
    let end = ix.row_rect(&span.hunk, span.end as usize, span.side)?;
    let card = ix.card_rect_of(&span.hunk)?;
    // past the line numbers, clear of the markers down the right edge
    let left = if span.side.is_some() {
        end[0] + 48.0 + 12.0
    } else {
        card[0] + 1.0 + 96.0 + 12.0
    };
    let width = (card[0] + card[2] - 24.0 - left).max(260.0);
    let height = HEIGHT.get();
    let mut top = end[1] + end[3] + 6.0;
    if top + height > win_h - 8.0
        && let Some(first) = ix.row_rect(&span.hunk, span.start as usize, span.side)
    {
        top = first[1] - 6.0 - height;
    }
    let path = find_hunk(&s.threads.config.files, &span.hunk).map_or(String::new(), |(f, _)| f.new_path.clone());
    let cut = (ix.card_header_bottom(&path).unwrap_or(0.0) - top).max(0.0);
    (cut < height).then_some((left, top, width, cut))
}

/// The comment being written on a pull request, by its lines (50 §7.7).
pub fn comment_composer(s: &AppState, b: &Bridge<AppState>) -> El {
    let th = &s.threads;
    let Some(review) = th.review() else { return el() };
    let Some(draft) = th
        .draft
        .as_ref()
        .filter(|_| th.composing && !(th.open.is_some() && th.expanded))
    else {
        return el();
    };
    let Some((left, top, width, cut)) = place(s, draft) else {
        return el();
    };
    let files = &th.config.files;
    let found = draft.span.as_ref().and_then(|x| find_hunk(files, &x.hunk));
    let context = match (&draft.span, found) {
        (Some(span), Some((file, hunk))) => {
            let name = file.new_path.rsplit('/').next().unwrap_or_default();
            let mut c = format!("{} {name}", short_lines(&span_label(hunk, span)));
            if let Some(n) = section_label(s.page.diff.payload.guide.as_ref(), &hunk.id) {
                c = format!("{c} · {n}");
            }
            c
        }
        (Some(_), None) => String::new(),
        (None, _) => match draft.path.as_deref().and_then(|p| p.rsplit('/').next()) {
            Some(name) => format!("whole file {name}"),
            None => "whole change".into(),
        },
    };
    let path = found
        .map(|(f, _)| f.new_path.as_str())
        .or(draft.path.as_deref())
        .unwrap_or("");
    let suggestion = draft.span.as_ref().and_then(|x| suggestion_for(files, x));
    let sending = SENDING.get();
    let look = Look {
        variant: Variant::Ghost,
        size: Size::Xs,
        ..Look::default()
    };
    let comment = {
        let b = b.clone();
        Rc::new(move |s: &mut AppState, text: &str, post: bool| {
            let Some(d) = s.threads.draft.clone() else { return };
            let Some(sug) = comment_on(&s.threads.config.files, &d, text) else {
                return;
            };
            SENDING.set(true);
            FAILURE.take();
            s.threads.comment(&b, FIELD, sug, post);
        })
    };
    let mut trailing = row().gap(4.0).items_center();
    if let Some(sug) = suggestion.filter(|_| !draft.text.contains("```suggestion")) {
        trailing = trailing.child(
            button(look)
                .key("chat-composer/suggest")
                .preserve_focus_on_press(true)
                .help("Adds the lines as a suggestion, for them to be changed and applied on GitHub")
                .child(look.label("Suggest a change"))
                .on_press(move |s: &mut AppState| {
                    if let Some(d) = &mut s.threads.draft {
                        d.text = [d.text.trim(), sug.as_str()]
                            .into_iter()
                            .filter(|x| !x.is_empty())
                            .collect::<Vec<_>>()
                            .join("\n\n");
                    }
                }),
        );
    }
    if !review.pending && !draft.text.trim().is_empty() {
        let start = comment.clone();
        trailing = trailing.child(disabled(
            button(look)
                .key("chat-composer/start")
                .help("Adds it to a new pending review, only you see it until you finish the review")
                .child(look.label("Start a review"))
                .on_press(move |s: &mut AppState| {
                    let text = s
                        .threads
                        .draft
                        .as_ref()
                        .map(|d| d.text.trim().to_string())
                        .unwrap_or_default();
                    start(s, &text, false);
                }),
            sending,
        ));
    }
    let pending = review.pending;
    let send = comment.clone();
    let (st, sync_field) = field(s, FIELD, &draft.text);
    let field = chat_field(
        st,
        field_lens(FIELD),
        ChatFieldOpts {
            key: "chat-composer".into(),
            placeholder: format!(
                "Comment on {}",
                if draft.span.is_some() {
                    "these lines"
                } else {
                    "this file"
                }
            ),
            hints: [
                String::new(),
                if pending {
                    "⌘↵ adds it to your review"
                } else {
                    "⌘↵ to comment"
                }
                .into(),
            ],
            context: Some(context),
            language: Some(extension_of(path)),
            busy: sending,
            action: Some("Comment".into()),
            people: true,
            autofocus: true,
            bare: true,
            // the card below, keyed as the field
            frame: Some(Frame {
                key: "chat-composer".into(),
                radius: 16.0,
            }),
            trailing: Some(trailing),
            on_send: Some(Rc::new(move |s: &mut AppState, _: &mut Tx, text: String| {
                send(s, &text, !pending)
            })),
            // esc drops the comment: what's typed and the lines picked for it
            on_escape: Some(Rc::new(|s: &mut AppState, _: &mut Tx| {
                s.threads.draft = None;
                s.threads.composing = false;
            })),
            on_change: Some(Rc::new(|s: &mut AppState, _: &mut Tx, text: String| {
                super::lens::typed(FIELD, &text);
                if let Some(d) = &mut s.threads.draft {
                    d.text = text;
                }
                s.threads.settle();
            })),
            ..Default::default()
        },
    );
    // what GitHub said
    let took = (sending && th.commented.contains_key(FIELD)).then(|| {
        let b = b.clone();
        on_mount("chat-composer/took".into(), move |s, tx| {
            let Some(result) = s.threads.commented.remove(FIELD) else {
                return;
            };
            SENDING.set(false);
            match result {
                Ok(_) => {
                    s.threads.draft = None;
                    s.threads.composing = false;
                }
                Err(e) => FAILURE.set(e),
            }
            sync(s, &b, tx);
        })
    });
    let t = t();
    let failure = FAILURE.with_borrow(|f| (!f.is_empty()).then(|| f.clone()));
    let mut card = col().w_full().child(
        row()
            .items_start()
            .child(crate::ui::pr::avatar(s, &review.avatar, 20.0).mt(12.0).ml(12.0))
            .child(
                col()
                    .min_w(0.0)
                    .grow(1.0)
                    .pt(10.0)
                    .pr(8.0)
                    .pb(8.0)
                    .pl(12.0)
                    .child(field),
            ),
    );
    if let Some(f) = failure {
        card = card.child(text(f).font(ty::UI).color(t.del).px(10.0).pb(8.0).wrap());
    }
    let mut boxed = shadows(
        card.key("chat-composer")
            .w(width)
            .radius(16.0)
            .border(1.0, t.line)
            .fill(t.surface)
            .on_layout(|_: &mut AppState, r: [f32; 4]| HEIGHT.set(r[3])),
        t.shadow(Depth::Float),
    );
    if cut > 0.0 {
        // what's under the file's stuck header is cut
        boxed = col()
            .clip_corners([0.0; 4])
            .pin(Some(left), Some(top + cut), None, None)
            .child(boxed.mt(-cut));
        return boxed.children(took).children(sync_field);
    }
    boxed
        .pin(Some(left), Some(top), None, None)
        .children(took)
        .children(sync_field)
}
