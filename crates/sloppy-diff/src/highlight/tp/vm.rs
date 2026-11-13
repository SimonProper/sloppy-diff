//! owner: D3a-WP3 — 30 §6.6 tokenizer VM on UTF-16 code units (port of core 0.2.1 `tokenizer.ts`, no introspection)

use super::compile::{Compiled, NONE, is_ident};

/// The JS state stack is a `Uint16Array(256)`.
const STACK: usize = 256;
/// Stands in for the fallback rule in probe keys.
const FALLBACK_RULE: u16 = 255;

#[derive(Clone, Copy)]
struct Probe {
    pos: usize,
    state: u16,
    stack_ptr: usize,
    rule: u16,
}

struct Vm<'g> {
    g: &'g Compiled,
    len: usize,
    pos: usize,
    state: u16,
    stack: [u16; STACK],
    sp: usize,
    probe: Option<Probe>,
    failed: Vec<i32>,
}

/// `(pos << 16) | (state << 8) | rule` with JS int32 wrapping.
fn probe_key(pos: usize, state: u16, rule: u16) -> i32 {
    (pos as i32).wrapping_shl(16) | ((state as i32) << 8) | rule as i32
}

impl Vm<'_> {
    fn is_probe(&self, state: u16) -> bool {
        self.g.probe[state as usize]
    }

    fn push(&mut self, state: u16) -> Result<(), String> {
        // ponytail: JS silently drops writes past 256 and then pops `undefined`; nesting that deep fails instead
        if self.sp >= STACK {
            return Err("twinkleplop state stack overflow (256)".into());
        }
        self.stack[self.sp] = state;
        self.sp += 1;
        Ok(())
    }

    /// The state an op lands in: push/sideways → `transition`, pop → the parent.
    fn target(&self, transition: u16, stack_op: u16) -> u16 {
        if stack_op == 2 && transition == NONE {
            if self.sp > 0 {
                self.stack[self.sp - 1]
            } else {
                self.state
            }
        } else if transition != NONE {
            transition
        } else {
            self.state
        }
    }

    /// Applies a matched rule's stack op (the same in all three paths).
    fn apply(&mut self, transition: u16, stack_op: u16) -> Result<(), String> {
        if stack_op == 1 {
            self.push(self.state)?;
            self.state = transition;
        } else if stack_op == 2 {
            if transition != NONE {
                self.state = transition; // sideways
            } else if self.sp > 0 {
                self.sp -= 1;
                self.state = self.stack[self.sp];
            }
        } else if transition != NONE {
            self.state = transition;
        }
        Ok(())
    }

    fn enter_probe_fallback(&mut self, fallback: u16) -> Result<(), String> {
        let Some(p) = self.probe.take() else { return Ok(()) };
        self.pos = p.pos;
        self.sp = p.stack_ptr;
        self.push(p.state)?;
        self.state = fallback;
        Ok(())
    }

    fn rewind_to_probe_entry(&mut self) {
        let Some(p) = self.probe.take() else { return };
        self.failed.push(probe_key(p.pos, p.state, p.rule));
        self.pos = p.pos;
        self.state = p.state;
        self.sp = p.stack_ptr;
    }

    /// A probe still open at the end of input: fallback state, or rewind and mark it failed.
    fn settle_probe_at_end(&mut self) -> Result<bool, String> {
        if self.probe.is_none() || !self.is_probe(self.state) {
            return Ok(false);
        }
        self.resolve_probe()?;
        Ok(true)
    }

    fn resolve_probe(&mut self) -> Result<(), String> {
        match self.g.probe_fallbacks[self.state as usize] {
            Some(fb) => self.enter_probe_fallback(fb),
            None => {
                self.rewind_to_probe_entry();
                Ok(())
            }
        }
    }

    /// False when this probe already failed here.
    fn open_probe(&mut self, rule: u16) -> bool {
        if self.failed.contains(&probe_key(self.pos, self.state, rule)) {
            return false;
        }
        self.probe = Some(Probe {
            pos: self.pos,
            state: self.state,
            stack_ptr: self.sp,
            rule,
        });
        true
    }

    /// The probe resolved: rewind to where it opened and keep the resolved state.
    fn close_probe(&mut self, stack_op: u16) -> Result<(), String> {
        let Some(p) = self.probe.take() else { return Ok(()) };
        self.pos = p.pos;
        self.sp = p.stack_ptr;
        if stack_op == 1 {
            self.push(p.state)?;
        }
        Ok(())
    }
}

/// Output: flat `[type, start, end]` triples in UTF-16 units (`TokenizeResult.tokens`); types index `token_types`.
pub(crate) fn tokenize(input: &[u16], g: &Compiled) -> Result<Vec<u32>, String> {
    let len = input.len();
    let mut out: Vec<u32> = Vec::new();
    let mut vm = Vm {
        g,
        len,
        pos: 0,
        state: 0,
        stack: [0; STACK],
        sp: 0,
        probe: None,
        failed: Vec::new(),
    };
    let mut prev_advanced: Option<usize> = None;
    let mut last_type = NONE;
    let mut last_end: Option<usize> = None;

    // extends the previous token or starts a new one
    let emit = |out: &mut Vec<u32>,
                ty: u16,
                start: usize,
                end: usize,
                coalesce: bool,
                last_type: &mut u16,
                last_end: &mut Option<usize>| {
        if coalesce && ty == *last_type && Some(start) == *last_end {
            let n = out.len();
            out[n - 1] = end as u32;
        } else {
            out.extend([ty as u32, start as u32, end as u32]);
        }
        *last_type = ty;
        *last_end = Some(end);
    };

    while vm.pos < len {
        if prev_advanced.is_none_or(|p| vm.pos > p) {
            vm.failed.clear();
            prev_advanced = Some(vm.pos);
        }
        let ch = input[vm.pos];
        let start_pos = vm.pos;
        let sid = vm.state as usize;
        let in_probe = vm.is_probe(vm.state);

        if ch < 128 {
            let buckets = g.patterns[sid].as_ref();
            let mut matched_len = 0usize;
            let mut matched_rule = NONE;
            if let Some(bucket) = buckets.map(|b| &b[ch as usize]) {
                for pat in bucket {
                    let p_len = pat.codes.len();
                    if vm.pos + p_len > len || input[vm.pos + 1..vm.pos + p_len] != pat.codes[1..] {
                        continue;
                    }
                    if pat.boundary && vm.pos + p_len < len && is_ident(input[vm.pos + p_len]) {
                        continue;
                    }
                    if !vm.failed.is_empty() && vm.failed.contains(&probe_key(vm.pos, vm.state, pat.rule)) {
                        continue;
                    }
                    matched_len = p_len;
                    matched_rule = pat.rule;
                    break;
                }
            }

            let mut class = matched_rule;
            if class == NONE {
                class = g.char_maps[sid * 128 + ch as usize];
            }
            if class != NONE && matched_rule == NONE {
                if g.boundary_rules[sid * 256 + class as usize] && vm.pos + 1 < len && is_ident(input[vm.pos + 1]) {
                    class = NONE;
                }
                if class != NONE && !vm.failed.is_empty() && vm.failed.contains(&probe_key(vm.pos, vm.state, class)) {
                    class = NONE;
                }
            }

            if class == NONE {
                vm.pos += 1;
                if in_probe && vm.probe.is_some() && vm.pos >= len {
                    vm.resolve_probe()?;
                }
                continue;
            }

            let flag = sid * 256 + class as usize;
            let t = flag * 3;
            let (transition, ty, stack_op) = (g.transitions[t], g.transitions[t + 1], g.transitions[t + 2]);

            // run fast path: a self-looping rule consumes its whole run of chars
            if transition == NONE
                && stack_op == 0
                && ty != NONE
                && matched_len == 0
                && !in_probe
                && vm.failed.is_empty()
                && !g.seal_flags[flag]
                && !g.boundary_rules[flag]
            {
                if !(ty == last_type && Some(vm.pos) == last_end) {
                    out.extend([ty as u32, vm.pos as u32, 0]);
                }
                vm.pos += 1;
                while vm.pos < len {
                    let next = input[vm.pos];
                    if next > 127
                        || g.char_maps[sid * 128 + next as usize] != class
                        || buckets.is_some_and(|b| !b[next as usize].is_empty())
                    {
                        break;
                    }
                    vm.pos += 1;
                }
                let n = out.len();
                out[n - 1] = vm.pos as u32;
                last_type = ty;
                last_end = Some(vm.pos);
                continue;
            }

            let target = vm.target(transition, stack_op);
            let target_probe = vm.is_probe(target);
            if !in_probe && target_probe {
                vm.probe = Some(Probe {
                    pos: vm.pos,
                    state: vm.state,
                    stack_ptr: vm.sp,
                    rule: class,
                });
            }

            if !in_probe && ty != NONE {
                let end = vm.pos + matched_len.max(1);
                let coalesce = matched_len == 0 && !g.seal_flags[flag];
                emit(&mut out, ty, vm.pos, end, coalesce, &mut last_type, &mut last_end);
                vm.pos = end;
            } else if stack_op != 2 {
                vm.pos += matched_len.max(1);
            } else if transition != NONE && matched_len > 0 {
                vm.pos += matched_len;
            }

            vm.apply(transition, stack_op)?;
            if in_probe && !target_probe && vm.probe.is_some() {
                vm.close_probe(stack_op)?;
            }
            if vm.pos >= len && vm.settle_probe_at_end()? {
                continue;
            }
        } else {
            // non-ASCII: a specific range rule, else the state's `any` rule
            let specific = g.non_ascii_ranges[sid]
                .iter()
                .find(|[s, e, _]| (*s..=*e).contains(&(ch as u32)))
                .map(|r| r[2] as u16);
            let (transition, ty, stack_op, rule, seal) = match specific {
                Some(rule) => {
                    let flag = sid * 256 + rule as usize;
                    let t = flag * 3;
                    (
                        g.transitions[t],
                        g.transitions[t + 1],
                        g.transitions[t + 2],
                        rule,
                        g.seal_flags[flag],
                    )
                }
                None => {
                    let f = sid * 3;
                    let ft = &g.fallback_transitions;
                    (ft[f], ft[f + 1], ft[f + 2], FALLBACK_RULE, g.fallback_seal_flags[sid])
                }
            };

            let target = vm.target(transition, stack_op);
            let target_probe = vm.is_probe(target);
            if !in_probe && target_probe && !vm.open_probe(rule) {
                vm.pos += 1;
                continue;
            }

            if !in_probe && ty != NONE {
                let end = vm.pos + 1;
                emit(&mut out, ty, start_pos, end, !seal, &mut last_type, &mut last_end);
                vm.pos = end;
            } else if stack_op != 2 {
                vm.pos += 1;
            }

            vm.apply(transition, stack_op)?;
            if in_probe && !target_probe && vm.probe.is_some() {
                vm.close_probe(stack_op)?;
            }
            if vm.pos >= len && vm.settle_probe_at_end()? {
                continue;
            }
        }
    }
    Ok(out)
}
