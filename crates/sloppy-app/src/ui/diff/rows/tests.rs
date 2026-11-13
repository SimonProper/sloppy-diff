use super::*;
use sloppy_core::types::{LineToken, TokenType};

fn ln(kind: LineKind, text: &str) -> DiffLine {
    DiffLine {
        kind,
        text: text.into(),
        old: Some(1),
        new: Some(1),
        no_newline: false,
        tokens: Vec::new(),
        spans: None,
        reformatted: false,
    }
}

#[test]
fn occurrences_goldens() {
    let o = |t: &str, q: &str| occurrences(t, q).into_iter().map(|r| r.start).collect::<Vec<_>>();
    assert_eq!(o("Foo foo FOO", "foo"), [0, 4, 8]);
    assert_eq!(o("Foo foo FOO", "Foo"), [0]);
    assert_eq!(o("aaaa", "aa"), [0, 2]);
    assert_eq!(o("abc", ""), Vec::<usize>::new());
    assert_eq!(occurrences("éa ÉA", "éa"), [0..3, 4..7]);
}

#[test]
fn code_expands_tabs_and_layers_spans() {
    let th = Theme::light();
    let mut l = ln(LineKind::Add, "\tlet x");
    l.tokens = vec![LineToken {
        start: 1,
        end: 4,
        ty: TokenType::Keyword,
    }];
    l.spans = Some(vec![(5, 6), (0, 0)]);
    let c = code(&th, &l, true, &[(5..6, true)]);
    assert_eq!(c.text, "        let x");
    assert_eq!((c.spans[0].start, c.spans[0].end), (8, 11));
    assert_eq!(c.spans[0].color, th.token(TokenType::Keyword).color);
    // the zero-width span draws nothing; the novel one is a bg pill on the expanded offsets
    assert_eq!(c.spans.len(), 2);
    assert_eq!(
        (c.spans[1].start, c.spans[1].end, c.spans[1].bg),
        (12, 13, Some(th.add_novel))
    );
    // current match: the 30% wash plus the 70% one
    assert_eq!(c.highlights.len(), 2);
    assert_eq!(c.highlights[0].0, 12..13);
    // gap lines never paint spans
    assert_eq!(code(&th, &l, false, &[]).spans.len(), 1);
}

#[test]
fn paint_states() {
    let th = Theme::light();
    let add = ln(LineKind::Add, "a");
    let mut del = ln(LineKind::Del, "d");
    let ctx = ln(LineKind::Ctx, "c");
    let rest = St {
        unpicked: true,
        ..St::default()
    };
    let p = paint(&th, &add, rest);
    assert_eq!((p.row, p.gutter, p.number), (th.add_bg, th.add_gutter, th.add_number));
    assert_eq!(p.bar, Some((th.add, false)));
    assert_eq!(p.gutter_hover, Some(alpha(th.fg, 4.0)));
    assert_eq!(paint(&th, &del, rest).bar, Some((th.del, true)));
    let p = paint(&th, &ctx, rest);
    assert_eq!(
        (p.row, p.gutter, p.number, p.bar),
        (th.surface, th.surface, th.faint, None)
    );
    // spans untint the row; reformatted: quiet gutter, no bar, half-opacity code
    del.spans = Some(vec![(0, 0)]);
    assert_eq!(paint(&th, &del, rest).row, th.surface);
    del.reformatted = true;
    let p = paint(&th, &del, rest);
    assert_eq!((p.gutter, p.bar, p.code_opacity), (th.del_quiet, None, 0.5));
    // picked: wash over everything, fg numbers, no hover
    let picked = St {
        picked: true,
        ..St::default()
    };
    let p = paint(&th, &ctx, picked);
    assert_eq!(p.number, th.fg);
    assert_eq!(p.gutter, over(th.ink_wash, mix_oklab(th.fg, 10.0, th.surface)));
    assert_eq!(p.row, over(th.ink_wash, th.surface));
    assert_eq!(p.gutter_hover, None);
    // added: picked gutter, no wash
    let p = paint(
        &th,
        &add,
        St {
            added: true,
            ..St::default()
        },
    );
    assert_eq!((p.gutter, p.row), (mix_oklab(th.fg, 8.0, th.add_gutter), th.add_bg));
    // cursor: stronger gutter + the fg line
    let p = paint(
        &th,
        &add,
        St {
            cursor: true,
            ..St::default()
        },
    );
    assert_eq!(p.gutter, mix_oklab(th.fg, 14.0, th.add_gutter));
    assert!(p.cursor_line);
    assert_eq!(
        paint(
            &th,
            &ctx,
            St {
                cursor: true,
                ..St::default()
            }
        )
        .gutter,
        mix_oklab(th.fg, 16.0, th.surface)
    );
}

#[test]
fn mark_keys_and_colors() {
    let th = Theme::light();
    assert_eq!(mark_key("h", 2, None), "h:2");
    assert_eq!(mark_key("h", 2, Some(Side::Old)), "h:2:old");
    assert_eq!(mark_color(&th, Status::Unread), th.ink_mark);
    assert_eq!(mark_color(&th, Status::Live), th.ink_mark_seen);
    assert_eq!(mark_color(&th, Status::Error), alpha(th.del, 60.0));
}
