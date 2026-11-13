//! owner: D3a-WP4 — 30 §6.6 reclassifier runtime: port of @twinkleplop/core 0.2.1 `lib/core/src/reclassifier.ts`
//! (pipeline, claims, precedence), `fidelity.ts`, `scan.ts` and the small primitives in `prims.rs`.
//!
//! Model: a [`Stream`] is JS's `TokenizeResult`. Token triples are `[type, start, end]` with UTF-16 offsets
//! into the `&[u16]` input, but the type is a process-wide interned [`Sym`] instead of an index into a
//! per-result `token_types` array. Only type *names* are observable, so this is equivalent.
//! `Stream::vocab` keeps JS's `token_types` membership (the "is this name in the vocabulary" checks that make
//! some passes fail closed). Fidelity is always "high" (guided-diff never passes options), so `tag`/`always`
//! collapse into plain pipeline entries.

pub(crate) mod embed;
pub(crate) mod frame;
pub(crate) mod prims;
pub(crate) mod rewrite;
#[cfg(test)]
mod upstream;

use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

/// An interned token type name.
pub(crate) type Sym = u32;

struct Interner {
    names: Vec<&'static str>,
    ids: HashMap<&'static str, Sym>,
}

fn interner() -> &'static RwLock<Interner> {
    static I: OnceLock<RwLock<Interner>> = OnceLock::new();
    I.get_or_init(|| {
        RwLock::new(Interner {
            names: Vec::new(),
            ids: HashMap::new(),
        })
    })
}

/// The id of `name`, interning it on first use.
// ponytail: new names are leaked; they are bounded (grammar names + markdown's style combinations).
pub(crate) fn sym(name: &str) -> Sym {
    if let Some(&id) = interner().read().unwrap().ids.get(name) {
        return id;
    }
    let mut w = interner().write().unwrap();
    if let Some(&id) = w.ids.get(name) {
        return id;
    }
    let name: &'static str = Box::leak(name.to_owned().into_boxed_str());
    let id = w.names.len() as Sym;
    w.names.push(name);
    w.ids.insert(name, id);
    id
}

pub(crate) fn name(s: Sym) -> &'static str {
    interner().read().unwrap().names[s as usize]
}

/// The base type names the runtime reads in hot loops, interned once.
pub(crate) struct Common {
    pub identifier: Sym,
    pub punctuation: Sym,
    pub keyword: Sym,
    pub operator: Sym,
    pub ty: Sym,
    pub function: Sym,
}

pub(crate) fn common() -> &'static Common {
    static C: OnceLock<Common> = OnceLock::new();
    C.get_or_init(|| Common {
        identifier: sym("identifier"),
        punctuation: sym("punctuation"),
        keyword: sym("keyword"),
        operator: sym("operator"),
        ty: sym("type"),
        function: sym("function"),
    })
}

/// `TokenizeResult`: tokens as `[type, start, end]` triples (UTF-16 offsets), the vocabulary, and the frame
/// table of an upstream `frame_track` stage.
#[derive(Clone, Default)]
pub(crate) struct Stream {
    pub tokens: Vec<u32>,
    pub vocab: Vec<Sym>,
    pub frames: Option<Arc<frame::FrameTable>>,
    /// Carries a sub-language error through pass closures, like an upstream exception.
    pub failure: Option<crate::highlight::HighlightError>,
}

impl Stream {
    pub fn count(&self) -> usize {
        self.tokens.len() / 3
    }
    pub fn ty(&self, i: usize) -> Sym {
        self.tokens[i * 3]
    }
    pub fn start(&self, i: usize) -> usize {
        self.tokens[i * 3 + 1] as usize
    }
    pub fn end(&self, i: usize) -> usize {
        self.tokens[i * 3 + 2] as usize
    }
    /// `token_types.indexOf(name) >= 0`.
    pub fn has(&self, s: Sym) -> bool {
        self.vocab.contains(&s)
    }
    /// `ensure(name)`: append `s` to the vocabulary when missing.
    pub fn ensure(&mut self, s: Sym) -> Sym {
        ensure(&mut self.vocab, s)
    }
}

pub(crate) fn ensure(vocab: &mut Vec<Sym>, s: Sym) -> Sym {
    if !vocab.contains(&s) {
        vocab.push(s);
    }
    s
}

/// `ClaimSink` plus the batch's shared `token_types` copy.
pub(crate) struct Claims {
    pub vocab: Vec<Sym>,
    buf: Vec<(u32, Sym, i32)>,
}

impl Claims {
    pub fn new(vocab: Vec<Sym>) -> Claims {
        Claims { vocab, buf: Vec::new() }
    }
    pub fn emit(&mut self, token: usize, ty: Sym, precedence: i32) {
        self.buf.push((token as u32, ty, precedence));
    }
    pub fn has(&self, s: Sym) -> bool {
        self.vocab.contains(&s)
    }
    pub fn ensure(&mut self, s: Sym) -> Sym {
        ensure(&mut self.vocab, s)
    }
    /// `merge_and_apply_buffer`: higher precedence wins; on a tie the first-emitted claim wins.
    fn apply(&self, tokens: &mut [u32]) {
        let mut winner: Vec<Option<(Sym, i32)>> = vec![None; tokens.len() / 3];
        for &(i, ty, p) in &self.buf {
            let w = &mut winner[i as usize];
            if w.is_none_or(|(_, wp)| p > wp) {
                *w = Some((ty, p));
            }
        }
        for (i, w) in winner.into_iter().enumerate() {
            if let Some((ty, _)) = w {
                tokens[i * 3] = ty;
            }
        }
    }
}

pub(crate) type ApplyFn = Box<dyn Fn(&[u16], Stream) -> Stream + Send + Sync>;
pub(crate) type ClaimFn = Box<dyn Fn(&[u16], &Stream, &mut Claims) + Send + Sync>;

/// One pipeline entry: a mutating `Reclassifier`, or a claim producer (`ClaimingReclassifier.__claim`).
pub(crate) enum Pass {
    Apply(ApplyFn),
    Claim(ClaimFn),
}

impl Pass {
    pub fn apply(f: impl Fn(&[u16], Stream) -> Stream + Send + Sync + 'static) -> Pass {
        Pass::Apply(Box::new(f))
    }
    pub fn claim(f: impl Fn(&[u16], &Stream, &mut Claims) + Send + Sync + 'static) -> Pass {
        Pass::Claim(Box::new(f))
    }
}

/// `reclassify(pipeline)(input, result)`: mutating passes run in order; consecutive claim producers batch
/// (all see the same stream, claims merge by precedence, apply once).
pub(crate) fn run(input: &[u16], mut s: Stream, passes: &[Pass]) -> Stream {
    let mut i = 0;
    while i < passes.len() && s.failure.is_none() {
        match &passes[i] {
            Pass::Apply(f) => {
                let prior = s.frames.clone();
                let len = s.tokens.len();
                s = f(input, s);
                // auto-carry frames across passes that kept the token count.
                if s.frames.is_none() && s.tokens.len() == len {
                    s.frames = prior;
                }
                i += 1;
            }
            Pass::Claim(_) => {
                let mut claims = Claims::new(s.vocab.clone());
                while let Some(Pass::Claim(f)) = passes.get(i) {
                    f(input, &s, &mut claims);
                    i += 1;
                }
                claims.apply(&mut s.tokens);
                s.vocab = claims.vocab;
            }
        }
    }
    s
}

/// `as_claim_producer(claim_fn)` used in apply mode (outside a batch).
pub(crate) fn apply_claims(input: &[u16], s: &mut Stream, f: impl FnOnce(&[u16], &Stream, &mut Claims)) {
    let mut claims = Claims::new(s.vocab.clone());
    f(input, s, &mut claims);
    claims.apply(&mut s.tokens);
    s.vocab = claims.vocab;
}

/// `precedence_for(type_name)`.
pub(crate) fn precedence_for(name: &str) -> i32 {
    match name {
        "identifier" => 0,
        "punctuation" | "operator" => 5,
        "variable" => 10,
        "parameter" => 15,
        "property" => 20,
        "function" => 30,
        "builtin" => 40,
        "type" => 45,
        "class_name" => 50,
        "constant" => 55,
        "keyword" => 70,
        "boolean" | "null" | "number" => 75,
        "comment" | "string" => 80,
        _ => 25,
    }
}

/// `input.slice(s, e) === text`, on UTF-16 units.
pub(crate) fn text_is(input: &[u16], s: usize, e: usize, text: &str) -> bool {
    let mut units = text.encode_utf16();
    input[s..e].iter().all(|&u| units.next() == Some(u)) && units.next().is_none()
}

/// `input.slice(s, e)`.
pub(crate) fn text(input: &[u16], s: usize, e: usize) -> String {
    String::from_utf16_lossy(&input[s..e])
}

/// `input.charCodeAt(i)` (NaN past the end reads as no unit).
pub(crate) fn unit(input: &[u16], i: usize) -> Option<u16> {
    input.get(i).copied()
}

pub(crate) fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// `make_token_view` (scan.ts): trivia-aware neighbour lookups.
pub(crate) struct TokenView<'a> {
    pub input: &'a [u16],
    pub tokens: &'a [u32],
    pub count: usize,
    trivia: Vec<Sym>,
}

impl<'a> TokenView<'a> {
    /// Trivia names not in `vocab` are dropped, as `indexOf < 0` does in JS.
    pub fn new(input: &'a [u16], tokens: &'a [u32], vocab: &[Sym], trivia: &[&str]) -> TokenView<'a> {
        let trivia = trivia.iter().map(|n| sym(n)).filter(|s| vocab.contains(s)).collect();
        TokenView {
            input,
            tokens,
            count: tokens.len() / 3,
            trivia,
        }
    }
    pub fn kind_of(&self, i: usize) -> Sym {
        self.tokens[i * 3]
    }
    pub fn text_of(&self, i: usize) -> String {
        text(
            self.input,
            self.tokens[i * 3 + 1] as usize,
            self.tokens[i * 3 + 2] as usize,
        )
    }
    pub fn text_is(&self, i: usize, t: &str) -> bool {
        text_is(
            self.input,
            self.tokens[i * 3 + 1] as usize,
            self.tokens[i * 3 + 2] as usize,
            t,
        )
    }
    pub fn is_trivia(&self, i: usize) -> bool {
        self.trivia.contains(&self.tokens[i * 3])
    }
    /// The smallest index `>= from` that isn't trivia.
    pub fn next_non_trivia(&self, from: usize) -> Option<usize> {
        (from..self.count).find(|&i| !self.is_trivia(i))
    }
    /// The largest index `<= from` that isn't trivia.
    pub fn prev_non_trivia(&self, from: isize) -> Option<usize> {
        if from < 0 || self.count == 0 {
            return None;
        }
        (0..=(from as usize).min(self.count.saturating_sub(1)))
            .rev()
            .find(|&i| !self.is_trivia(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claims_merge_by_precedence_then_first_emitted() {
        let (a, b, c) = (sym("identifier"), sym("function"), sym("constant"));
        let mut s = Stream {
            tokens: vec![a, 0, 1, a, 1, 2],
            vocab: vec![a],
            frames: None,
            failure: None,
        };
        let passes = [
            Pass::claim(move |_, _, k| {
                k.emit(0, b, 30);
                k.emit(1, b, 30);
            }),
            Pass::claim(move |_, _, k| {
                k.ensure(c);
                k.emit(0, c, 55);
                k.emit(1, c, 30);
            }),
        ];
        s = run(&[], s, &passes);
        assert_eq!(s.tokens, vec![c, 0, 1, b, 1, 2]);
        assert!(s.has(c));
    }

    #[test]
    fn text_is_compares_units() {
        let u = utf16("a😀b");
        assert!(text_is(&u, 1, 3, "😀"));
        assert!(!text_is(&u, 1, 3, "😀b"));
        assert!(text_is(&u, 0, 0, ""));
    }

    #[test]
    fn empty_token_view_has_no_neighbours() {
        let view = TokenView::new(&[], &[], &[], &["comment"]);
        assert_eq!(view.next_non_trivia(0), None);
        assert_eq!(view.prev_non_trivia(0), None);
        assert_eq!(view.prev_non_trivia(-1), None);
    }
}
