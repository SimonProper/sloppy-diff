//! owner: C-WP2 — 02 §6 C-R24 (markdown-it linkify), shared by D5-R100 and D7-R51

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

// Candidates; boundaries and trailing punctuation are checked in `find`.
static RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?P<url>https?://[^\s<>]+)|(?P<www>www\.[^\s<>]+)|(?P<mail>(?:mailto:)?[a-z0-9._%+-]+@[a-z0-9-]+(?:\.[a-z0-9-]+)+)",
    )
    .unwrap()
});

/// Byte range and href of each bare `http(s)://…`, fuzzy `www.…` (href `http://www.…`) and e-mail
/// (href `mailto:…`); no bare domains.
pub fn find(text: &str) -> Vec<(Range<usize>, String)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(c) = RE.captures_at(text, at) {
        let m = c.get(0).unwrap();
        let prev = text[..m.start()].chars().next_back();
        let s = trim_trailing(m.as_str());
        // linkify-it: a scheme or `www.` may not be glued to a word or to `.:/\-_@`, and what follows it
        // must start a host.
        let fuzzy_ok = |head: usize| {
            prev.is_none_or(|p| !p.is_alphanumeric() && !".:/\\-_@".contains(p))
                && s.get(head..).is_some_and(|h| h.starts_with(char::is_alphanumeric))
        };
        let (ok, href_prefix) = if c.name("url").is_some() {
            (fuzzy_ok(s.find("//").unwrap() + 2), "")
        } else if c.name("www").is_some() {
            (fuzzy_ok(4), "http://")
        } else {
            let mailto = s.get(..7).is_some_and(|h| h.eq_ignore_ascii_case("mailto:"));
            // linkify-it: an e-mail starts the text or follows a space, control, `<>|"(`.
            let ok = prev.is_none_or(|p| p.is_whitespace() || p.is_control() || "<>|\"(".contains(p));
            (ok, if mailto { "" } else { "mailto:" })
        };
        if ok {
            let r = m.start()..m.start() + s.len();
            out.push((r.clone(), format!("{href_prefix}{}", &text[r])));
            at = m.end();
        } else {
            at = m.start() + prev_len(&text[m.start()..]);
        }
    }
    out
}

fn prev_len(s: &str) -> usize {
    s.chars().next().map_or(1, char::len_utf8)
}

/// Drops trailing `.,:;!?'"` and closing brackets that have no opener inside the link.
fn trim_trailing(mut s: &str) -> &str {
    loop {
        let Some(last) = s.chars().next_back() else { return s };
        let drop = match last {
            '.' | ',' | ':' | ';' | '!' | '?' | '\'' | '"' => true,
            ')' | ']' | '}' => {
                let open = match last {
                    ')' => '(',
                    ']' => '[',
                    _ => '{',
                };
                s.matches(open).count() < s.matches(last).count()
            }
            _ => false,
        };
        if !drop {
            return s;
        }
        s = &s[..s.len() - 1];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(t: &str) -> Vec<(&str, String)> {
        find(t).into_iter().map(|(r, h)| (&t[r], h)).collect()
    }

    // 50 §9.7 M9/M10 and D5-R100 rule 4 boundaries (NEW, run against linkify-it 5; the `www.` and
    // userinfo rows differ from it on purpose, see gaps/C-WP2.md).
    #[test]
    fn goldens() {
        let one = |t: &str, href: &str| vec![(t.to_string(), href.to_string())];
        let own = |t: &str| {
            links(t)
                .into_iter()
                .map(|(a, b)| (a.to_string(), b))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            own("see https://x.dev/a. ok"),
            one("https://x.dev/a", "https://x.dev/a")
        );
        assert_eq!(own("go to www.x.dev"), one("www.x.dev", "http://www.x.dev"));
        assert_eq!(own("mail a.b@x.dev!"), one("a.b@x.dev", "mailto:a.b@x.dev"));
        assert_eq!(
            own("(see https://x.dev/a_(b))"),
            one("https://x.dev/a_(b)", "https://x.dev/a_(b)")
        );
        assert_eq!(
            own("\"https://x.dev/?q=1\","),
            one("https://x.dev/?q=1", "https://x.dev/?q=1")
        );
        assert_eq!(own("x https://a.dev<b>"), one("https://a.dev", "https://a.dev"));
        assert_eq!(own("HTTPS://A.dev"), one("HTTPS://A.dev", "HTTPS://A.dev"));
        assert_eq!(own("https://u@x.dev"), one("https://u@x.dev", "https://u@x.dev"));
        let two = links("é https://a.dev\nwww.b.dev");
        assert_eq!(
            two,
            [
                ("https://a.dev", "https://a.dev".into()),
                ("www.b.dev", "http://www.b.dev".into())
            ]
        );
        // No bare domains (70-R51 deviation), no word-glued schemes, no empty hosts.
        assert!(find("see a.example and xhttps://a.dev and http:// and www. and awww.x.dev").is_empty());
    }
}
