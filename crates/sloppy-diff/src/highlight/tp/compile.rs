//! owner: D3a-WP3 — 30 §6.6 grammar compiler + verify (port of core 0.2.1 `compiler.ts`, `verify.ts`)

use std::collections::HashMap;

use super::grammar::{Grammar, OneOrMany, Rule, State};

/// "No rule / no state / no token" in every u16 table, as in the JS.
pub(crate) const NONE: u16 = 65535;
/// Rules per state the tables have room for.
pub(crate) const MAX_RULES: usize = 256;

/// A multi-char `match` string, bucketed by its first unit.
#[derive(Debug, Clone)]
pub(crate) struct Pattern {
    pub codes: Vec<u16>,
    pub rule: u16,
    pub boundary: bool,
}

/// `CompiledGrammar`. Tables are indexed exactly like the JS typed arrays.
#[derive(Debug, Clone)]
pub(crate) struct Compiled {
    pub state_names: Vec<String>,
    pub token_types: Vec<String>,
    /// `[(state << 8) + rule] * 3` → next state, token type, stack op (0 none, 1 push, 2 exit / sideways)
    pub transitions: Vec<u16>,
    /// `state * 128 + ascii` → rule
    pub char_maps: Vec<u16>,
    /// per state: 128 buckets of multi-char patterns, longest first; `None` when the state has none
    pub patterns: Vec<Option<Vec<Vec<Pattern>>>>,
    /// `state * 3` → the `any` rule's next state, token type, stack op
    pub fallback_transitions: Vec<u16>,
    /// per state: `[start, end, rule]` over code units >= 128
    pub non_ascii_ranges: Vec<Vec<[u32; 3]>>,
    pub probe: Vec<bool>,
    pub probe_fallbacks: Vec<Option<u16>>,
    /// `state * 256 + rule` → single-char match that needs a word boundary after it
    pub boundary_rules: Vec<bool>,
    /// `state * 256 + rule` → emission seals (never coalesces backward)
    pub seal_flags: Vec<bool>,
    pub fallback_seal_flags: Vec<bool>,
}

/// `preprocess_grammar`: each `match_within` becomes a push into a generated content state (plus an escape state).
fn preprocess(grammar: &Grammar) -> Vec<(String, State)> {
    let mut states = Vec::with_capacity(grammar.states.len());
    let mut generated = Vec::new();
    let mut counter = 0;
    for (name, state) in &grammar.states {
        let mut rules = Vec::with_capacity(state.rules.len());
        for rule in &state.rules {
            let Some(within) = &rule.match_within else {
                rules.push(rule.clone());
                continue;
            };
            let content = format!("__match_within_{name}_{counter}");
            counter += 1;
            rules.push(Rule {
                matches: Some(OneOrMany::One(within.start.clone())),
                token: rule.token.clone(),
                state: Some(content.clone()),
                ..Rule::default()
            });
            let mut content_rules = Vec::new();
            // JS tests `escape` for truthiness, so "" adds neither the rule nor the escape state
            if let Some(escape) = within.escape.as_ref().filter(|e| !e.is_empty()) {
                let escape_state = format!("{content}_escape");
                content_rules.push(Rule {
                    matches: Some(OneOrMany::One(escape.clone())),
                    token: rule.token.clone(),
                    state: Some(escape_state.clone()),
                    ..Rule::default()
                });
                let consume = Rule {
                    range: Some(OneOrMany::One([0.into(), 127.into()])),
                    token: rule.token.clone(),
                    exit: true,
                    ..Rule::default()
                };
                generated.push((
                    escape_state,
                    State {
                        rules: vec![consume],
                        ..State::default()
                    },
                ));
            }
            content_rules.push(Rule {
                matches: (!within.end.is_empty()).then(|| OneOrMany::One(within.end.clone())),
                token: rule.token.clone(),
                exit: true,
                ..Rule::default()
            });
            // multiline: false keeps strings on one line (no \n)
            let range = if within.multiline == Some(false) {
                OneOrMany::Many(vec![[0.into(), 9.into()], [11.into(), 127.into()]])
            } else {
                OneOrMany::One([0.into(), 127.into()])
            };
            content_rules.push(Rule {
                range: Some(range),
                token: rule.token.clone(),
                ..Rule::default()
            });
            generated.push((
                content,
                State {
                    rules: content_rules,
                    ..State::default()
                },
            ));
        }
        states.push((name.clone(), State { rules, ..state.clone() }));
    }
    // Object.assign: a generated name that already exists keeps its slot and takes the new value
    for (name, state) in generated {
        match states.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = state,
            None => states.push((name, state)),
        }
    }
    states
}

impl From<u32> for super::grammar::Bound {
    fn from(code: u32) -> Self {
        super::grammar::Bound::Code(code)
    }
}

/// `[A-Za-z0-9_$]`, the word-boundary test of `boundary` rules.
pub(crate) fn is_ident(c: u16) -> bool {
    matches!(c, 0x61..=0x7a | 0x41..=0x5a | 0x30..=0x39 | 0x5f | 0x24)
}

pub(crate) fn compile(grammar: &Grammar) -> Result<Compiled, String> {
    let states = preprocess(grammar);
    let label = grammar.name.as_deref().unwrap_or("unnamed");
    let ids: HashMap<&str, u16> = states
        .iter()
        .enumerate()
        .map(|(i, (n, _))| (n.as_str(), i as u16))
        .collect();
    let n = states.len();
    if n > 65534 {
        return Err(format!(
            "Grammar exceeds state limit: {n} states (max 65534, including states generated by match_within)."
        ));
    }
    if n == 0 {
        return Err(format!("Grammar \"{label}\" has no states"));
    }

    let mut token_types: Vec<String> = Vec::new();
    for (_, state) in &states {
        for token in state.rules.iter().filter_map(|r| r.token.as_ref()) {
            if !token_types.contains(token) {
                token_types.push(token.clone());
            }
        }
    }
    let token_id = |t: &Option<String>| {
        t.as_ref()
            .and_then(|t| token_types.iter().position(|x| x == t))
            .map_or(NONE, |i| i as u16)
    };

    let mut c = Compiled {
        state_names: states.iter().map(|(n, _)| n.clone()).collect(),
        token_types: token_types.clone(),
        transitions: vec![NONE; n * MAX_RULES * 3],
        char_maps: vec![NONE; n * 128],
        patterns: vec![None; n],
        fallback_transitions: vec![NONE; n * 3],
        non_ascii_ranges: vec![Vec::new(); n],
        probe: vec![false; n],
        probe_fallbacks: vec![None; n],
        boundary_rules: vec![false; n * MAX_RULES],
        seal_flags: vec![false; n * MAX_RULES],
        fallback_seal_flags: vec![false; n],
    };

    for (sid, (name, state)) in states.iter().enumerate() {
        if state.mode.as_deref() == Some("probe") {
            c.probe[sid] = true;
            if let Some(fb) = &state.fallback {
                let Some(&fid) = ids.get(fb.as_str()) else {
                    return Err(format!(
                        "Grammar \"{label}\": probe state \"{name}\" fallback references unknown state \"{fb}\""
                    ));
                };
                c.probe_fallbacks[sid] = Some(fid);
            }
        }
        if state.rules.len() > MAX_RULES {
            // ponytail: the JS overflows into the next state's table slots here; no real grammar comes close
            return Err(format!(
                "Grammar \"{label}\": state \"{name}\" has more than {MAX_RULES} rules"
            ));
        }

        let mut buckets: Vec<Vec<Pattern>> = vec![Vec::new(); 128];
        let base = sid * 128;
        let map = |c: &mut Compiled, code: u32, rule: u16| {
            let slot = &mut c.char_maps[base + code as usize];
            if *slot == NONE {
                *slot = rule;
            }
        };

        for (ri, rule) in state.rules.iter().enumerate() {
            let r = ri as u16;
            let (next, stack_op) = match (&rule.state, rule.exit) {
                (Some(target), exit) => {
                    let Some(&tid) = ids.get(target.as_str()) else {
                        return Err(format!(
                            "Grammar \"{label}\": state \"{name}\" rule {ri} references unknown state \"{target}\""
                        ));
                    };
                    (tid, if exit { 2 } else { 1 })
                }
                (None, true) => (NONE, 2),
                (None, false) => (NONE, 0),
            };
            let token = token_id(&rule.token);
            let seal = rule.seal || rule.boundary;
            let flag = sid * MAX_RULES + ri;
            if seal {
                c.seal_flags[flag] = true;
            }
            let t = flag * 3;
            c.transitions[t] = next;
            c.transitions[t + 1] = token;
            c.transitions[t + 2] = stack_op;

            for m in rule.matches.as_ref().map_or(&[][..], |m| m.as_slice()) {
                let units: Vec<u16> = m.encode_utf16().collect();
                match units.len() {
                    0 => {}
                    1 if units[0] < 128 => {
                        map(&mut c, units[0] as u32, r);
                        if rule.boundary {
                            c.boundary_rules[flag] = true;
                        }
                    }
                    1 => {
                        let code = units[0] as u32;
                        let subject = format!("non-ASCII character '{m}' (code: {code})");
                        add_non_ascii(&mut c.non_ascii_ranges[sid], code, code, r, name, &subject)?;
                        if rule.boundary {
                            c.boundary_rules[flag] = true;
                        }
                    }
                    // a multi-unit string starting past ASCII is dropped, as in the JS
                    _ if units[0] < 128 => buckets[units[0] as usize].push(Pattern {
                        codes: units,
                        rule: r,
                        boundary: rule.boundary,
                    }),
                    _ => {}
                }
            }

            for [lo, hi] in rule.range.as_ref().map_or(&[][..], |r| r.as_slice()) {
                let (Some(start), Some(end)) = (lo.code(), hi.code()) else {
                    continue;
                };
                for code in start..=end.min(127) {
                    map(&mut c, code, r);
                }
                if end >= 128 {
                    let from = start.max(128);
                    let subject = format!("characters in range {from}..{end}");
                    add_non_ascii(&mut c.non_ascii_ranges[sid], from, end, r, name, &subject)?;
                }
            }

            if rule.any {
                for slot in &mut c.char_maps[base..base + 128] {
                    if *slot == NONE {
                        *slot = r;
                    }
                }
                let f = sid * 3;
                c.fallback_transitions[f] = next;
                c.fallback_transitions[f + 1] = token;
                c.fallback_transitions[f + 2] = stack_op;
                if seal {
                    c.fallback_seal_flags[sid] = true;
                }
            }
        }

        if buckets.iter().any(|b| !b.is_empty()) {
            for b in &mut buckets {
                b.sort_by_key(|p| std::cmp::Reverse(p.codes.len())); // stable, like Array.prototype.sort
            }
            c.patterns[sid] = Some(buckets);
        }
    }
    Ok(c)
}

fn add_non_ascii(
    list: &mut Vec<[u32; 3]>,
    start: u32,
    end: u32,
    rule: u16,
    state: &str,
    subject: &str,
) -> Result<(), String> {
    if let Some(prev) = list.iter().find(|[s, e, _]| start <= *e && end >= *s) {
        return Err(format!(
            "Grammar validation error in state \"{state}\": Multiple rules match {subject}. Rule {} and rule {rule} both match this character.",
            prev[2]
        ));
    }
    list.push([start, end, rule as u32]);
    Ok(())
}

/// `VerifyIssue`, rendered as its message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Issue {
    UnusedState {
        state: String,
    },
    InvalidTransition {
        state: String,
        target: String,
        rule: Option<usize>,
    },
}

/// `verify`: transitions to undefined states, and states nothing references (the first state is the entry).
pub(crate) fn verify(grammar: &Grammar) -> Vec<Issue> {
    let defined = |s: &str| grammar.states.iter().any(|(n, _)| n == s);
    let mut issues = Vec::new();
    let mut referenced: Vec<&str> = grammar.states.first().map(|(n, _)| n.as_str()).into_iter().collect();
    for (name, state) in &grammar.states {
        if let Some(fb) = &state.fallback {
            if defined(fb) {
                referenced.push(fb);
            } else {
                issues.push(Issue::InvalidTransition {
                    state: name.clone(),
                    target: fb.clone(),
                    rule: None,
                });
            }
        }
        for (i, rule) in state.rules.iter().enumerate() {
            let Some(target) = &rule.state else { continue };
            if defined(target) {
                referenced.push(target);
            } else {
                issues.push(Issue::InvalidTransition {
                    state: name.clone(),
                    target: target.clone(),
                    rule: Some(i),
                });
            }
        }
    }
    for (name, _) in &grammar.states {
        if !referenced.contains(&name.as_str()) {
            issues.push(Issue::UnusedState { state: name.clone() });
        }
    }
    issues
}
