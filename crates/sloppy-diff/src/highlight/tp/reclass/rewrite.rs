//! owner: D3a-WP4 — 30 §6.6 `rewrite_types` and its pattern language (core 0.2.1 reclassifier.ts: the DSL
//! combinators, the forward/backward matchers, `params`, `type_span`, the anchor gates and claim emission).
//!
//! The JS compiles patterns to a backtracking bytecode VM. Its semantics are PEG: `any_of` is ordered choice
//! with no backtracking into a committed branch, `optional` restores on failure, `repeat` is possessive, and
//! captures recorded on abandoned branches are dropped. This is the same thing as a recursive matcher, which is
//! what this file is.

use super::frame::{BRACKET_BRACE, FrameTable, KIND_TOP, SIGNAL_TERNARY_COLON};
use super::{Claims, Pass, Stream, Sym, common, name, precedence_for, sym, text_is, unit, utf16};

mod params;
mod type_span;

const PAREN_OPEN: u16 = b'(' as u16;
const PAREN_CLOSE: u16 = b')' as u16;
const BRACKET_OPEN: u16 = b'[' as u16;
const BRACKET_CLOSE: u16 = b']' as u16;
const BRACE_OPEN: u16 = b'{' as u16;
const BRACE_CLOSE: u16 = b'}' as u16;
const COLON: u16 = b':' as u16;
const COMMA: u16 = b',' as u16;
const SEMI: u16 = b';' as u16;
const DOT: u16 = b'.' as u16;
const LT: u16 = b'<' as u16;
const GT: u16 = b'>' as u16;
const EQ: u16 = b'=' as u16;
const QMARK: u16 = b'?' as u16;
const PIPE: u16 = b'|' as u16;
const AMP: u16 = b'&' as u16;
const BANG: u16 = b'!' as u16;

fn is_open(c: u16) -> bool {
    c == PAREN_OPEN || c == BRACKET_OPEN || c == BRACE_OPEN
}
fn is_close(c: u16) -> bool {
    c == PAREN_CLOSE || c == BRACKET_CLOSE || c == BRACE_CLOSE
}

/// `CharPredName`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Pred {
    /// `/^[A-Z][A-Z0-9_]+$/`
    UpperSnake,
    /// An initial `A-Z` plus a lowercase ASCII letter somewhere (a single uppercase letter passes).
    Pascal,
}

impl Pred {
    pub fn test(self, input: &[u16], s: usize, e: usize) -> bool {
        let t = &input[s..e];
        let upper = |c: u16| (0x41..=0x5a).contains(&c);
        match self {
            Pred::UpperSnake => {
                t.len() >= 2
                    && upper(t[0])
                    && t[1..]
                        .iter()
                        .all(|&c| upper(c) || (0x30..=0x39).contains(&c) || c == 0x5f)
            }
            Pred::Pascal => {
                !t.is_empty() && upper(t[0]) && (t.len() == 1 || t[1..].iter().any(|c| (0x61..=0x7a).contains(c)))
            }
        }
    }
}

/// `type(name, value?, {text_pred?})`.
#[derive(Clone, Debug)]
pub(crate) struct TypeSpec {
    pub ty: Sym,
    pub values: Option<Vec<Vec<u16>>>,
    pub pred: Option<Pred>,
}

impl TypeSpec {
    fn test(&self, input: &[u16], s: &Stream, i: usize, suffix: bool) -> bool {
        if s.ty(i) != self.ty {
            return false;
        }
        let (a, b) = (s.start(i), s.end(i));
        if let Some(values) = &self.values {
            let hit = if suffix {
                values
                    .iter()
                    .any(|v| v.len() <= b - a && input[b - v.len()..b] == v[..])
            } else {
                values.iter().any(|v| input[a..b] == v[..])
            };
            if !hit {
                return false;
            }
        }
        self.pred.is_none_or(|p| p.test(input, a, b))
    }
}

/// `params({...})` (see the field docs on the JS `ParamsPatternSpec`).
#[derive(Clone, Debug)]
pub(crate) struct Params {
    pub into: &'static str,
    pub find_open: FindOpen,
    pub strategy: Strategy,
    pub separator: char,
    pub default_introducer: Option<&'static str>,
    pub transparent_texts_for_type: Vec<(&'static str, Vec<&'static str>)>,
    pub skip_generics: bool,
    pub skip_ts_return_type: bool,
    pub skip_in_type_position: bool,
    pub scan_max_tokens: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FindOpen {
    StartsWith,
    Scan,
    Arrow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Strategy {
    FirstIdent,
    CarryPending,
}

impl Params {
    /// The JS defaults: starts_with, first_ident, ",", 64.
    pub fn into(into: &'static str) -> Params {
        Params {
            into,
            find_open: FindOpen::StartsWith,
            strategy: Strategy::FirstIdent,
            separator: ',',
            default_introducer: None,
            transparent_texts_for_type: Vec::new(),
            skip_generics: false,
            skip_ts_return_type: false,
            skip_in_type_position: false,
            scan_max_tokens: 64,
        }
    }
}

/// `type_span({...})` (see the field docs on the JS `TypeSpanPatternSpec`).
#[derive(Clone, Debug)]
pub(crate) struct TypeSpan {
    pub into: &'static str,
    pub exit_on_comma: bool,
    pub exit_on_eq: bool,
    pub exit_on_qmark: bool,
    pub enter_angle: bool,
    pub brace_exit_on_closer: bool,
    pub value_op_terminators: Vec<&'static str>,
    pub stmt_keyword_terminators: Vec<&'static str>,
    pub type_terminal_keywords: Vec<&'static str>,
    pub verify_generic_args: bool,
}

impl TypeSpan {
    /// The JS defaults: exit on `,` and `=`, nothing else.
    pub fn into(into: &'static str) -> TypeSpan {
        TypeSpan {
            into,
            exit_on_comma: true,
            exit_on_eq: true,
            exit_on_qmark: false,
            enter_angle: false,
            brace_exit_on_closer: false,
            value_op_terminators: Vec::new(),
            stmt_keyword_terminators: Vec::new(),
            type_terminal_keywords: Vec::new(),
            verify_generic_args: false,
        }
    }
}

/// `TokenPatternSpec`.
#[derive(Clone, Debug)]
pub(crate) enum Pat {
    Type(TypeSpec),
    Seq(Vec<Pat>),
    AnyOf(Vec<Pat>),
    Optional(Box<Pat>),
    Capture(&'static str, Box<Pat>),
    Balanced {
        open: u16,
        close: u16,
        max_tokens: usize,
        punct: Sym,
    },
    Repeat(Box<Pat>, Option<Box<Pat>>),
    Not(TypeSpec),
    Params(Box<Params>),
    TypeSpan(Box<TypeSpan>),
    /// What the JS compiles a misplaced construct to: always fails.
    Never,
}

/// `type(name)`.
pub(crate) fn ty(name: &str) -> Pat {
    Pat::Type(TypeSpec {
        ty: sym(name),
        values: None,
        pred: None,
    })
}
/// `type(name, values)`.
pub(crate) fn ty_text(name: &str, values: &[&str]) -> Pat {
    Pat::Type(TypeSpec {
        ty: sym(name),
        values: Some(values.iter().map(|v| utf16(v)).collect()),
        pred: None,
    })
}
/// `type(name, undefined, {text_pred})`.
pub(crate) fn ty_pred(name: &str, pred: Pred) -> Pat {
    Pat::Type(TypeSpec {
        ty: sym(name),
        values: None,
        pred: Some(pred),
    })
}
pub(crate) fn seq(children: Vec<Pat>) -> Pat {
    Pat::Seq(children)
}
pub(crate) fn any_of(branches: Vec<Pat>) -> Pat {
    Pat::AnyOf(branches)
}
pub(crate) fn optional(inner: Pat) -> Pat {
    Pat::Optional(Box::new(inner))
}
pub(crate) fn capture(name: &'static str, inner: Pat) -> Pat {
    Pat::Capture(name, Box::new(inner))
}
/// `balanced_parens(open, close)` with the defaults `max_tokens = 200`, `punct_type = "punctuation"`.
pub(crate) fn balanced_parens(open: char, close: char) -> Pat {
    Pat::Balanced {
        open: open as u16,
        close: close as u16,
        max_tokens: 200,
        punct: sym("punctuation"),
    }
}
pub(crate) fn repeat(inner: Pat, separator: Option<Pat>) -> Pat {
    Pat::Repeat(Box::new(inner), separator.map(Box::new))
}
/// `not(inner)`; `inner` must be a `ty*` pattern.
pub(crate) fn not(inner: Pat) -> Pat {
    match inner {
        Pat::Type(t) => Pat::Not(t),
        _ => Pat::Never,
    }
}
pub(crate) fn params(p: Params) -> Pat {
    Pat::Params(Box::new(p))
}
pub(crate) fn type_span(t: TypeSpan) -> Pat {
    Pat::TypeSpan(Box::new(t))
}

/// `AnchorSpec` (or a bare type name, `Rule::new`).
#[derive(Clone, Debug)]
pub(crate) struct Anchor {
    pub ty: Sym,
    pub value: Option<Vec<Vec<u16>>>,
    pub value_ends_with: Option<Vec<Vec<u16>>>,
    pub text_pred: Option<Pred>,
    pub at_start: bool,
    pub frame_kinds: Vec<&'static str>,
    pub frame_direct: bool,
    pub ternary_colon: Option<bool>,
    pub stmt_flags_all: Vec<&'static str>,
    pub stmt_flags_none: Vec<&'static str>,
}

/// `RewriteRule.rewrite`.
#[derive(Clone, Debug)]
pub(crate) enum Rewrite {
    /// Rewrite the anchor token.
    To(Sym),
    /// `{capture_name: type_name}`: rewrite every token of every span each capture recorded.
    Captures(Vec<(&'static str, Sym)>),
}

/// `RewriteRule`, built with chained setters: `Rule::new("identifier").when(..).to("function")`.
#[derive(Clone, Debug)]
pub(crate) struct Rule {
    pub anchor: Anchor,
    pub before: Option<Pat>,
    pub when: Option<Pat>,
    pub rewrite: Rewrite,
    pub precedence: Option<i32>,
}

impl Rule {
    pub fn new(anchor_type: &str) -> Rule {
        Rule {
            anchor: Anchor {
                ty: sym(anchor_type),
                value: None,
                value_ends_with: None,
                text_pred: None,
                at_start: false,
                frame_kinds: Vec::new(),
                frame_direct: false,
                ternary_colon: None,
                stmt_flags_all: Vec::new(),
                stmt_flags_none: Vec::new(),
            },
            before: None,
            when: None,
            rewrite: Rewrite::Captures(Vec::new()),
            precedence: None,
        }
    }
    pub fn value(mut self, values: &[&str]) -> Rule {
        self.anchor.value = Some(values.iter().map(|v| utf16(v)).collect());
        self
    }
    pub fn value_ends_with(mut self, values: &[&str]) -> Rule {
        self.anchor.value_ends_with = Some(values.iter().map(|v| utf16(v)).collect());
        self
    }
    pub fn text_pred(mut self, p: Pred) -> Rule {
        self.anchor.text_pred = Some(p);
        self
    }
    pub fn at_start(mut self) -> Rule {
        self.anchor.at_start = true;
        self
    }
    pub fn frame_kinds(mut self, kinds: &[&'static str]) -> Rule {
        self.anchor.frame_kinds = kinds.to_vec();
        self
    }
    pub fn frame_direct(mut self) -> Rule {
        self.anchor.frame_direct = true;
        self
    }
    pub fn ternary_colon(mut self, set: bool) -> Rule {
        self.anchor.ternary_colon = Some(set);
        self
    }
    pub fn stmt_flags_all(mut self, flags: &[&'static str]) -> Rule {
        self.anchor.stmt_flags_all = flags.to_vec();
        self
    }
    pub fn stmt_flags_none(mut self, flags: &[&'static str]) -> Rule {
        self.anchor.stmt_flags_none = flags.to_vec();
        self
    }
    pub fn before(mut self, p: Pat) -> Rule {
        self.before = Some(p);
        self
    }
    pub fn when(mut self, p: Pat) -> Rule {
        self.when = Some(p);
        self
    }
    pub fn to(mut self, target: &str) -> Rule {
        self.rewrite = Rewrite::To(sym(target));
        self
    }
    pub fn captures(mut self, map: &[(&'static str, &str)]) -> Rule {
        self.rewrite = Rewrite::Captures(map.iter().map(|&(c, t)| (c, sym(t))).collect());
        self
    }
    pub fn precedence(mut self, p: i32) -> Rule {
        self.precedence = Some(p);
        self
    }
}

/// Arrow-mode `params` must be the first thing `when` emits; anywhere else it compiles to a failure.
fn place_arrow(p: Pat, first: bool) -> Pat {
    match p {
        Pat::Params(ps) if ps.find_open == FindOpen::Arrow && !first => Pat::Never,
        Pat::Seq(children) => {
            let mut first = first;
            Pat::Seq(
                children
                    .into_iter()
                    .map(|c| {
                        let out = place_arrow(c, first);
                        first = first && matches!(&out, Pat::Seq(v) if v.is_empty());
                        out
                    })
                    .collect(),
            )
        }
        Pat::AnyOf(b) => Pat::AnyOf(b.into_iter().map(|c| place_arrow(c, false)).collect()),
        Pat::Optional(i) => Pat::Optional(Box::new(place_arrow(*i, false))),
        Pat::Capture(n, i) => Pat::Capture(n, Box::new(place_arrow(*i, false))),
        Pat::Repeat(i, s) => Pat::Repeat(
            Box::new(place_arrow(*i, false)),
            s.map(|s| Box::new(place_arrow(*s, false))),
        ),
        other => other,
    }
}

/// `rewrite_types(rules, {trivia})` as a claim-producing pass.
pub(crate) fn rewrite_types(rules: Vec<Rule>, trivia: &[&str]) -> Pass {
    Pass::Claim(Box::new(rewriter(rules, trivia)))
}

/// The `__claim` function of `rewrite_types(rules, {trivia})`.
pub(crate) fn rewriter(
    rules: Vec<Rule>,
    trivia: &[&str],
) -> impl Fn(&[u16], &Stream, &mut Claims) + Send + Sync + use<> {
    let rules: Vec<Rule> = rules
        .into_iter()
        .map(|mut r| {
            r.when = r.when.map(|w| place_arrow(w, true));
            r
        })
        .collect();
    let trivia: Vec<Sym> = trivia.iter().map(|t| sym(t)).collect();
    move |input, s, claims| run_rules(&rules, &trivia, input, s, claims)
}

fn run_rules(rules: &[Rule], trivia: &[Sym], input: &[u16], s: &Stream, claims: &mut Claims) {
    // Upstream compiles rules in order against a growing scratch vocabulary. A `when`
    // sees earlier rules' targets, but not its own targets (not() must still fail closed).
    let mut live = Vec::new();
    for r in rules {
        if !claims.has(r.anchor.ty) {
            continue;
        }
        live.push((r, claims.vocab.clone()));
        match &r.rewrite {
            Rewrite::To(t) => {
                claims.ensure(*t);
            }
            Rewrite::Captures(map) => {
                for &(cap, t) in map {
                    if declares(r.when.as_ref(), cap) {
                        claims.ensure(t);
                    }
                }
            }
        }
    }
    if live.is_empty() {
        return;
    }
    let vocab = claims.vocab.clone();
    let frames = s.frames.as_deref();
    let count = s.count();
    let mut m = Matcher {
        input,
        s,
        trivia,
        count,
        vocab: &vocab,
        frames,
        caps: Vec::new(),
    };
    for i in 0..count {
        let t = s.ty(i);
        if trivia.contains(&t) {
            continue;
        }
        for (r, rule_vocab) in live.iter().filter(|(r, _)| r.anchor.ty == t) {
            m.vocab = rule_vocab;
            if !m.gates(r, i) {
                continue;
            }
            if let Some(before) = &r.before
                && m.back(before, i as isize - 1).is_none()
            {
                continue;
            }
            m.caps.clear();
            if let Some(when) = &r.when
                && m.fwd(when, i + 1).is_none()
            {
                continue;
            }
            let prec = |t: Sym| r.precedence.unwrap_or_else(|| precedence_for(name(t)));
            match &r.rewrite {
                Rewrite::To(t) => claims.emit(i, *t, prec(*t)),
                Rewrite::Captures(map) => {
                    for &(cap, a, b) in &m.caps {
                        if let Some(&(_, t)) = map.iter().find(|(c, _)| *c == cap) {
                            for k in a..b {
                                claims.emit(k, t, prec(t));
                            }
                        }
                    }
                }
            }
            break; // first match wins per position
        }
    }
}

fn declares(p: Option<&Pat>, cap: &str) -> bool {
    let Some(p) = p else { return false };
    match p {
        Pat::Capture(n, i) => *n == cap || declares(Some(i), cap),
        Pat::Params(ps) => ps.into == cap,
        Pat::TypeSpan(t) => t.into == cap,
        Pat::Seq(v) | Pat::AnyOf(v) => v.iter().any(|c| declares(Some(c), cap)),
        Pat::Optional(i) => declares(Some(i), cap),
        Pat::Repeat(i, s) => declares(Some(i), cap) || declares(s.as_deref(), cap),
        _ => false,
    }
}

struct Matcher<'a> {
    input: &'a [u16],
    s: &'a Stream,
    trivia: &'a [Sym],
    count: usize,
    vocab: &'a [Sym],
    frames: Option<&'a FrameTable>,
    /// The capture log: `(capture name, start token, end token)` per occurrence.
    caps: Vec<(&'static str, usize, usize)>,
}

impl Matcher<'_> {
    fn trivia(&self, i: usize) -> bool {
        self.trivia.contains(&self.s.ty(i))
    }
    fn skip(&self, mut i: usize) -> usize {
        while i < self.count && self.trivia(i) {
            i += 1;
        }
        i
    }
    fn next_non_trivia(&self, from: usize) -> Option<usize> {
        let i = self.skip(from);
        (i < self.count).then_some(i)
    }
    fn prev_non_trivia(&self, from: isize) -> Option<usize> {
        let mut i = from;
        while i >= 0 && self.trivia(i as usize) {
            i -= 1;
        }
        (i >= 0).then_some(i as usize)
    }
    fn u(&self, at: usize) -> Option<u16> {
        unit(self.input, at)
    }
    fn first_unit(&self, i: usize) -> Option<u16> {
        self.u(self.s.start(i))
    }
    fn last_unit(&self, i: usize) -> Option<u16> {
        self.s.end(i).checked_sub(1).and_then(|p| self.u(p))
    }
    fn is(&self, i: usize, t: &str) -> bool {
        text_is(self.input, self.s.start(i), self.s.end(i), t)
    }
    fn units(&self, i: usize) -> &[u16] {
        &self.input[self.s.start(i)..self.s.end(i)]
    }

    /// The anchor's text, frame and signal gates.
    fn gates(&self, r: &Rule, i: usize) -> bool {
        let a = &r.anchor;
        let (st, en) = (self.s.start(i), self.s.end(i));
        if let Some(values) = &a.value
            && !values.iter().any(|v| self.input[st..en] == v[..])
        {
            return false;
        }
        if let Some(values) = &a.value_ends_with
            && !values
                .iter()
                .any(|v| v.len() <= en - st && self.input[en - v.len()..en] == v[..])
        {
            return false;
        }
        if a.at_start || !a.frame_kinds.is_empty() {
            let Some(f) = self.frames else { return false };
            if a.at_start && f.at_start.get(i) != Some(&1) {
                return false;
            }
            if !a.frame_kinds.is_empty() {
                let kind = if a.frame_direct {
                    f.frames[f.active_frame[i] as usize].kind
                } else {
                    let mut fi = f.active_frame[i] as usize;
                    while fi > 0 && f.frames[fi].bracket != BRACKET_BRACE {
                        fi = f.frames[fi].parent as usize;
                    }
                    if f.frames[fi].bracket == BRACKET_BRACE {
                        f.frames[fi].kind
                    } else {
                        KIND_TOP
                    }
                };
                if !a
                    .frame_kinds
                    .iter()
                    .any(|k| f.kind_names.iter().position(|n| n == k) == Some(kind as usize))
                {
                    return false;
                }
            }
        }
        if a.ternary_colon.is_some() || !a.stmt_flags_all.is_empty() || !a.stmt_flags_none.is_empty() {
            let Some(f) = self.frames else { return false };
            let Some(&sig) = f.signals.get(i) else { return false };
            if let Some(want) = a.ternary_colon
                && ((sig & SIGNAL_TERNARY_COLON) != 0) != want
            {
                return false;
            }
            let mut dead = false;
            let mut mask = |names: &[&str]| {
                names
                    .iter()
                    .fold(0u8, |m, n| match f.flag_names.iter().position(|f| f == n) {
                        Some(k) => m | (1 << (k + 1)),
                        None => {
                            dead = true;
                            m
                        }
                    })
            };
            let all = mask(&a.stmt_flags_all);
            let none = mask(&a.stmt_flags_none);
            if dead || sig & all != all || sig & none != 0 {
                return false;
            }
        }
        if let Some(p) = a.text_pred
            && !p.test(self.input, st, en)
        {
            return false;
        }
        true
    }

    /// The forward matcher (`match_bytecode`): the index after the match, or `None`.
    fn fwd(&mut self, p: &Pat, i: usize) -> Option<usize> {
        match p {
            Pat::Type(t) => {
                let i = self.skip(i);
                (i < self.count && t.test(self.input, self.s, i, false)).then_some(i + 1)
            }
            Pat::Seq(children) => children.iter().try_fold(i, |i, c| self.fwd(c, i)),
            Pat::AnyOf(branches) => {
                for b in branches {
                    let mark = self.caps.len();
                    if let Some(j) = self.fwd(b, i) {
                        return Some(j);
                    }
                    self.caps.truncate(mark);
                }
                None
            }
            Pat::Optional(inner) => {
                let mark = self.caps.len();
                self.fwd(inner, i).or_else(|| {
                    self.caps.truncate(mark);
                    Some(i)
                })
            }
            Pat::Capture(name, inner) => {
                let start = self.skip(i);
                let end = self.fwd(inner, start)?;
                self.caps.push((name, start, end));
                Some(end)
            }
            Pat::Balanced {
                open,
                close,
                max_tokens,
                punct,
            } => self.balanced(self.skip(i), *punct, *open, *close, *max_tokens),
            Pat::Repeat(inner, sep) => {
                let mut i = i;
                if let Some(sep) = sep {
                    let mark = self.caps.len();
                    match self.fwd(inner, i) {
                        Some(j) => i = j,
                        None => {
                            self.caps.truncate(mark);
                            return Some(i);
                        }
                    }
                    loop {
                        let mark = self.caps.len();
                        match self.fwd(sep, i).and_then(|j| self.fwd(inner, j)) {
                            Some(j) if j != i => i = j,
                            Some(_) => return Some(i),
                            None => {
                                self.caps.truncate(mark);
                                return Some(i);
                            }
                        }
                    }
                }
                loop {
                    let mark = self.caps.len();
                    match self.fwd(inner, i) {
                        Some(j) if j != i => i = j,
                        Some(_) => return Some(i),
                        None => {
                            self.caps.truncate(mark);
                            return Some(i);
                        }
                    }
                }
            }
            Pat::Not(t) => {
                // an inner type the vocabulary lacks fails closed.
                if !self.vocab.contains(&t.ty) {
                    return None;
                }
                let i = self.skip(i);
                (i >= self.count || !t.test(self.input, self.s, i, false)).then_some(i)
            }
            Pat::Params(ps) => {
                if !self.base_types() {
                    return None;
                }
                self.params(ps, i)
            }
            Pat::TypeSpan(ts) => {
                if !self.base_types() {
                    return None;
                }
                self.type_span(ts, i)
            }
            Pat::Never => None,
        }
    }

    /// The backward matcher for `before` (`match_bytecode_reverse`): values match as suffixes.
    fn back(&mut self, p: &Pat, i: isize) -> Option<isize> {
        match p {
            Pat::Type(t) => {
                let i = self.prev_non_trivia(i)?;
                t.test(self.input, self.s, i, true).then_some(i as isize - 1)
            }
            Pat::Seq(children) => children.iter().rev().try_fold(i, |i, c| self.back(c, i)),
            Pat::AnyOf(branches) => branches.iter().find_map(|b| self.back(b, i)),
            Pat::Optional(inner) => self.back(inner, i).or(Some(i)),
            _ => None,
        }
    }

    fn base_types(&self) -> bool {
        self.vocab.contains(&common().identifier) && self.vocab.contains(&common().punctuation)
    }

    /// `run_balanced`.
    fn balanced(&self, idx: usize, punct: Sym, open: u16, close: u16, max_tokens: usize) -> Option<usize> {
        if idx >= self.count || self.s.ty(idx) != punct || self.first_unit(idx) != Some(open) {
            return None;
        }
        let mut depth = 0i32;
        let limit = self.count.min(idx + 1 + max_tokens);
        for k in std::iter::once(idx).chain(idx + 1..limit) {
            if self.s.ty(k) != punct {
                continue;
            }
            for &c in self.units(k) {
                if c == open {
                    depth += 1;
                } else if c == close {
                    depth -= 1;
                    if depth == 0 {
                        return Some(k + 1);
                    }
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests;
