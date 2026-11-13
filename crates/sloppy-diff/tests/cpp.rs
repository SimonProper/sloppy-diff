//! owner: D3a-WP3 — 30 §9.5 T-CPP-2, the rows of guided-diff `src/lib/server/cpp.test.ts:20-93`.
//! T-CPP-1 / T-CPP-3 and the `lexed` corpus are unit tests in `src/highlight/tp/mod.rs` (they need the lexer).

use sloppy_diff::{Language, TokenType, token_ranges};

/// (src, piece, type)
const ROWS: &[(&str, &str, &str)] = &[
    // preprocessor
    ("#include <vector>", "#include", "directive"),
    ("#include <vector>", "<vector>", "string"),
    ("#include \"a/b.h\"", "\"a/b.h\"", "string"),
    ("#  include <map>  // std::map", "<map>", "string"),
    ("#includes x", "#includes", "directive"),
    ("#  pragma once", "#  pragma", "directive"),
    ("#define MAX(a, b) ((a) > (b))", "MAX", "constant"),
    ("#define ID(x) x \\\n  + 1", "1", "number"),
    ("#if defined(FOO) && !BAR", "defined", "directive"),
    // comments
    ("int a; // trailing \"quote\nint b;", "// trailing \"quote", "comment"),
    ("int a; // trailing \"quote\nint b;", "b", "identifier"),
    ("// spliced \\\nint b;\nint c;", "int b;", "comment"),
    ("// spliced \\\nint b;\nint after;", "after", "identifier"),
    ("/* a\n * b */ int x;", "/* a\n * b */", "comment"),
    ("/* a */ int x;", "int", "type"),
    // strings and chars
    ("auto s = \"a\\\"b\";", "\"a", "string"),
    ("auto s = \"a\\\"b\";", "\\\"", "string_escape"),
    ("auto s = \"\\x41z\";", "\\x41", "string_escape"),
    ("auto s = \"\\0123\";", "\\012", "string_escape"),
    ("auto s = \"\\0123\";", "3", "string"),
    ("auto s = u8\"x\";", "u8\"x\"", "string"),
    ("auto s = L\"x\";", "L\"x\"", "string"),
    ("char c = '\\'';", "'", "string"),
    ("char c = '\\n'; int d;", "d", "identifier"),
    ("auto c = u'x';", "u'x'", "string"),
    ("auto s = \"open\nint d;", "int", "type"),
    ("auto s = \"a\\\r\nb\"; int q;", "b\"", "string"),
    ("auto s = \"a\\\r\nb\"; int q;", "int", "type"),
    // raw strings
    ("auto r = R\"(a \"quoted\" \\n)\";", "R\"(a \"quoted\" \\n)\"", "string"),
    (
        "auto r = R\"sql(SELECT \")\" )sql\"; int z;",
        "SELECT \")\" )sql\"",
        "string",
    ),
    ("auto r = R\"sql(SELECT \")\" )sql\"; int z;", "int", "type"),
    ("auto r = R\"(line1\nline2)\"; int z;", "line2", "string"),
    ("auto r = R\"(a)\"; int z;", "z", "identifier"),
    ("auto r = R\"x(f(a))x\"; int z;", "int", "type"),
    ("auto r = u8R\"(x)\";", "u8R\"(x)\"", "string"),
    ("auto r = R\"--(a)--\";\nint z;", "int", "type"),
    ("auto r = R\"x(a)\")x\";\nint z;", ")\"", "string"),
    ("auto r = R\"x(a)\")x\";\nint z;", "int", "type"),
    // numbers
    ("auto n = 1'000'000;", "1'000'000", "number"),
    ("auto n = 0xFFull;", "0xFFull", "number"),
    ("auto n = 0b1010;", "0b1010", "number"),
    ("auto n = 1.5e-3f;", "1.5e-3f", "number"),
    ("auto n = .5;", ".5", "number"),
    ("auto n = 10uz;", "10uz", "number"),
    ("auto n = 0xE+1;", "0xE+1", "number"),
    // words
    ("constexpr auto x = nullptr;", "constexpr", "keyword"),
    ("constexpr auto x = nullptr;", "nullptr", "keyword"),
    ("bool b = true;", "true", "boolean"),
    ("unsigned long long n;", "unsigned", "type"),
    ("std::uint64_t n;", "uint64_t", "type"),
    ("co_await task();", "co_await", "keyword"),
    ("foo(1);", "foo", "function"),
    ("obj.method(1);", "method", "function"),
    ("ns::fn<int>(1);", "ns", "identifier"),
    ("x = MAX_SIZE;", "MAX_SIZE", "constant"),
    ("char8_t c;", "char8_t", "type"),
    ("int intx;", "intx", "identifier"),
    ("int café = 1;", "café", "identifier"),
    ("_Static_assert(sizeof(_Bool) == 1);", "_Static_assert", "keyword"),
    ("_Static_assert(sizeof(_Bool) == 1);", "_Bool", "type"),
    ("if (a and not b) {}", "and", "operator"),
    ("int android;", "android", "identifier"),
    // operators
    ("auto c = a <=> b;", "<=>", "operator"),
    ("p->*m;", "->*", "operator"),
    ("std::vector<int> v;", "::", "operator"),
    ("[[nodiscard]] int f();", "[[", "punctuation"),
];

/// T-CPP-2: the tokens overlapping the first `piece` all have `type`; a number is exactly one token.
#[test]
fn t_cpp_2_rows() {
    for &(src, piece, ty) in ROWS {
        let at = src.find(piece).unwrap_or_else(|| panic!("{piece:?} not in {src:?}"));
        let want = TokenType::from_name(ty).unwrap();
        let types: Vec<TokenType> = token_ranges(Language::Cpp, src)
            .unwrap()
            .into_iter()
            .filter(|&(start, end, _)| start < at + piece.len() && end > at)
            .map(|(_, _, t)| t)
            .collect();
        assert!(!types.is_empty(), "{src:?}: no token over {piece:?}");
        assert!(
            types.iter().all(|&t| t == want),
            "{src:?}: {piece:?} is {types:?}, want {ty}"
        );
        if ty == "number" {
            assert_eq!(types.len(), 1, "{src:?}: {piece:?} is split");
        }
    }
}
