//! owner: D3b-WP6 — 31 §9 `occurrences` goldens (find.svelte.test.ts), R53

use sloppy_app::ui::diff::find::occurrences;

#[test]
fn ignores_case_unless_the_query_has_capitals() {
    assert_eq!(occurrences("Foo foo FOO", "foo"), [0, 4, 8]);
    assert_eq!(occurrences("Foo foo FOO", "Foo"), [0]);
}

#[test]
fn no_overlapping_matches_nor_an_empty_query() {
    assert_eq!(occurrences("aaaa", "aa"), [0, 2]);
    assert!(occurrences("abc", "").is_empty());
}

/// R53: byte offsets into the original text, also where lowercasing changes a char's length.
#[test]
fn byte_offsets_past_non_ascii() {
    assert_eq!(occurrences("éa ÉA", "éa"), [0, 4]);
    assert_eq!(occurrences("İx ix", "x"), [2, 5]);
}
