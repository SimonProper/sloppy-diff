use super::*;

// ---------------------------------------------------------------------------------------------------------
// params (OP_PARAMS)
// ---------------------------------------------------------------------------------------------------------

pub(super) struct ParamIds {
    ident: Sym,
    function: Sym,
    punct: Sym,
    operator: Sym,
}

pub(super) fn param_ids() -> ParamIds {
    ParamIds {
        ident: common().identifier,
        function: common().function,
        punct: common().punctuation,
        operator: common().operator,
    }
}

impl Matcher<'_> {
    pub(super) fn transparent(&self, ps: &Params, kt: Sym) -> Option<Vec<&'static str>> {
        let texts: Vec<&'static str> = ps
            .transparent_texts_for_type
            .iter()
            .filter(|(t, texts)| !texts.is_empty() && sym(t) == kt && self.vocab.contains(&kt))
            .flat_map(|(_, texts)| texts.iter().copied())
            .collect();
        (!texts.is_empty()).then_some(texts)
    }

    pub(super) fn name_follows(&self, ps: &Params, ids: &ParamIds, from: usize) -> bool {
        for k in from..self.count {
            let kt = self.s.ty(k);
            if self.trivia.contains(&kt) {
                continue;
            }
            if kt == ids.ident {
                return true;
            }
            match self.transparent(ps, kt) {
                Some(texts) if texts.iter().any(|t| self.is(k, t)) => {}
                _ => return false,
            }
        }
        false
    }

    /// `run_params`.
    pub(super) fn params(&mut self, ps: &Params, idx: usize) -> Option<usize> {
        let ids = param_ids();
        let (open_idx, open_off) = if ps.find_open == FindOpen::Arrow {
            if ps.skip_in_type_position && self.frames.is_none() {
                return None;
            }
            self.find_arrow(ps, &ids, idx as isize - 1)?
        } else {
            let idx = if ps.skip_generics {
                self.skip_generics(&ids, idx)
            } else {
                idx
            };
            if ps.find_open == FindOpen::Scan {
                self.find_scan(ps, &ids, idx)?
            } else {
                self.find_starts_with(&ids, idx)?
            }
        };
        Some(match ps.strategy {
            Strategy::CarryPending => self.walk_carry_pending(ps, &ids, open_idx, open_off),
            Strategy::FirstIdent => self.walk_first_ident(ps, &ids, open_idx, open_off),
        })
    }

    pub(super) fn find_starts_with(&self, ids: &ParamIds, idx: usize) -> Option<(usize, usize)> {
        let idx = self.next_non_trivia(idx)?;
        (self.s.ty(idx) == ids.punct && self.first_unit(idx) == Some(PAREN_OPEN)).then_some((idx, 0))
    }

    pub(super) fn find_scan(&self, ps: &Params, ids: &ParamIds, idx: usize) -> Option<(usize, usize)> {
        let idx = self.next_non_trivia(idx)?;
        if self.s.ty(idx) != ids.punct {
            return None;
        }
        let (mut bracket, mut brace) = (0, 0);
        for k in idx..self.count.min(idx + ps.scan_max_tokens) {
            if self.trivia(k) || self.s.ty(k) != ids.punct {
                continue;
            }
            for (off, &c) in self.units(k).iter().enumerate() {
                match c {
                    BRACKET_OPEN => bracket += 1,
                    BRACKET_CLOSE => {
                        if bracket == 0 {
                            return None;
                        }
                        bracket -= 1;
                    }
                    BRACE_OPEN => brace += 1,
                    BRACE_CLOSE => {
                        if brace == 0 {
                            return None;
                        }
                        brace -= 1;
                    }
                    PAREN_OPEN if bracket == 0 && brace == 0 => return Some((k, off)),
                    PAREN_CLOSE if bracket == 0 && brace == 0 => return None,
                    _ => {}
                }
            }
        }
        None
    }

    pub(super) fn find_matching_close(
        &self,
        ids: &ParamIds,
        open_idx: usize,
        open_off: usize,
    ) -> Option<(usize, usize)> {
        let mut depth = 1;
        let own = self.units(open_idx);
        for (off, &c) in own.iter().enumerate().skip(open_off + 1) {
            if is_open(c) {
                depth += 1;
            } else if is_close(c) {
                depth -= 1;
                if depth == 0 {
                    return Some((open_idx, off));
                }
            }
        }
        for k in open_idx + 1..self.count {
            if self.s.ty(k) != ids.punct {
                continue;
            }
            for (off, &c) in self.units(k).iter().enumerate() {
                if is_open(c) {
                    depth += 1;
                } else if is_close(c) {
                    depth -= 1;
                    if depth == 0 {
                        return Some((k, off));
                    }
                }
            }
        }
        None
    }

    pub(super) fn is_arrow_op(&self, ids: &ParamIds, k: usize) -> bool {
        self.s.ty(k) == ids.operator && self.units(k) == [EQ, GT]
    }

    pub(super) fn detect_arrow(&self, ps: &Params, ids: &ParamIds, open_idx: usize, open_off: usize) -> bool {
        let Some((close_idx, close_off)) = self.find_matching_close(ids, open_idx, open_off) else {
            return false;
        };
        if close_off + 1 < self.units(close_idx).len() {
            return false;
        }
        let Some(j) = self.next_non_trivia(close_idx + 1) else {
            return false;
        };
        if ps.skip_ts_return_type && self.s.ty(j) == ids.punct && self.units(j) == [COLON] {
            let mut td = 0;
            for m in j + 1..self.count {
                let mt = self.s.ty(m);
                if self.trivia.contains(&mt) {
                    continue;
                }
                if mt == ids.punct {
                    for &c in self.units(m) {
                        if is_open(c) {
                            td += 1;
                        } else if is_close(c) {
                            if td == 0 {
                                return false;
                            }
                            td -= 1;
                        } else if (c == COMMA || c == SEMI) && td == 0 {
                            return false;
                        }
                    }
                } else if td == 0 && self.is_arrow_op(ids, m) {
                    return true;
                }
            }
            return false;
        }
        self.is_arrow_op(ids, j)
    }

    pub(super) fn qmark_before(&self, ids: &ParamIds, idx: usize) -> bool {
        self.prev_non_trivia(idx as isize - 1)
            .is_some_and(|b| self.s.ty(b) == ids.operator && self.units(b) == [QMARK])
    }

    pub(super) fn find_arrow(&self, ps: &Params, ids: &ParamIds, anchor: isize) -> Option<(usize, usize)> {
        if anchor < 0 {
            return None;
        }
        let anchor = anchor as usize;
        if self.s.ty(anchor) != ids.punct {
            return None;
        }
        for off in 0..self.units(anchor).len() {
            if self.units(anchor)[off] != PAREN_OPEN {
                continue;
            }
            if ps.skip_in_type_position
                && off == 0
                && let Some(f) = self.frames
                && let Some(prev) = self.prev_non_trivia(anchor as isize - 1)
                && self.s.ty(prev) == ids.punct
                && self.last_unit(prev) == Some(COLON)
            {
                let object_kind = f.kind_names.iter().position(|n| *n == "object");
                let enclosing = &f.frames[if anchor > 0 {
                    f.active_frame[anchor - 1] as usize
                } else {
                    0
                }];
                let in_object = enclosing.bracket == BRACKET_BRACE && Some(enclosing.kind as usize) == object_kind;
                let mut ternary = f.signals.get(prev).is_some_and(|s| s & SIGNAL_TERNARY_COLON != 0);
                if ternary && self.qmark_before(ids, prev) {
                    ternary = false;
                }
                if !in_object && !ternary {
                    continue;
                }
            }
            if self.detect_arrow(ps, ids, anchor, off) {
                return Some((anchor, off));
            }
        }
        None
    }

    pub(super) fn skip_generics(&self, ids: &ParamIds, idx: usize) -> usize {
        let idx = self.skip(idx);
        if idx >= self.count || self.s.ty(idx) != ids.operator || self.units(idx) != [LT] {
            return idx;
        }
        let mut d = 1i32;
        let mut m = idx + 1;
        while m < self.count && d > 0 {
            if !self.trivia(m) && self.s.ty(m) == ids.operator {
                let t = self.units(m);
                if t == [LT] {
                    d += 1;
                } else if (1..=3).contains(&t.len()) && t[0] == GT {
                    let mut pops = 1;
                    if t.len() >= 2 && t[1] == GT {
                        pops = 2;
                    }
                    if t.len() == 3 && t[2] == GT {
                        pops = 3;
                    }
                    if pops == t.len() {
                        d = (d - pops as i32).max(0);
                    }
                }
            }
            m += 1;
        }
        m
    }

    pub(super) fn walk_first_ident(&mut self, ps: &Params, ids: &ParamIds, open_idx: usize, open_off: usize) -> usize {
        let mut depth = 1;
        let mut expect = true;
        let mut saw_default = false;
        let sep = ps.separator as u16;
        for &c in &self.units(open_idx)[open_off + 1..] {
            if is_open(c) {
                depth += 1;
            } else if is_close(c) {
                depth -= 1;
                if depth == 0 {
                    return open_idx + 1;
                }
            } else if c == sep && depth == 1 {
                expect = true;
                saw_default = false;
            }
        }
        let mut k = open_idx + 1;
        while k < self.count && depth > 0 {
            let kt = self.s.ty(k);
            if self.trivia.contains(&kt) {
                k += 1;
                continue;
            }
            if kt == ids.punct {
                for &c in self.units(k) {
                    if is_open(c) {
                        depth += 1;
                    } else if is_close(c) {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    } else if c == sep && depth == 1 {
                        expect = true;
                        saw_default = false;
                    }
                }
                k += 1;
                continue;
            }
            if depth == 1 && expect && !saw_default {
                if kt == ids.ident {
                    self.caps.push((ps.into, k, k + 1));
                    expect = false;
                    k += 1;
                    continue;
                }
                let transparent = self.transparent(ps, kt);
                let check_default = kt == ids.operator && ps.default_introducer.is_some();
                if transparent.is_some() || check_default {
                    if check_default && self.is(k, ps.default_introducer.unwrap()) {
                        expect = false;
                        saw_default = true;
                        k += 1;
                        continue;
                    }
                    if let Some(texts) = transparent
                        && texts.iter().any(|t| self.is(k, t))
                        && self.name_follows(ps, ids, k + 1)
                    {
                        k += 1;
                        continue;
                    }
                }
                expect = false;
            }
            k += 1;
        }
        k
    }

    pub(super) fn chunk_has_type(&self, ids: &ParamIds, chunk: &[usize]) -> bool {
        if chunk.len() < 2 {
            return false;
        }
        let second = chunk[1];
        if self.s.ty(second) == ids.punct {
            match self.first_unit(second) {
                Some(DOT) => return false,
                Some(BRACKET_OPEN) => return self.square_has_trailing_type(ids, chunk, 1),
                _ => {}
            }
        }
        true
    }

    pub(super) fn square_has_trailing_type(&self, ids: &ParamIds, chunk: &[usize], start: usize) -> bool {
        let (mut depth, mut seen_open) = (0, false);
        for (pos, &idx) in chunk.iter().enumerate().skip(start) {
            if self.s.ty(idx) != ids.punct {
                continue;
            }
            let t = self.units(idx);
            for (off, &c) in t.iter().enumerate() {
                if c == BRACKET_OPEN {
                    depth += 1;
                    seen_open = true;
                } else if c == BRACKET_CLOSE && depth > 0 {
                    depth -= 1;
                    if seen_open && depth == 0 {
                        if t[off + 1..].iter().any(|&r| r != PAREN_CLOSE && r != COMMA) {
                            return true;
                        }
                        return pos < chunk.len() - 1;
                    }
                }
            }
        }
        true
    }

    pub(super) fn walk_carry_pending(
        &mut self,
        ps: &Params,
        ids: &ParamIds,
        open_idx: usize,
        open_off: usize,
    ) -> usize {
        let (mut paren, mut bracket, mut brace) = (1i32, 0i32, 0i32);
        let mut chunks: Vec<Vec<usize>> = Vec::new();
        let mut current = Vec::new();
        let mut k = open_idx;
        let mut offset = open_off + 1;
        let sep = ps.separator as u16;
        while k < self.count && paren > 0 {
            if self.trivia(k) {
                k += 1;
                offset = 0;
                continue;
            }
            if self.s.ty(k) != ids.punct {
                current.push(k);
                k += 1;
                offset = 0;
                continue;
            }
            let mut include = false;
            for &c in &self.units(k)[offset.min(self.units(k).len())..] {
                if c == sep && paren == 1 && bracket == 0 && brace == 0 {
                    if include {
                        current.push(k);
                    }
                    chunks.push(std::mem::take(&mut current));
                    include = false;
                    continue;
                }
                match c {
                    PAREN_OPEN => paren += 1,
                    PAREN_CLOSE => {
                        paren -= 1;
                        if paren == 0 {
                            break;
                        }
                    }
                    BRACKET_OPEN => bracket += 1,
                    BRACKET_CLOSE => bracket = (bracket - 1).max(0),
                    BRACE_OPEN => brace += 1,
                    BRACE_CLOSE => brace = (brace - 1).max(0),
                    _ => {}
                }
                include = true;
            }
            if include {
                current.push(k);
            }
            k += 1;
            offset = 0;
        }
        if !current.is_empty() {
            chunks.push(current);
        }
        let mut pending: Vec<usize> = Vec::new();
        for chunk in &chunks {
            let Some(&first) = chunk.first() else { continue };
            let ft = self.s.ty(first);
            if ft != ids.ident && !(self.vocab.contains(&ids.function) && ft == ids.function) {
                pending.clear();
                continue;
            }
            if self.chunk_has_type(ids, chunk) {
                for &p in &pending {
                    self.caps.push((ps.into, p, p + 1));
                }
                self.caps.push((ps.into, first, first + 1));
                pending.clear();
                continue;
            }
            if chunk.len() == 1 {
                pending.push(first);
            } else {
                pending.clear();
            }
        }
        k
    }
}
