//! owner: D3a-WP4 — 30 §6.6 `frame_track` (core 0.2.1 `frame_track.ts` + the frame types of `types.ts`): one
//! bracket-aware walk that records each token's frame, depths, `at_start`, brace kinds and signal bits.

use std::sync::Arc;

use super::{Pass, Stream, Sym, sym, utf16};

pub(crate) const BRACKET_PAREN: i32 = 0;
pub(crate) const BRACKET_BRACE: i32 = 1;
pub(crate) const BRACKET_BRACKET: i32 = 2;
pub(crate) const KIND_TOP: u32 = 0;
pub(crate) const KIND_PAREN: u32 = 1;
pub(crate) const KIND_BRACKET: u32 = 2;
/// Bit 0 of `signals`: a colon in this token consumed a pending ternary `?`. Stmt flag `i` is bit `i + 1`.
pub(crate) const SIGNAL_TERNARY_COLON: u8 = 1;

const BUILTIN_KIND_NAMES: [&str; 3] = ["top", "paren", "bracket"];
const MAX_STMT_FLAGS: usize = 7;
const DEFAULT_SCAN_MAX: usize = 16;

/// `FrameRecord`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FrameRecord {
    /// `BRACKET_*`, or -1 for the implicit top frame.
    pub bracket: i32,
    pub kind: u32,
    pub enter_idx: i64,
    /// Index of the enclosing frame; -1 for the top frame.
    pub parent: i64,
}

/// `FrameTable`.
#[derive(Clone, Debug, Default)]
pub(crate) struct FrameTable {
    /// The frame on top after token `i` (a closer points at the frame it closed... after the pop).
    pub active_frame: Vec<u32>,
    /// `[paren, brace, bracket]` depth after token `i` (wrapping at 256, like the JS `Uint8Array`).
    pub depths: Vec<u8>,
    /// Empty unless `at_start` is configured.
    pub at_start: Vec<u8>,
    pub frames: Vec<FrameRecord>,
    pub kind_names: Vec<&'static str>,
    /// Empty unless `ternary` or `stmt_flags` is configured.
    pub signals: Vec<u8>,
    pub flag_names: Vec<&'static str>,
}

/// `AtStartSpec`.
#[derive(Clone, Default)]
pub(crate) struct AtStartSpec {
    pub transparent_types: Vec<&'static str>,
    pub transparent_texts_for_type: Vec<(&'static str, Vec<&'static str>)>,
    pub reset_chars: &'static str,
    pub rearm_after_close_kinds: Option<Vec<&'static str>>,
}

/// `BraceKindScanStep`.
#[derive(Clone, Default)]
pub(crate) struct ScanStep {
    pub ty: &'static str,
    pub texts: Option<Vec<&'static str>>,
    pub chars: Option<&'static str>,
}

/// `BraceKindScan.to`.
#[derive(Clone, Default)]
pub(crate) struct ScanTo {
    pub ty: &'static str,
    pub texts: Option<Vec<&'static str>>,
    pub last_char_in: Option<&'static str>,
    pub preceded_by_char_in: Option<&'static str>,
}

/// `BraceKindScan` (`max` defaults to 16).
#[derive(Clone, Default)]
pub(crate) struct BraceKindScan {
    pub over: Vec<ScanStep>,
    pub to: ScanTo,
    pub max: Option<usize>,
}

/// `BraceKindRule`.
#[derive(Clone, Default)]
pub(crate) struct BraceKindRule {
    pub prev_type: &'static str,
    pub prev_texts: Option<Vec<&'static str>>,
    pub prev_last_char_in: Option<&'static str>,
    pub in_kinds: Option<Vec<&'static str>>,
    pub scan_back: Option<BraceKindScan>,
    pub kind: &'static str,
}

/// `BraceKindSpec.angles`.
#[derive(Clone, Default)]
pub(crate) struct Angles {
    pub ty: &'static str,
    pub open: &'static str,
    pub closes: Vec<(&'static str, usize)>,
    pub reset_chars: &'static str,
}

/// `BraceKindSpec`.
#[derive(Clone, Default)]
pub(crate) struct BraceKindSpec {
    /// `(type, text, kind)`.
    pub body_markers: Vec<(&'static str, &'static str, &'static str)>,
    pub pending_in_angles_kind: Option<&'static str>,
    pub angles: Option<Angles>,
    pub marker_reset_chars: &'static str,
    pub prev_rules: Vec<BraceKindRule>,
    pub default_kind: &'static str,
    pub start_kind: Option<&'static str>,
}

/// `TernarySpec`.
#[derive(Clone)]
pub(crate) struct TernarySpec {
    pub qmark_type: &'static str,
    pub qmark_text: &'static str,
    pub colon_char: char,
}

/// `StmtFlagSpec`.
#[derive(Clone, Default)]
pub(crate) struct StmtFlagSpec {
    pub name: &'static str,
    pub arm: (&'static str, Vec<&'static str>),
    pub clear: Option<(&'static str, Vec<&'static str>)>,
    pub clear_chars: &'static str,
    pub clear_on_brace_close: bool,
}

/// `FrameSpec`. Brackets are `(open, close)`; `None` means the language does not track that pair.
#[derive(Clone)]
pub(crate) struct FrameSpec {
    pub punct_type: &'static str,
    pub paren: Option<(char, char)>,
    pub brace: Option<(char, char)>,
    pub bracket: Option<(char, char)>,
    pub at_start: Option<AtStartSpec>,
    pub brace_kinds: Option<BraceKindSpec>,
    pub ternary: Option<TernarySpec>,
    pub stmt_flags: Vec<StmtFlagSpec>,
}

impl FrameSpec {
    /// `punctuation` with `()`, `{}` and `[]`, nothing else configured.
    pub fn standard() -> FrameSpec {
        FrameSpec {
            punct_type: "punctuation",
            paren: Some(('(', ')')),
            brace: Some(('{', '}')),
            bracket: Some(('[', ']')),
            at_start: None,
            brace_kinds: None,
            ternary: None,
            stmt_flags: Vec::new(),
        }
    }
}

struct Scan {
    /// `(type, any, texts, chars)`, entries for one type merged.
    over: Vec<(Sym, bool, Vec<Vec<u16>>, Option<Vec<u16>>)>,
    to_ty: Sym,
    to_texts: Option<Vec<Vec<u16>>>,
    to_last: Option<Vec<u16>>,
    to_prev: Option<Vec<u16>>,
    max: usize,
}

struct PrevRule {
    ty: Sym,
    texts: Option<Vec<Vec<u16>>>,
    last_chars: Option<Vec<u16>>,
    in_kinds: Option<Vec<u32>>,
    scan: Option<Scan>,
    kind: u32,
}

struct Kinds {
    names: Vec<&'static str>,
    markers: Vec<(Sym, Vec<u16>, u32)>,
    pending_in_angles: Option<u32>,
    angle_ty: Option<Sym>,
    angle_open: Option<Vec<u16>>,
    angle_closes: Vec<(Vec<u16>, usize)>,
    angle_reset: Vec<u16>,
    marker_reset: Vec<u16>,
    prev_rules: Vec<PrevRule>,
    default_kind: u32,
    start_kind: u32,
}

struct StmtRule {
    ty: Sym,
    text: Vec<u16>,
    arm: u8,
    clear: u8,
}

struct Compiled {
    punct: Sym,
    paren: (Option<u16>, Option<u16>),
    brace: (Option<u16>, Option<u16>),
    bracket: (Option<u16>, Option<u16>),
    at_start: bool,
    reset_chars: Vec<u16>,
    transparent: Vec<Sym>,
    transparent_texts: Vec<(Sym, Vec<Vec<u16>>)>,
    rearm: Option<Vec<u32>>,
    kinds: Option<Kinds>,
    qmark: Option<(Sym, Vec<u16>)>,
    colon: Option<u16>,
    flag_names: Vec<&'static str>,
    stmt_rules: Vec<StmtRule>,
    stmt_clear_chars: Vec<(u16, u8)>,
    brace_close_clear: u8,
    signals: bool,
}

fn texts(t: &[&str]) -> Vec<Vec<u16>> {
    t.iter().map(|t| utf16(t)).collect()
}

fn compile_kinds(spec: &BraceKindSpec) -> Kinds {
    let mut names: Vec<&'static str> = BUILTIN_KIND_NAMES.to_vec();
    let mut intern = |n: &'static str| match names.iter().position(|x| *x == n) {
        Some(i) => i as u32,
        None => {
            names.push(n);
            (names.len() - 1) as u32
        }
    };
    let markers = spec
        .body_markers
        .iter()
        .map(|&(t, text, k)| (sym(t), utf16(text), intern(k)))
        .collect();
    let mut prev_rules: Vec<PrevRule> = spec
        .prev_rules
        .iter()
        .map(|r| PrevRule {
            ty: sym(r.prev_type),
            texts: r.prev_texts.as_deref().map(texts),
            last_chars: r.prev_last_char_in.map(utf16),
            in_kinds: None,
            scan: r.scan_back.as_ref().map(|s| {
                let mut over: Vec<(Sym, bool, Vec<Vec<u16>>, Option<Vec<u16>>)> = Vec::new();
                for step in &s.over {
                    let t = sym(step.ty);
                    let any = step.texts.is_none() && step.chars.is_none();
                    let tx = step.texts.as_deref().map(texts).unwrap_or_default();
                    let ch = step.chars.map(utf16);
                    match over.iter_mut().find(|o| o.0 == t) {
                        Some(o) => {
                            o.1 |= any;
                            o.2.extend(tx);
                            if let Some(ch) = ch {
                                o.3.get_or_insert_with(Vec::new).extend(ch);
                            }
                        }
                        None => over.push((t, any, tx, ch)),
                    }
                }
                Scan {
                    over,
                    to_ty: sym(s.to.ty),
                    to_texts: s.to.texts.as_deref().map(texts),
                    to_last: s.to.last_char_in.map(utf16),
                    to_prev: s.to.preceded_by_char_in.map(utf16),
                    max: s.max.unwrap_or(DEFAULT_SCAN_MAX),
                }
            }),
            kind: intern(r.kind),
        })
        .collect();
    let pending_in_angles = spec.pending_in_angles_kind.map(&mut intern);
    let default_kind = intern(spec.default_kind);
    let start_kind = intern(spec.start_kind.unwrap_or(spec.default_kind));
    for (rule, src) in prev_rules.iter_mut().zip(&spec.prev_rules) {
        rule.in_kinds = src.in_kinds.as_ref().map(|ks| {
            ks.iter()
                .filter_map(|k| names.iter().position(|n| n == k).map(|i| i as u32))
                .collect()
        });
    }
    Kinds {
        names,
        markers,
        pending_in_angles,
        angle_ty: spec.angles.as_ref().map(|a| sym(a.ty)),
        angle_open: spec.angles.as_ref().map(|a| utf16(a.open)),
        angle_closes: spec
            .angles
            .as_ref()
            .map(|a| a.closes.iter().map(|&(t, p)| (utf16(t), p)).collect())
            .unwrap_or_default(),
        angle_reset: spec.angles.as_ref().map(|a| utf16(a.reset_chars)).unwrap_or_default(),
        marker_reset: utf16(spec.marker_reset_chars),
        prev_rules,
        default_kind,
        start_kind,
    }
}

fn compile(spec: &FrameSpec) -> Compiled {
    let pair = |p: Option<(char, char)>| (p.map(|p| p.0 as u16), p.map(|p| p.1 as u16));
    let kinds = spec.brace_kinds.as_ref().map(compile_kinds);
    let at = spec.at_start.clone().unwrap_or_default();
    let rearm = match (&at.rearm_after_close_kinds, &kinds) {
        (Some(names), Some(k)) => Some(
            names
                .iter()
                .filter_map(|n| k.names.iter().position(|x| x == n).map(|i| i as u32))
                .collect(),
        ),
        _ => None,
    };
    let mut flag_names = Vec::new();
    let mut stmt_rules: Vec<StmtRule> = Vec::new();
    let mut stmt_clear_chars: Vec<(u16, u8)> = Vec::new();
    let mut brace_close_clear = 0u8;
    let mut rule = |t: &str, text: &str, arm: u8, clear: u8| {
        let (t, text) = (sym(t), utf16(text));
        match stmt_rules.iter_mut().find(|r| r.ty == t && r.text == text) {
            Some(r) => {
                r.arm |= arm;
                r.clear |= clear;
            }
            None => stmt_rules.push(StmtRule {
                ty: t,
                text,
                arm,
                clear,
            }),
        }
    };
    for (f, flag) in spec.stmt_flags.iter().take(MAX_STMT_FLAGS).enumerate() {
        let mask = 1u8 << f;
        flag_names.push(flag.name);
        for text in &flag.arm.1 {
            rule(flag.arm.0, text, mask, 0);
        }
        if let Some((t, clears)) = &flag.clear {
            for text in clears {
                rule(t, text, 0, mask);
            }
        }
        for c in flag.clear_chars.encode_utf16() {
            match stmt_clear_chars.iter_mut().find(|x| x.0 == c) {
                Some(x) => x.1 |= mask,
                None => stmt_clear_chars.push((c, mask)),
            }
        }
        if flag.clear_on_brace_close {
            brace_close_clear |= mask;
        }
    }
    Compiled {
        punct: sym(spec.punct_type),
        paren: pair(spec.paren),
        brace: pair(spec.brace),
        bracket: pair(spec.bracket),
        at_start: spec.at_start.is_some(),
        reset_chars: utf16(at.reset_chars),
        transparent: at.transparent_types.iter().map(|t| sym(t)).collect(),
        transparent_texts: at
            .transparent_texts_for_type
            .iter()
            .map(|(t, x)| (sym(t), texts(x)))
            .collect(),
        rearm,
        kinds,
        qmark: spec.ternary.as_ref().map(|t| (sym(t.qmark_type), utf16(t.qmark_text))),
        colon: spec.ternary.as_ref().map(|t| t.colon_char as u16),
        signals: spec.ternary.is_some() || !flag_names.is_empty(),
        flag_names,
        stmt_rules,
        stmt_clear_chars,
        brace_close_clear,
    }
}

struct Walk<'a> {
    input: &'a [u16],
    s: &'a Stream,
    comment: Sym,
    /// The JS only flags comments as trivia when some per-type table is built.
    trivia_on: bool,
}

impl Walk<'_> {
    fn trivia(&self, i: usize) -> bool {
        self.trivia_on && self.s.ty(i) == self.comment
    }
    fn prev_non_trivia(&self, from: isize) -> isize {
        let mut j = from;
        while j >= 0 && self.trivia(j as usize) {
            j -= 1;
        }
        j
    }
    fn is(&self, i: usize, t: &[u16]) -> bool {
        self.input[self.s.start(i)..self.s.end(i)] == *t
    }
    fn last(&self, i: usize) -> Option<u16> {
        self.s.end(i).checked_sub(1).map(|p| self.input[p])
    }

    fn lands(&self, scan: &Scan, j: usize) -> bool {
        if let Some(t) = &scan.to_texts
            && !t.iter().any(|t| self.is(j, t))
        {
            return false;
        }
        if let Some(l) = &scan.to_last
            && !self.last(j).is_some_and(|c| l.contains(&c))
        {
            return false;
        }
        if let Some(p) = &scan.to_prev {
            let (s, e) = (self.s.start(j), self.s.end(j));
            let code = if e >= s + 2 {
                self.input[e - 2]
            } else {
                let k = self.prev_non_trivia(j as isize - 1);
                if k < 0 {
                    return false;
                }
                match self.last(k as usize) {
                    Some(c) => c,
                    None => return false,
                }
            };
            if !p.contains(&code) {
                return false;
            }
        }
        true
    }

    fn scan_back(&self, scan: &Scan, from: isize) -> bool {
        let mut j = from;
        for _ in 0..scan.max {
            j = self.prev_non_trivia(j);
            if j < 0 {
                return false;
            }
            let ju = j as usize;
            let t = self.s.ty(ju);
            if t == scan.to_ty && self.lands(scan, ju) {
                return true;
            }
            let Some((_, any, texts, chars)) = scan.over.iter().find(|o| o.0 == t) else {
                return false;
            };
            if !any {
                let mut hit = texts.iter().any(|x| self.is(ju, x));
                if !hit && let Some(chars) = chars {
                    hit = self.input[self.s.start(ju)..self.s.end(ju)]
                        .iter()
                        .all(|c| chars.contains(c));
                }
                if !hit {
                    return false;
                }
            }
            j -= 1;
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn classify_by_prev(
        &self,
        k: &Kinds,
        prev: isize,
        frames: &[FrameRecord],
        parent: usize,
        punct: Sym,
        prev_char: Option<u16>,
    ) -> u32 {
        let in_ok = |r: &PrevRule| r.in_kinds.as_ref().is_none_or(|ks| ks.contains(&frames[parent].kind));
        if let Some(pc) = prev_char {
            for r in k.prev_rules.iter().filter(|r| r.ty == punct) {
                if let Some(t) = &r.texts {
                    if !t.iter().any(|t| t.len() == 1 && t[0] == pc) {
                        continue;
                    }
                } else if let Some(l) = &r.last_chars
                    && !l.contains(&pc)
                {
                    continue;
                }
                if !in_ok(r) {
                    continue;
                }
                if let Some(scan) = &r.scan
                    && !self.scan_back(scan, prev)
                {
                    continue;
                }
                return r.kind;
            }
            return k.default_kind;
        }
        if prev < 0 {
            return k.start_kind;
        }
        let p = prev as usize;
        let pt = self.s.ty(p);
        for r in k.prev_rules.iter().filter(|r| r.ty == pt) {
            if let Some(t) = &r.texts {
                if !t.iter().any(|t| self.is(p, t)) {
                    continue;
                }
            } else if let Some(l) = &r.last_chars
                && !self.last(p).is_some_and(|c| l.contains(&c))
            {
                continue;
            }
            if !in_ok(r) {
                continue;
            }
            if let Some(scan) = &r.scan
                && !self.scan_back(scan, prev - 1)
            {
                continue;
            }
            return r.kind;
        }
        k.default_kind
    }
}

/// `frame_track(spec)`: attaches a [`FrameTable`] to the stream; tokens are unchanged.
pub(crate) fn frame_track(spec: FrameSpec) -> Pass {
    let c = compile(&spec);
    Pass::apply(move |input, mut s| {
        let table = track(&c, input, &s);
        s.frames = Some(Arc::new(table));
        s
    })
}

fn track(c: &Compiled, input: &[u16], s: &Stream) -> FrameTable {
    let n = s.count();
    let w = Walk {
        input,
        s,
        comment: sym("comment"),
        trivia_on: c.at_start || c.kinds.is_some() || c.signals,
    };
    let punct = c.punct;
    let mut active_frame = vec![0u32; n];
    let mut depths = vec![0u8; n * 3];
    let mut at_start = if c.at_start { vec![0u8; n] } else { Vec::new() };
    let mut frames = vec![FrameRecord {
        bracket: -1,
        kind: KIND_TOP,
        enter_idx: -1,
        parent: -1,
    }];
    let mut stack: Vec<usize> = vec![0];
    let mut stack_at: Vec<u8> = vec![1];
    let (mut paren_d, mut brace_d, mut bracket_d, mut angle_d) = (0usize, 0usize, 0usize, 0usize);
    let mut pending: Option<u32> = None;
    let mut pending_depth: Option<usize> = None;
    let mut prev_sig: isize = -1;
    let is = |o: Option<u16>, ch: u16| o == Some(ch);

    for i in 0..n {
        let t = s.ty(i);
        let trivia = w.trivia(i);
        let mut transparent = false;
        if c.at_start {
            transparent = c.transparent.contains(&t);
            if !transparent && let Some((_, x)) = c.transparent_texts.iter().find(|x| x.0 == t) {
                transparent = x.iter().any(|x| w.is(i, x));
            }
            at_start[i] = *stack_at.last().unwrap();
        }
        if let Some(k) = &c.kinds {
            if let Some(m) = k.markers.iter().find(|m| m.0 == t && w.is(i, &m.1)) {
                pending = Some(m.2);
                pending_depth = Some(brace_d);
            }
            if k.angle_ty == Some(t) {
                if k.angle_open.as_ref().is_some_and(|o| w.is(i, o)) {
                    angle_d += 1;
                } else if let Some((_, pops)) = k.angle_closes.iter().find(|x| w.is(i, &x.0)) {
                    angle_d = angle_d.saturating_sub(*pops);
                }
            }
        }
        if t == punct {
            let (st, en) = (s.start(i), s.end(i));
            for p in st..en {
                let ch = input[p];
                let top = *stack.last().unwrap();
                if is(c.paren.0, ch) {
                    if c.at_start {
                        *stack_at.last_mut().unwrap() = 0;
                    }
                    frames.push(FrameRecord {
                        bracket: BRACKET_PAREN,
                        kind: KIND_PAREN,
                        enter_idx: i as i64,
                        parent: top as i64,
                    });
                    stack.push(frames.len() - 1);
                    stack_at.push(0);
                    paren_d += 1;
                } else if is(c.paren.1, ch) {
                    if stack.len() > 1 {
                        stack.pop();
                        stack_at.pop();
                    }
                    paren_d = paren_d.saturating_sub(1);
                    if c.at_start {
                        *stack_at.last_mut().unwrap() = 0;
                    }
                } else if is(c.brace.0, ch) {
                    if c.at_start {
                        *stack_at.last_mut().unwrap() = 0;
                    }
                    let mut kind = KIND_TOP;
                    if let Some(k) = &c.kinds {
                        if pending.is_some() && angle_d == 0 && paren_d == 0 && bracket_d == 0 {
                            kind = pending.take().unwrap();
                        } else if pending.is_some() && angle_d > 0 {
                            kind = k.pending_in_angles.unwrap_or(k.default_kind);
                        } else {
                            let prev_char = (p > st).then(|| input[p - 1]);
                            kind = w.classify_by_prev(k, prev_sig, &frames, top, punct, prev_char);
                        }
                    }
                    frames.push(FrameRecord {
                        bracket: BRACKET_BRACE,
                        kind,
                        enter_idx: i as i64,
                        parent: top as i64,
                    });
                    stack.push(frames.len() - 1);
                    stack_at.push(1);
                    brace_d += 1;
                } else if is(c.brace.1, ch) {
                    angle_d = 0;
                    let mut popped = false;
                    if stack.len() > 1 {
                        stack.pop();
                        stack_at.pop();
                        popped = true;
                    }
                    brace_d = brace_d.saturating_sub(1);
                    if c.at_start {
                        let parent = frames[*stack.last().unwrap()].kind;
                        let rearm = popped && c.rearm.as_ref().is_some_and(|r| r.contains(&parent));
                        *stack_at.last_mut().unwrap() = rearm as u8;
                    }
                } else if is(c.bracket.0, ch) {
                    if c.at_start {
                        *stack_at.last_mut().unwrap() = 0;
                    }
                    frames.push(FrameRecord {
                        bracket: BRACKET_BRACKET,
                        kind: KIND_BRACKET,
                        enter_idx: i as i64,
                        parent: top as i64,
                    });
                    stack.push(frames.len() - 1);
                    stack_at.push(0);
                    bracket_d += 1;
                } else if is(c.bracket.1, ch) {
                    if stack.len() > 1 {
                        stack.pop();
                        stack_at.pop();
                    }
                    bracket_d = bracket_d.saturating_sub(1);
                    if c.at_start {
                        *stack_at.last_mut().unwrap() = 0;
                    }
                } else {
                    if let Some(k) = &c.kinds {
                        if k.angle_reset.contains(&ch) {
                            angle_d = 0;
                        }
                        if pending.is_some() && Some(brace_d) == pending_depth && k.marker_reset.contains(&ch) {
                            pending = None;
                            pending_depth = None;
                        }
                    }
                    if c.at_start {
                        *stack_at.last_mut().unwrap() = c.reset_chars.contains(&ch) as u8;
                    }
                }
            }
        } else if c.at_start && !trivia && !transparent {
            *stack_at.last_mut().unwrap() = 0;
        }
        if !trivia {
            prev_sig = i as isize;
        }
        active_frame[i] = *stack.last().unwrap() as u32;
        depths[i * 3] = paren_d as u8;
        depths[i * 3 + 1] = brace_d as u8;
        depths[i * 3 + 2] = bracket_d as u8;
    }

    let signals = if c.signals { signals(c, &w) } else { Vec::new() };
    FrameTable {
        active_frame,
        depths,
        at_start,
        frames,
        kind_names: c
            .kinds
            .as_ref()
            .map_or_else(|| BUILTIN_KIND_NAMES.to_vec(), |k| k.names.clone()),
        signals,
        flag_names: c.flag_names.clone(),
    }
}

/// `compute_signals`: per-frame ternary counters and stmt flag masks over the same bracket structure.
fn signals(c: &Compiled, w: &Walk) -> Vec<u8> {
    let (input, s) = (w.input, w.s);
    let n = s.count();
    let mut out = Vec::with_capacity(n);
    let mut qmarks: Vec<u32> = vec![0];
    let mut flags: Vec<u8> = vec![0];
    let mut after_qmark = false;
    let is = |o: Option<u16>, ch: u16| o == Some(ch);
    for i in 0..n {
        let t = s.ty(i);
        let mut signal = 0u8;
        let mut qmark = false;
        if let Some((qt, qx)) = &c.qmark
            && *qt == t
            && w.is(i, qx)
        {
            *qmarks.last_mut().unwrap() += 1;
            qmark = true;
        }
        let first = input.get(s.start(i)).copied();
        if let Some(r) = c.stmt_rules.iter().find(|r| {
            r.ty == t
                && r.text.first().is_some_and(|&f| f < 128)
                && first == r.text.first().copied()
                && w.is(i, &r.text)
        }) {
            let top = flags.last_mut().unwrap();
            *top = (*top | r.arm) & !r.clear;
        }
        if t == c.punct {
            for (p, &ch) in input[s.start(i)..s.end(i)].iter().enumerate() {
                if is(c.paren.0, ch) || is(c.brace.0, ch) || is(c.bracket.0, ch) {
                    qmarks.push(0);
                    flags.push(0);
                } else if is(c.paren.1, ch) || is(c.bracket.1, ch) {
                    if qmarks.len() > 1 {
                        qmarks.pop();
                        flags.pop();
                    }
                } else if is(c.brace.1, ch) {
                    if qmarks.len() > 1 {
                        qmarks.pop();
                        flags.pop();
                        *flags.last_mut().unwrap() &= !c.brace_close_clear;
                    }
                } else if is(c.colon, ch) && *qmarks.last().unwrap() > 0 {
                    *qmarks.last_mut().unwrap() -= 1;
                    if !after_qmark || p != 0 {
                        signal |= SIGNAL_TERNARY_COLON;
                    }
                } else if let Some(&(_, mask)) = c.stmt_clear_chars.iter().find(|x| x.0 == ch) {
                    *flags.last_mut().unwrap() &= !mask;
                }
            }
        }
        out.push(signal | (flags.last().unwrap() << 1));
        if !w.trivia(i) {
            after_qmark = qmark;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::{run, utf16};
    use super::*;

    fn stream(toks: &[(&str, &str)]) -> (Vec<u16>, Stream) {
        let mut input = String::new();
        let mut s = Stream::default();
        for (t, text) in toks {
            let a = input.encode_utf16().count() as u32;
            input.push_str(text);
            let b = input.encode_utf16().count() as u32;
            let t = s.ensure(sym(t));
            s.tokens.extend([t, a, b]);
            input.push(' ');
        }
        (utf16(&input), s)
    }

    #[test]
    fn kinds_at_start_and_ternary() {
        let (u, s) = stream(&[
            ("keyword", "class"),
            ("identifier", "A"),
            ("punctuation", "{"),
            ("identifier", "x"),
            ("punctuation", ";"),
            ("identifier", "c"),
            ("operator", "?"),
            ("identifier", "a"),
            ("punctuation", ":"),
            ("identifier", "b"),
            ("punctuation", "}"),
        ]);
        let mut spec = FrameSpec::standard();
        spec.at_start = Some(AtStartSpec {
            reset_chars: ",;{",
            ..Default::default()
        });
        spec.brace_kinds = Some(BraceKindSpec {
            body_markers: vec![("keyword", "class", "class_body")],
            default_kind: "block",
            ..Default::default()
        });
        spec.ternary = Some(TernarySpec {
            qmark_type: "operator",
            qmark_text: "?",
            colon_char: ':',
        });
        let out = run(&u, s, &[frame_track(spec)]);
        let f = out.frames.unwrap();
        assert_eq!(
            f.kind_names[f.frames[f.active_frame[3] as usize].kind as usize],
            "class_body"
        );
        assert_eq!(f.at_start[3], 1);
        assert_eq!(f.at_start[5], 1);
        assert_eq!(f.at_start[7], 0);
        assert_eq!(f.signals[8] & SIGNAL_TERNARY_COLON, 1);
        assert_eq!(f.active_frame[10], 0);
        assert_eq!(&f.depths[30..33], &[0, 0, 0]);
    }
}
