use super::*;

type Fn = fn(bool, &[char], &[char]) -> Option<Match>;

fn exact(cs: bool, t: &[char], p: &[char]) -> Option<Match> {
    exact_match(cs, t, p, false)
}

/// fzf's assertMatch: (first position, last + 1, score), else (start, end, score); (-1, -1, 0) for none.
#[track_caller]
fn check(f: Fn, cs: bool, input: &str, pattern: &str, want: (isize, isize, i32)) {
    let pattern = if cs { pattern.to_owned() } else { pattern.to_lowercase() };
    let (t, p): (Vec<char>, Vec<char>) = (input.chars().collect(), pattern.chars().collect());
    let got = match f(cs, &t, &p) {
        None => (-1, -1, 0),
        Some(m) => match (m.positions.first(), m.positions.last()) {
            (Some(&a), Some(&b)) => (a as isize, b as isize + 1, m.score),
            _ => (m.start as isize, m.end as isize, m.score),
        },
    };
    assert_eq!(got, want, "{input:?} / {pattern:?}");
}

#[test]
fn fuzzy_match_v2_scores_as_fzf() {
    let f: Fn = fuzzy_match_v2;
    for (cs, text, pat, s, e, score) in [
        (false, "fooBarbaz1", "oBZ", 2, 9, 49),
        (false, "foo bar baz", "fbb", 0, 9, 78),
        (false, "/AutomatorDocument.icns", "rdoc", 9, 13, 79),
        (false, "/man1/zshcompctl.1", "zshc", 6, 10, 109),
        (false, "/.oh-my-zsh/cache", "zshc", 8, 13, 102),
        (false, ".vimrc", ".vimrc", 0, 6, 166),
        (false, "/.vimrc", ".vimrc", 1, 7, 159),
        (false, "a.vimrc", ".vimrc", 1, 7, 152),
        (false, "ab0123 456", "12356", 3, 10, 88),
        (false, "abc123 456", "12356", 3, 10, 108),
        (false, "foo/bar/baz", "fbb", 0, 9, 76),
        (false, "fooBarBaz", "fbb", 0, 7, 74),
        (false, "foo barbaz", "fbb", 0, 8, 69),
        (false, "fooBar Baz", "foob", 0, 4, 114),
        (false, "xFoo-Bar Baz", "foo-b", 1, 6, 124),
        (true, "fooBarbaz", "oBz", 2, 9, 49),
        (true, "Foo/Bar/Baz", "FBB", 0, 9, 76),
        (true, "FooBarBaz", "FBB", 0, 7, 74),
        (true, "FooBar Baz", "FooB", 0, 4, 114),
        (true, "foo-bar", "o-ba", 2, 6, 88),
        (true, "fooBarbaz", "oBZ", -1, -1, 0),
        (true, "Foo Bar Baz", "fbb", -1, -1, 0),
        (true, "fooBarbaz", "fooBarbazz", -1, -1, 0),
    ] {
        check(f, cs, text, pat, (s, e, score));
    }
}

#[test]
fn fuzzy_match_v2_takes_the_best_placement() {
    let t: Vec<char> = "fix sidebar spacing".chars().collect();
    let p: Vec<char> = "side".chars().collect();
    assert_eq!(fuzzy_match_v2(false, &t, &p).unwrap().positions, [4, 5, 6, 7]);
}

#[test]
fn exact_match_naive_scores_as_fzf() {
    for (cs, text, pat, want) in [
        (true, "fooBarbaz", "oBA", (-1, -1, 0)),
        (true, "fooBarbaz", "fooBarbazz", (-1, -1, 0)),
        (false, "fooBarbaz", "oBA", (2, 5, 59)),
        (false, "/AutomatorDocument.icns", "rdoc", (9, 13, 79)),
        (false, "/man1/zshcompctl.1", "zshc", (6, 10, 109)),
        (false, "/.oh-my-zsh/cache", "zsh/c", (8, 13, 129)),
    ] {
        check(exact, cs, text, pat, want);
    }
}

#[test]
fn prefix_and_suffix_score_as_fzf() {
    let (p, s): (Fn, Fn) = (prefix_match, suffix_match);
    for (f, cs, text, pat, want) in [
        (p, true, "fooBarbaz", "Foo", (-1, -1, 0)),
        (p, false, "fooBarBaz", "baz", (-1, -1, 0)),
        (p, false, "fooBarbaz", "Foo", (0, 3, 88)),
        (p, false, "foOBarBaZ", "foo", (0, 3, 88)),
        (p, false, "f-oBarbaz", "f-o", (0, 3, 88)),
        (p, false, " fooBar", "foo", (1, 4, 88)),
        (p, false, " fooBar", " fo", (0, 3, 88)),
        (p, false, "     fo", "foo", (-1, -1, 0)),
        (s, true, "fooBarbaz", "Baz", (-1, -1, 0)),
        (s, false, "fooBarbaz", "Foo", (-1, -1, 0)),
        (s, false, "fooBarbaz", "baz", (6, 9, 56)),
        (s, false, "fooBarBaZ", "baz", (6, 9, 76)),
        (s, false, "fooBarbaz ", "baz", (6, 9, 56)),
        (s, false, "fooBarbaz ", "baz ", (6, 10, 82)),
    ] {
        check(f, cs, text, pat, want);
    }
}

#[test]
fn empty_pattern_matches() {
    check(fuzzy_match_v2, true, "foobar", "", (0, 0, 0));
    check(exact, true, "foobar", "", (0, 0, 0));
    check(prefix_match, true, "foobar", "", (0, 0, 0));
    check(suffix_match, true, "foobar", "", (6, 6, 0));
}

#[test]
fn parse_query_reads_kinds_smart_case_and_bar() {
    let got: Vec<Vec<String>> = parse_query("fuz 'ex 'word' ^pre suf$ ^all$ !no Case a | b")
        .iter()
        .map(|set| {
            set.iter()
                .map(|t| {
                    let text: String = t.text.iter().collect();
                    let kind = format!("{:?}", t.kind).to_lowercase();
                    let inv = if t.inverse { "!" } else { "" };
                    let cs = if t.case_sensitive { ":cs" } else { "" };
                    format!("{inv}{kind}:{text}{cs}")
                })
                .collect()
        })
        .collect();
    let want = [
        vec!["fuzzy:fuz"],
        vec!["exact:ex"],
        vec!["boundary:word"],
        vec!["prefix:pre"],
        vec!["suffix:suf"],
        vec!["equal:all"],
        vec!["!exact:no"],
        vec!["fuzzy:Case:cs"],
        vec!["fuzzy:a", "fuzzy:b"],
    ];
    assert_eq!(got, want);
}
