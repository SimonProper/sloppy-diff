use super::*;

// ---------------------------------------------------------------------------------------------------------
// type_span (OP_TYPE_SPAN)
// ---------------------------------------------------------------------------------------------------------

/// How many angle groups a `>` run closes (`>`, `>>`, `>>>`); anything else closes none.
pub(super) fn angle_pops(t: &[u16]) -> i32 {
    if (1..=3).contains(&t.len()) && t.iter().all(|&c| c == GT) {
        t.len() as i32
    } else {
        0
    }
}

pub(super) struct SpanIds {
    ident: Sym,
    punct: Sym,
    keyword: Sym,
    operator: Sym,
    ty: Sym,
}

impl Matcher<'_> {
    pub(super) fn span_ids(&self) -> SpanIds {
        SpanIds {
            ident: common().identifier,
            punct: common().punctuation,
            keyword: common().keyword,
            operator: common().operator,
            ty: common().ty,
        }
    }

    pub(super) fn in_set(&self, i: usize, set: &[&str]) -> bool {
        set.iter().any(|t| self.is(i, t))
    }

    pub(super) fn generic_call(&self, ids: &SpanIds, idx: usize) -> bool {
        let mut depth = 1;
        for j in idx + 1..self.count {
            let t = self.s.ty(j);
            if self.trivia.contains(&t) {
                continue;
            }
            if t == ids.operator {
                if self.units(j) == [LT] {
                    depth += 1;
                } else {
                    let pops = angle_pops(self.units(j));
                    if pops > 0 {
                        depth -= pops;
                        if depth <= 0 {
                            return self
                                .next_non_trivia(j + 1)
                                .is_some_and(|a| self.s.ty(a) == ids.punct && self.first_unit(a) == Some(PAREN_OPEN));
                        }
                    }
                }
            } else if t == ids.punct && self.units(j).iter().any(|&c| c == SEMI || c == BRACE_CLOSE) {
                return false;
            }
        }
        false
    }

    pub(super) fn verify_angle(&self, ids: &SpanIds, idx: usize) -> bool {
        let (mut depth, mut brace) = (1, 0);
        let mut matched = None;
        for j in idx..self.count {
            let t = self.s.ty(j);
            if self.trivia.contains(&t) {
                continue;
            }
            if t == ids.operator {
                if self.units(j) == [LT] {
                    depth += 1;
                } else if brace == 0 {
                    let pops = angle_pops(self.units(j));
                    if pops > 0 {
                        depth -= pops;
                        if depth <= 0 {
                            matched = Some(j);
                            break;
                        }
                    }
                }
            } else if t == ids.punct {
                for &c in self.units(j) {
                    if c == BRACE_OPEN {
                        brace += 1;
                    } else if c == BRACE_CLOSE {
                        if brace == 0 {
                            return false;
                        }
                        brace -= 1;
                    } else if c == SEMI && brace == 0 {
                        return false;
                    }
                }
            }
        }
        let Some(m) = matched else { return false };
        let Some(after) = self.next_non_trivia(m + 1) else {
            return true;
        };
        let at = self.s.ty(after);
        let t = self.units(after);
        if at == ids.punct {
            return matches!(
                t.first(),
                Some(
                    &PAREN_OPEN
                        | &PAREN_CLOSE
                        | &BRACE_OPEN
                        | &BRACE_CLOSE
                        | &BRACKET_OPEN
                        | &BRACKET_CLOSE
                        | &COMMA
                        | &SEMI
                        | &DOT
                        | &COLON
                )
            );
        }
        if at == ids.operator {
            return match t {
                [c] => matches!(*c, EQ | PIPE | AMP | GT | QMARK | BANG),
                [a, b] => (*a == EQ && *b == GT) || (*a == QMARK && *b == COLON),
                _ => false,
            };
        }
        if at == ids.keyword {
            return self.is(after, "extends") || self.is(after, "implements");
        }
        false
    }

    pub(super) fn prev_is_closer(&self, ts: &TypeSpan, ids: &SpanIds, idx: usize) -> bool {
        let Some(prev) = self.prev_non_trivia(idx as isize - 1) else {
            return false;
        };
        let pt = self.s.ty(prev);
        if pt == ids.punct {
            return matches!(self.last_unit(prev), Some(BRACKET_CLOSE | PAREN_CLOSE));
        }
        if pt == ids.ident || pt == ids.ty {
            return true;
        }
        if pt == ids.operator && self.units(prev) == [GT] {
            return true;
        }
        if pt == ids.keyword && !ts.type_terminal_keywords.is_empty() {
            return self.in_set(prev, &ts.type_terminal_keywords);
        }
        false
    }

    pub(super) fn at_element_start(&self, ids: &SpanIds, idx: usize) -> bool {
        let Some(prev) = self.prev_non_trivia(idx as isize - 1) else {
            return false;
        };
        let pt = self.s.ty(prev);
        if pt == ids.punct {
            let t = self.units(prev);
            let last = t.last().copied();
            if last == Some(BRACKET_OPEN) || last == Some(COMMA) {
                return true;
            }
            return t.len() >= 3 && t[t.len() - 3..] == [DOT, DOT, DOT];
        }
        pt == ids.operator && self.is(prev, "...")
    }

    /// `run_type_span`: the first unconsumed token; `None` only when `verify_generic_args` rejects.
    pub(super) fn type_span(&mut self, ts: &TypeSpan, idx: usize) -> Option<usize> {
        let ids = self.span_ids();
        if ts.verify_generic_args && !self.verify_angle(&ids, idx) {
            return None;
        }
        let (mut paren, mut brace, mut bracket, mut angle) = (0i32, 0i32, 0i32, 0i32);
        let mut i = idx;
        while i < self.count {
            let t = self.s.ty(i);
            if self.trivia.contains(&t) {
                i += 1;
                continue;
            }
            if t == ids.punct {
                for &c in self.units(i) {
                    match c {
                        PAREN_OPEN => paren += 1,
                        PAREN_CLOSE => {
                            paren -= 1;
                            if paren < 0 {
                                return Some(i);
                            }
                        }
                        BRACE_OPEN => {
                            if ts.brace_exit_on_closer && brace == 0 && paren == 0 && self.prev_is_closer(ts, &ids, i) {
                                return Some(i);
                            }
                            brace += 1;
                        }
                        BRACE_CLOSE => {
                            brace -= 1;
                            if brace < 0 {
                                return Some(i);
                            }
                        }
                        BRACKET_OPEN => bracket += 1,
                        BRACKET_CLOSE => {
                            bracket -= 1;
                            if bracket < 0 {
                                return Some(i);
                            }
                        }
                        SEMI if paren == 0 && brace == 0 && bracket == 0 && angle == 0 => return Some(i),
                        _ => {}
                    }
                }
                if ts.exit_on_comma
                    && paren == 0
                    && brace == 0
                    && bracket == 0
                    && angle == 0
                    && self.units(i).contains(&COMMA)
                {
                    return Some(i);
                }
                i += 1;
                continue;
            }
            if t == ids.operator {
                let u = self.units(i);
                if u == [LT] {
                    angle += 1;
                    i += 1;
                    continue;
                }
                let pops = angle_pops(u);
                if pops > 0 {
                    if angle >= pops {
                        angle -= pops;
                        i += 1;
                        continue;
                    }
                    angle = 0;
                    if ts.enter_angle {
                        return Some(i);
                    }
                }
                if paren == 0 && brace == 0 && bracket == 0 && angle == 0 {
                    if u == [EQ] {
                        if ts.exit_on_eq {
                            return Some(i);
                        }
                        i += 1;
                        continue;
                    }
                    if u == [EQ, GT] {
                        if self
                            .prev_non_trivia(i as isize - 1)
                            .is_some_and(|p| self.last_unit(p) == Some(PAREN_CLOSE))
                        {
                            i += 1;
                            continue;
                        }
                        return Some(i);
                    }
                    if u == [QMARK] {
                        if ts.exit_on_qmark {
                            return Some(i);
                        }
                        i += 1;
                        continue;
                    }
                    if self.in_set(i, &ts.value_op_terminators) {
                        return Some(i);
                    }
                }
                i += 1;
                continue;
            }
            if t == ids.keyword {
                if paren == 0
                    && brace == 0
                    && bracket == 0
                    && angle == 0
                    && self.in_set(i, &ts.stmt_keyword_terminators)
                {
                    return Some(i);
                }
                i += 1;
                continue;
            }
            if t == ids.ident {
                let mut skip = false;
                let in_member = paren > 0 || brace > 0;
                if (in_member || (bracket > 0 && self.at_element_start(&ids, i)))
                    && let Some(nxt) = self.next_non_trivia(i + 1)
                {
                    let nt = self.s.ty(nxt);
                    let n = self.units(nxt);
                    if nt == ids.punct {
                        if n == [COLON] || (in_member && n.first() == Some(&PAREN_OPEN)) {
                            skip = true;
                        }
                    } else if nt == ids.operator {
                        if n == [QMARK, COLON] {
                            skip = true;
                        } else if n == [QMARK] {
                            skip = self
                                .next_non_trivia(nxt + 1)
                                .is_some_and(|a| self.s.ty(a) == ids.punct && self.first_unit(a) == Some(COLON));
                        } else if in_member && n == [LT] {
                            skip = self.generic_call(&ids, nxt);
                        }
                    }
                }
                if !skip {
                    self.caps.push((ts.into, i, i + 1));
                }
            }
            i += 1;
        }
        Some(self.count)
    }
}
