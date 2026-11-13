//! owner: C-WP2 — 02 §6 C-R24 (JS-semantics helpers, I10)
//! Defined once here; every crate uses these instead of re-implementing JS behaviour.

use std::cmp::Ordering;
use std::sync::LazyLock;

use icu_collator::preferences::CollationNumericOrdering;
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences};

/// `s.length`: UTF-16 code units.
pub fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// A UTF-16 index as a byte offset (clamped, rounded down to a char boundary).
pub fn utf16_to_byte(s: &str, units: usize) -> usize {
    let mut u = 0;
    for (i, c) in s.char_indices() {
        u += c.len_utf16();
        if u > units {
            return i;
        }
    }
    s.len()
}

/// Like `utf16_to_byte`, but rounded up to a char boundary.
fn utf16_to_byte_ceil(s: &str, units: usize) -> usize {
    let mut u = 0;
    for (i, c) in s.char_indices() {
        if u >= units {
            return i;
        }
        u += c.len_utf16();
    }
    s.len()
}

/// A byte offset as a UTF-16 index.
pub fn byte_to_utf16(s: &str, byte: usize) -> usize {
    utf16_len(&s[..s.floor_char_boundary(byte)])
}

/// `s.slice(a, b)` in UTF-16 units; never splits a surrogate pair, shrinks to char boundaries.
pub fn slice_utf16(s: &str, start: usize, end: usize) -> &str {
    let (a, b) = (utf16_to_byte_ceil(s, start), utf16_to_byte(s, end));
    if a < b { &s[a..b] } else { "" }
}

/// `trim()`: Unicode White_Space plus U+FEFF.
pub fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_space)
}

/// JS `\s`.
pub fn is_js_space(c: char) -> bool {
    // JS WhiteSpace + LineTerminator = Unicode White_Space without U+0085 (NEL), plus U+FEFF.
    (c.is_whitespace() && c != '\u{85}') || c == '\u{FEFF}'
}

/// JS `\w`: `[A-Za-z0-9_]`.
pub fn is_ascii_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `Number#toString`.
pub fn js_number(n: f64) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n == 0.0 {
        return "0".into();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    // `{:e}` is the shortest round-trip digits; then Number::toString's layout rules (ECMA-262 6.1.6.1.20).
    let e = format!("{:e}", n.abs());
    let (mant, exp) = e.split_once('e').unwrap();
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let p = exp.parse::<i32>().unwrap() + 1;
    let body = if k <= p && p <= 21 {
        digits + &"0".repeat((p - k) as usize)
    } else if 0 < p && p <= 21 {
        format!("{}.{}", &digits[..p as usize], &digits[p as usize..])
    } else if -6 < p && p <= 0 {
        format!("0.{}{digits}", "0".repeat(-p as usize))
    } else {
        let (h, t) = digits.split_at(1);
        let dot = if t.is_empty() { "" } else { "." };
        let sign = if p > 0 { "+" } else { "-" };
        format!("{h}{dot}{t}e{sign}{}", (p - 1).abs())
    };
    if n < 0.0 { format!("-{body}") } else { body }
}

/// `Math.round` = `floor(x + 0.5)`.
pub fn js_round(n: f64) -> f64 {
    // `x - floor(x)` is exact, unlike `x + 0.5` (0.49999999999999994 + 0.5 == 1).
    let f = n.floor();
    let r = if n - f >= 0.5 { f + 1.0 } else { f };
    if r == 0.0 { r.copysign(n) } else { r }
}

/// Like `js_round`, but an exact `.5` whose result is odd rounds down by one (CSS colour-mix).
pub fn round_half_even(n: f64) -> f64 {
    n.round_ties_even()
}

/// `toFixed`: the exact binary value rounded to `digits`, an exact tie away from zero.
pub fn to_fixed(n: f64, digits: usize) -> String {
    if !n.is_finite() || n.abs() >= 1e21 {
        return js_number(n);
    }
    // 1074 fractional digits hold any f64 exactly, so the digit after the cut decides alone.
    let exact = format!("{:.*}", digits.max(1074) + 1, n.abs());
    let (int, frac) = exact.split_once('.').unwrap();
    let mut d = format!("{int}{}", &frac[..digits]).into_bytes();
    if frac.as_bytes()[digits] >= b'5' {
        let mut i = d.len();
        loop {
            if i == 0 {
                d.insert(0, b'1');
                break;
            }
            i -= 1;
            if d[i] == b'9' {
                d[i] = b'0';
            } else {
                d[i] += 1;
                break;
            }
        }
    }
    let int_len = d.len() - digits;
    let mut s = String::from_utf8(d).unwrap();
    if digits > 0 {
        s.insert(int_len, '.');
    }
    if n < 0.0 {
        s.insert(0, '-');
    }
    s
}

fn collator(numeric: bool) -> CollatorBorrowed<'static> {
    let mut prefs = CollatorPreferences::default();
    prefs.numeric_ordering = Some(if numeric {
        CollationNumericOrdering::True
    } else {
        CollationNumericOrdering::False
    });
    Collator::try_new(prefs, Default::default()).expect("compiled collation data")
}

static PLAIN: LazyLock<CollatorBorrowed<'static>> = LazyLock::new(|| collator(false));
static NUMERIC: LazyLock<CollatorBorrowed<'static>> = LazyLock::new(|| collator(true));

/// `localeCompare` (root locale, tertiary strength); `numeric` is `{numeric: true}`.
pub fn locale_cmp(a: &str, b: &str, numeric: bool) -> Ordering {
    if numeric {
        NUMERIC.compare(a, b)
    } else {
        PLAIN.compare(a, b)
    }
}

/// `new Date(iso).toLocaleString()` in en-US, local time: `11/8/2026, 9:42:00 AM`. An offset-less
/// date-time is local, as in JS. Anything else comes back unchanged.
pub fn locale_date_string(iso: &str) -> String {
    use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
    let at = DateTime::parse_from_rfc3339(iso)
        .map(|d| d.with_timezone(&Local))
        .ok()
        .or_else(|| {
            NaiveDateTime::parse_from_str(iso, "%Y-%m-%dT%H:%M:%S%.f")
                .ok()
                .and_then(|n| Local.from_local_datetime(&n).earliest())
        });
    at.map_or_else(|| iso.to_owned(), |d| d.format("%-m/%-d/%Y, %-I:%M:%S %p").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering::*;

    #[test]
    fn locale_date_strings() {
        assert_eq!(locale_date_string("2026-11-08T09:42:00"), "11/8/2026, 9:42:00 AM");
        assert_eq!(locale_date_string("2026-01-02T00:05:09.250"), "1/2/2026, 12:05:09 AM");
        assert_eq!(locale_date_string("2026-01-02T13:00:00"), "1/2/2026, 1:00:00 PM");
        // an instant with an offset shows in local time
        let utc = chrono::DateTime::parse_from_rfc3339("2026-11-08T09:42:00Z").unwrap();
        let local = utc
            .with_timezone(&chrono::Local)
            .naive_local()
            .format("%Y-%m-%dT%H:%M:%S")
            .to_string();
        assert_eq!(locale_date_string("2026-11-08T09:42:00Z"), locale_date_string(&local));
        assert_eq!(locale_date_string("not a date"), "not a date");
    }

    // 02 §12 `js`
    #[test]
    fn goldens() {
        assert_eq!(utf16_len("a😀"), 3);
        assert_eq!(slice_utf16("a😀b", 0, 2), "a");
        assert_eq!(js_number(1.0), "1");
        assert_eq!(js_number(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(js_number(1e21), "1e+21");
        assert_eq!(js_number(1.5e-7), "1.5e-7");
        assert_eq!(locale_cmp("a", "B", false), Less);
        assert_eq!(locale_cmp("file10", "file2", true), Greater);
        assert_eq!(locale_cmp("file10", "file2", false), Less);
        assert_eq!(js_trim("\u{FEFF} x "), "x");
        assert_eq!(js_number(-0.0), "0");
        assert_eq!((js_round(2.5), js_round(-2.5)), (3.0, -2.0));
        assert_eq!((round_half_even(178.5), round_half_even(179.5)), (178.0, 180.0));
        assert_eq!((to_fixed(0.25, 1), to_fixed(1.005, 2)), ("0.3".into(), "1.00".into()));
    }

    // NEW: edge cases, expectations from `node -e`.
    #[test]
    fn edges() {
        assert_eq!(utf16_to_byte("a😀b", 2), 1);
        assert_eq!(utf16_to_byte("a😀b", 3), 5);
        assert_eq!(utf16_to_byte("ab", 9), 2);
        assert_eq!(byte_to_utf16("a😀b", 5), 3);
        assert_eq!(byte_to_utf16("a😀b", 3), 1);
        assert_eq!(slice_utf16("a😀b", 2, 4), "b");
        assert_eq!(slice_utf16("a😀b", 1, 3), "😀");
        assert_eq!(slice_utf16("abc", 2, 1), "");
        assert_eq!(js_trim("\u{85}x"), "\u{85}x");
        assert!(is_js_space('\u{2028}') && is_js_space('\u{3000}') && !is_js_space('x'));
        assert!(is_ascii_word('_') && is_ascii_word('9') && !is_ascii_word('é'));
        assert_eq!(js_number(123.456), "123.456");
        assert_eq!(js_number(1e20), "100000000000000000000");
        assert_eq!(js_number(1e-6), "0.000001");
        assert_eq!(js_number(-1.5e300), "-1.5e+300");
        assert_eq!(js_number(f64::NAN), "NaN");
        assert_eq!(js_number(f64::NEG_INFINITY), "-Infinity");
        assert_eq!(js_round(0.49999999999999994), 0.0);
        assert!(js_round(-0.4).is_sign_negative());
        assert_eq!(to_fixed(-0.0001, 2), "-0.00");
        assert_eq!(to_fixed(-1.5, 0), "-2");
        assert_eq!(to_fixed(9.995, 2), "9.99");
        assert_eq!(to_fixed(99.5, 0), "100");
        assert_eq!(to_fixed(1e21, 2), "1e+21");
        assert_eq!(to_fixed(1.0, 3), "1.000");
        assert_eq!(locale_cmp("a", "A", false), Less);
        assert_eq!(locale_cmp("x", "x", true), Equal);
    }
}
