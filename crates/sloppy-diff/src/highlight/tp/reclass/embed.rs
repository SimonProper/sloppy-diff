//! owner: D3a-WP4 — 30 §6.6 cross-language embedding (core 0.2.1 reclassifier.ts `embed_grammars`,
//! `embed_interleaved`).

use super::{Pass, Stream, Sym, sym};

/// `LanguageFn`: a sub-language's full pipeline over a slice of UTF-16 units.
pub(crate) type LanguageFn = std::sync::Arc<dyn Fn(&[u16]) -> Stream + Send + Sync>;

/// `EmbedEntry`.
#[derive(Clone)]
pub(crate) struct EmbedEntry {
    pub language: LanguageFn,
    pub trim_start: usize,
    pub trim_end: usize,
    pub wrap_token: Option<&'static str>,
}

impl EmbedEntry {
    pub fn of(language: LanguageFn) -> EmbedEntry {
        EmbedEntry {
            language,
            trim_start: 0,
            trim_end: 0,
            wrap_token: None,
        }
    }
}

/// `embed_grammars(mapping)`: replace each host token of a mapped type with the sub-language's tokens of its
/// text, shifted to host offsets.
pub(crate) fn embed_grammars(mapping: Vec<(&'static str, EmbedEntry)>) -> Pass {
    let mapping: Vec<(Sym, EmbedEntry)> = mapping.into_iter().map(|(t, e)| (sym(t), e)).collect();
    Pass::apply(move |input, mut s| {
        let live: Vec<&(Sym, EmbedEntry)> = mapping.iter().filter(|(t, _)| s.has(*t)).collect();
        if live.is_empty() {
            return s;
        }
        let mut out = Vec::with_capacity(s.tokens.len());
        let mut found = false;
        let mut added: Vec<Sym> = Vec::new();
        for i in 0..s.count() {
            let Some((_, e)) = live.iter().find(|(t, _)| *t == s.ty(i)) else {
                out.extend_from_slice(&s.tokens[i * 3..i * 3 + 3]);
                continue;
            };
            found = true;
            let (hs, he) = (s.start(i), s.end(i));
            let cs = (hs + e.trim_start).min(he);
            let ce = he.saturating_sub(e.trim_end).max(cs);
            let sub = (e.language)(&input[cs..ce]);
            if sub.failure.is_some() {
                s.failure = sub.failure;
                return s;
            }
            added.extend(sub.vocab.iter().copied());
            let wrap = e.wrap_token.map(sym);
            if let Some(w) = wrap {
                added.push(w);
                if e.trim_start > 0 {
                    out.extend([w, hs as u32, cs as u32]);
                }
            }
            for k in 0..sub.count() {
                out.extend([sub.ty(k), (sub.start(k) + cs) as u32, (sub.end(k) + cs) as u32]);
            }
            if let Some(w) = wrap
                && e.trim_end > 0
            {
                out.extend([w, (he - e.trim_end) as u32, he as u32]);
            }
        }
        if !found {
            return s;
        }
        for t in added {
            s.ensure(t);
        }
        Stream {
            tokens: out,
            vocab: s.vocab,
            frames: None,
            failure: None,
        }
    })
}

/// `Region`.
#[derive(Clone, Debug)]
pub(crate) enum Region {
    /// Source copied into the virtual source and tokenized by the sub-language.
    Content { source_start: usize, source_end: usize },
    /// Placeholder-filled in the virtual source; host tokens `[token_start, token_end)` are emitted verbatim.
    Hole {
        source_start: usize,
        source_end: usize,
        token_start: usize,
        token_end: usize,
    },
    /// A new token of `type_name` over the range; contributes nothing to the virtual source.
    Synthetic {
        source_start: usize,
        source_end: usize,
        type_name: &'static str,
    },
}

/// `GroupDescriptor`.
pub(crate) struct Group {
    pub token_start: usize,
    pub token_end: usize,
    pub regions: Vec<Region>,
    pub language: Option<LanguageFn>,
}

/// `GroupScanFn`: the group starting at host token `start_idx`, if any.
pub(crate) type GroupScanFn = Box<dyn Fn(&[u16], &Stream, usize) -> Option<Group> + Send + Sync>;

const MAX_EMBED_ITERATIONS: usize = 16;

/// `embed_interleaved({scan, language, hole_char})`, iterated to a fixed point (nested groups in holes).
pub(crate) fn embed_interleaved(scan: GroupScanFn, language: Option<LanguageFn>, hole_char: char) -> Pass {
    Pass::apply(move |input, mut s| {
        for _ in 0..MAX_EMBED_ITERATIONS {
            match once(&scan, language.as_ref(), hole_char, input, &s) {
                Some(next) if next.failure.is_some() => return next,
                Some(next) => s = next,
                None => return s,
            }
        }
        s
    })
}

/// One pass; `None` when no group was found.
fn once(
    scan: &GroupScanFn,
    language: Option<&LanguageFn>,
    hole_char: char,
    input: &[u16],
    s: &Stream,
) -> Option<Stream> {
    let mut vocab = s.vocab.clone();
    let mut groups: Vec<(usize, usize, Vec<u32>)> = Vec::new();
    let mut i = 0;
    while i < s.count() {
        let Some(desc) = scan(input, s, i) else {
            i += 1;
            continue;
        };
        let Some(lang) = desc.language.as_ref().or(language) else {
            i += 1;
            continue;
        };
        let out = match process_group(&desc, input, s, lang, hole_char, &mut vocab) {
            Ok(out) => out,
            Err(error) => {
                return Some(Stream {
                    failure: Some(error),
                    ..s.clone()
                });
            }
        };
        groups.push((desc.token_start, desc.token_end, out));
        i = if desc.token_end > i { desc.token_end } else { i + 1 };
    }
    if groups.is_empty() {
        return None;
    }
    let mut tokens = Vec::with_capacity(s.tokens.len());
    let mut groups = groups.into_iter().peekable();
    let mut h = 0;
    while h < s.count() {
        if let Some((_, end, out)) = groups.next_if(|g| g.0 == h) {
            tokens.extend(out);
            h = end;
            continue;
        }
        tokens.extend_from_slice(&s.tokens[h * 3..h * 3 + 3]);
        h += 1;
    }
    Some(Stream {
        tokens,
        vocab,
        frames: None,
        failure: None,
    })
}

fn process_group(
    desc: &Group,
    input: &[u16],
    s: &Stream,
    lang: &LanguageFn,
    hole_char: char,
    vocab: &mut Vec<Sym>,
) -> Result<Vec<u32>, crate::highlight::HighlightError> {
    let hole = hole_char as u16;
    let mut virt: Vec<u16> = Vec::new();
    let mut content: Vec<(usize, usize, usize)> = Vec::new(); // (v_start, v_end, real_start)
    for r in &desc.regions {
        match *r {
            Region::Content {
                source_start,
                source_end,
            } => {
                let v = virt.len();
                virt.extend_from_slice(&input[source_start..source_end]);
                content.push((v, virt.len(), source_start));
            }
            Region::Hole {
                source_start,
                source_end,
                ..
            } => virt.extend(std::iter::repeat_n(hole, source_end - source_start)),
            Region::Synthetic { .. } => {}
        }
    }
    let sub = lang(&virt);
    if let Some(error) = sub.failure {
        return Err(error);
    }
    for t in &sub.vocab {
        super::ensure(vocab, *t);
    }
    // (type, v_start, real_start, real_end)
    let mut pieces: Vec<(Sym, usize, usize, usize)> = Vec::new();
    for j in 0..sub.count() {
        let (vs, ve) = (sub.start(j), sub.end(j));
        for &(cs, ce, real) in &content {
            if ce <= vs {
                continue;
            }
            if cs >= ve {
                break;
            }
            let (ps, pe) = (vs.max(cs), ve.min(ce));
            if pe <= ps {
                continue;
            }
            pieces.push((sub.ty(j), ps, real + (ps - cs), real + (pe - cs)));
        }
    }
    pieces.sort_by_key(|p| p.1);
    let mut out = Vec::new();
    let mut p = 0;
    for r in &desc.regions {
        match *r {
            Region::Content { source_end, .. } => {
                while p < pieces.len() && pieces[p].2 < source_end {
                    out.extend([pieces[p].0, pieces[p].2 as u32, pieces[p].3 as u32]);
                    p += 1;
                }
            }
            Region::Hole {
                token_start, token_end, ..
            } => out.extend_from_slice(&s.tokens[token_start * 3..token_end * 3]),
            Region::Synthetic {
                source_start,
                source_end,
                type_name,
            } => {
                let t = super::ensure(vocab, sym(type_name));
                out.extend([t, source_start as u32, source_end as u32]);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::{name, run, utf16};
    use super::*;
    use std::sync::Arc;

    /// A sub-language that makes one `word` token per run of letters.
    fn words() -> LanguageFn {
        Arc::new(|u: &[u16]| {
            let mut s = Stream::default();
            let w = s.ensure(sym("word"));
            let mut i = 0;
            while i < u.len() {
                if (u[i] as u8).is_ascii_alphabetic() {
                    let a = i;
                    while i < u.len() && (u[i] as u8).is_ascii_alphabetic() {
                        i += 1;
                    }
                    s.tokens.extend([w, a as u32, i as u32]);
                } else {
                    i += 1;
                }
            }
            s
        })
    }

    #[test]
    fn embed_grammars_splices_shifted_tokens() {
        let input = utf16("x <ab cd> y");
        let mut s = Stream::default();
        for (t, a, b) in [("id", 0, 1), ("raw", 2, 9), ("id", 10, 11)] {
            let t = s.ensure(sym(t));
            s.tokens.extend([t, a, b]);
        }
        let pass = embed_grammars(vec![(
            "raw",
            EmbedEntry {
                trim_start: 1,
                trim_end: 1,
                wrap_token: Some("punctuation"),
                ..EmbedEntry::of(words())
            },
        )]);
        let out = run(&input, s, &[pass]);
        let got: Vec<_> = (0..out.count())
            .map(|i| (name(out.ty(i)), out.start(i), out.end(i)))
            .collect();
        assert_eq!(
            got,
            [
                ("id", 0, 1),
                ("punctuation", 2, 3),
                ("word", 3, 5),
                ("word", 6, 8),
                ("punctuation", 8, 9),
                ("id", 10, 11)
            ]
        );
    }

    #[test]
    fn embed_interleaved_keeps_holes() {
        // `ab${x}cd`: content "ab", hole over token 1, content "cd" -> "ab   cd" sub-source.
        let input = utf16("ab${x}cd");
        let mut s = Stream::default();
        for (t, a, b) in [("tpl", 0, 2), ("hole", 2, 6), ("tpl", 6, 8)] {
            let t = s.ensure(sym(t));
            s.tokens.extend([t, a, b]);
        }
        let scan: GroupScanFn = Box::new(|_, s, i| {
            (i == 0 && s.ty(0) == sym("tpl")).then(|| Group {
                token_start: 0,
                token_end: 3,
                regions: vec![
                    Region::Content {
                        source_start: 0,
                        source_end: 2,
                    },
                    Region::Hole {
                        source_start: 2,
                        source_end: 6,
                        token_start: 1,
                        token_end: 2,
                    },
                    Region::Content {
                        source_start: 6,
                        source_end: 8,
                    },
                ],
                language: None,
            })
        });
        let out = run(&input, s, &[embed_interleaved(scan, Some(words()), ' ')]);
        let got: Vec<_> = (0..out.count()).map(|i| name(out.ty(i))).collect();
        assert_eq!(got, ["word", "hole", "word"]);
    }
}
