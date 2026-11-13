//! owner: D3a-WP6 — 30 §6.6 reclassifier edge cases for python, rust, go and css, through the public API.
//! Expectations are the pinned packages' `tokenize()(input)` (core 0.2.1, languages 0.1.4) run under Node, as
//! `start-end:type` with UTF-8 byte offsets; they pin the walks the small corpus doesn't reach (trailing
//! `lambda`, unterminated `fn` / `import (`, chained `A::B::C` variants, generics depth, go import groups).

use sloppy_diff::{Language, token_ranges};

const ROWS: &[(Language, &str, &str)] = &[
    (
        Language::Python,
        "x = 1\nlambda",
        "0-1:parameter 2-3:operator 4-5:number 6-12:keyword",
    ),
    (
        Language::Python,
        "f(a, b)\nlambda  # c",
        "0-1:parameter 1-2:punctuation 2-3:identifier 3-4:punctuation 5-6:parameter 6-7:punctuation 8-14:keyword 16-19:comment",
    ),
    (
        Language::Python,
        "lambda a, (b, c), *d: foo(e, f)\ng(h, i)",
        "0-6:keyword 7-8:parameter 8-9:punctuation 10-11:punctuation 11-12:parameter 12-13:punctuation 14-15:parameter 15-17:punctuation 18-19:operator 19-20:identifier 20-21:punctuation 22-25:function 25-26:punctuation 26-27:identifier 27-28:punctuation 29-30:parameter 30-31:punctuation 32-33:function 33-34:punctuation 34-35:identifier 35-36:punctuation 37-38:parameter 38-39:punctuation",
    ),
    (
        Language::Python,
        "import a.b as c, d\nfrom x.y import z, w\nimport os",
        "0-6:keyword 7-8:namespace 8-9:punctuation 9-10:namespace 11-13:keyword 14-15:namespace 15-16:punctuation 17-18:namespace 19-23:keyword 24-25:namespace 25-26:punctuation 26-27:namespace 28-34:keyword 35-36:identifier 36-37:punctuation 38-39:identifier 40-46:keyword 47-49:namespace",
    ),
    (
        Language::Python,
        "from . import x",
        "0-4:keyword 5-6:punctuation 7-13:keyword 14-15:identifier",
    ),
    (
        Language::Python,
        "def f(*args, **kw, a=[1, (2, 3)], b: Dict[str, int] = None) -> T:\n  pass",
        "0-3:keyword 4-5:function 5-6:punctuation 6-7:operator 7-11:parameter 11-12:punctuation 13-15:operator 15-17:parameter 17-18:punctuation 19-20:parameter 20-21:operator 21-22:punctuation 22-23:number 23-24:punctuation 25-26:punctuation 26-27:number 27-28:punctuation 29-30:number 30-33:punctuation 34-35:parameter 35-36:punctuation 37-41:class_name 41-42:punctuation 42-45:builtin 45-46:punctuation 47-50:builtin 50-51:punctuation 52-53:operator 54-58:keyword 58-59:punctuation 60-62:operator 63-64:class_name 64-65:punctuation 68-72:keyword",
    ),
    (
        Language::Python,
        "type X[T] = list[T]\ntype(x)\nclass Foo(Bar, metaclass=Meta): MAX_N = 3",
        "0-4:keyword 5-6:class_name 6-7:punctuation 7-8:class_name 8-9:punctuation 10-11:operator 12-16:builtin 16-17:punctuation 17-18:class_name 18-19:punctuation 20-24:builtin 24-25:punctuation 25-26:identifier 26-27:punctuation 28-33:keyword 34-37:class_name 37-38:punctuation 38-41:class_name 41-42:punctuation 43-52:identifier 52-53:operator 53-57:class_name 57-59:punctuation 60-65:constant 66-67:operator 68-69:number",
    ),
    (Language::Python, "def\ndef f", "0-3:keyword 4-7:keyword 8-9:identifier"),
    (Language::Python, "import", "0-6:keyword"),
    (Language::Python, "from", "0-4:keyword"),
    (
        Language::Python,
        "async def g(x):\n  return await h(x)  # done\n@dec(1)\ndef k(): pass",
        "0-5:keyword 6-9:keyword 10-11:function 11-12:punctuation 12-13:parameter 13-15:punctuation 18-24:keyword 25-30:keyword 31-32:function 32-33:punctuation 33-34:identifier 34-35:punctuation 37-44:comment 44-45:operator 45-48:function 48-49:punctuation 49-50:number 50-51:punctuation 52-55:keyword 56-57:function 57-60:punctuation 61-65:keyword",
    ),
    (
        Language::Rust,
        "use std::collections::{HashMap, hash_map::Entry};\nlet x = Foo::Bar::Baz;",
        "0-3:keyword 4-7:namespace 7-9:punctuation 9-20:namespace 20-23:punctuation 23-30:class_name 30-31:punctuation 32-40:namespace 40-42:punctuation 42-47:class_name 47-49:punctuation 50-53:keyword 54-55:identifier 56-57:operator 58-61:namespace 61-63:punctuation 63-66:namespace 66-68:punctuation 68-71:class_name 71-72:punctuation",
    ),
    (
        Language::Rust,
        "use a::b\nlet y = Color::Red; Option::Some(1)",
        "0-3:keyword 4-5:namespace 5-7:punctuation 7-8:identifier 9-12:keyword 13-14:identifier 15-16:operator 17-22:namespace 22-24:punctuation 24-27:class_name 27-28:punctuation 29-35:class_name 35-37:punctuation 37-41:variant 41-42:punctuation 42-43:number 43-44:punctuation",
    ),
    (
        Language::Rust,
        "fn f<'a, T: Into<Vec<u8>>>(&self, mut x: &'a str, y: Box<dyn Fn(i32) -> i32>) -> Result<(), E> {}",
        "0-2:keyword 3-4:identifier 4-5:operator 5-6:punctuation 6-7:lifetime 7-8:punctuation 9-10:class_name 10-11:punctuation 12-16:class_name 16-17:operator 17-20:class_name 20-21:operator 21-23:class_name 23-26:operator 26-27:punctuation 27-28:operator 28-32:keyword 32-33:punctuation 34-37:keyword 38-39:identifier 39-40:punctuation 41-42:operator 42-43:punctuation 43-48:lifetime 48-49:punctuation 50-51:identifier 51-52:punctuation 53-56:class_name 56-57:punctuation 57-60:keyword 61-63:class_name 63-64:punctuation 64-67:class_name 67-68:punctuation 69-71:operator 72-75:class_name 75-76:punctuation 76-77:punctuation 78-80:operator 81-87:class_name 87-88:punctuation 88-91:punctuation 92-93:class_name 93-94:punctuation 95-97:punctuation",
    ),
    (
        Language::Rust,
        "impl<T> Trait<T> for S<T> where T: Clone {}\nlet v: Vec<Vec<u8>> = x.collect::<Vec<_>>();",
        "0-4:keyword 4-5:punctuation 5-6:class_name 6-7:punctuation 8-13:class_name 13-14:punctuation 14-15:class_name 15-16:punctuation 17-20:keyword 21-22:class_name 22-23:punctuation 23-24:class_name 24-25:punctuation 26-31:keyword 32-33:class_name 33-34:punctuation 35-40:class_name 41-43:punctuation 44-47:keyword 48-49:identifier 49-50:punctuation 51-54:class_name 54-55:punctuation 55-58:class_name 58-59:punctuation 59-61:class_name 61-63:punctuation 64-65:operator 66-67:identifier 67-68:operator 68-75:function 75-77:punctuation 77-78:punctuation 78-81:class_name 81-82:punctuation 82-83:identifier 83-85:punctuation 85-88:punctuation",
    ),
    (
        Language::Rust,
        "if a < b && c > d { x >>= 1; }",
        "0-2:keyword 3-4:identifier 5-6:operator 7-8:identifier 9-11:operator 12-13:identifier 14-15:operator 16-17:identifier 18-19:punctuation 20-21:identifier 22-25:operator 26-27:number 27-28:punctuation 29-30:punctuation",
    ),
    (Language::Rust, "fn", "0-2:keyword"),
    (Language::Rust, "fn f", "0-2:keyword 3-4:identifier"),
    (Language::Rust, "fn f<", "0-2:keyword 3-4:identifier 4-5:operator"),
    (
        Language::Rust,
        "let r: &'a str = s; struct S<'a>(&'a Fn(u8));",
        "0-3:keyword 4-5:identifier 5-6:punctuation 7-8:operator 8-9:punctuation 9-14:lifetime 15-16:operator 17-18:identifier 18-19:punctuation 20-26:keyword 27-28:class_name 28-29:punctuation 29-30:punctuation 30-31:lifetime 31-32:punctuation 32-33:punctuation 33-34:operator 34-35:punctuation 35-36:lifetime 37-39:class_name 39-40:punctuation 40-42:class_name 42-45:punctuation",
    ),
    (
        Language::Rust,
        "println!(\"{}\", x); vec![1, 2]; MAX_SIZE; T; true",
        "0-7:function 7-8:builtin 8-9:punctuation 9-13:string 13-14:punctuation 15-16:identifier 16-18:punctuation 19-22:identifier 22-23:builtin 23-24:punctuation 24-25:number 25-26:punctuation 27-28:number 28-30:punctuation 31-39:constant 39-40:punctuation 41-42:class_name 42-43:punctuation 44-48:boolean",
    ),
    (
        Language::Rust,
        "for<'a> fn(&'a u8)",
        "0-3:keyword 3-4:punctuation 4-5:punctuation 5-6:lifetime 6-7:punctuation 8-10:keyword 10-11:punctuation 11-12:operator 12-13:punctuation 13-17:lifetime 17-18:punctuation",
    ),
    (
        Language::Rust,
        "a::<b>() ; x.y::<Z>()",
        "0-1:function 1-3:punctuation 3-4:punctuation 4-5:identifier 5-6:punctuation 6-8:punctuation 9-10:punctuation 11-12:identifier 12-13:operator 13-14:function 14-16:punctuation 16-17:punctuation 17-18:class_name 18-19:punctuation 19-21:punctuation",
    ),
    (
        Language::Go,
        "package main\n\nimport (\n\tf \"fmt\"\n\t\"os\"\n\tx \"strings\"\n)\n\nconst MAX_BYTES = 1024\nfunc F[T any](a, b int, c ...string) (r int, err error) { return table[key](x) }",
        "0-7:keyword 8-12:namespace 14-20:keyword 21-22:punctuation 24-25:namespace 26-31:string 33-37:string 39-40:namespace 41-50:string 51-52:punctuation 54-59:keyword 60-69:constant 70-71:operator 72-76:number 77-81:keyword 82-83:function 83-84:punctuation 84-85:identifier 86-89:keyword 89-91:punctuation 91-92:parameter 92-93:punctuation 94-95:parameter 96-99:keyword 99-100:punctuation 101-102:parameter 103-106:operator 106-112:keyword 112-113:punctuation 114-115:punctuation 115-116:identifier 117-120:keyword 120-121:punctuation 122-125:identifier 126-131:keyword 131-132:punctuation 133-134:punctuation 135-141:keyword 142-147:function 147-148:punctuation 148-151:identifier 151-153:punctuation 153-154:identifier 154-155:punctuation 156-157:punctuation",
    ),
    (
        Language::Go,
        "import f \"fmt\"; import \"os\"\nfunc (r *R) M(int, string) {}",
        "0-6:keyword 7-8:namespace 9-14:string 14-15:punctuation 16-22:keyword 23-27:string 28-32:keyword 33-34:punctuation 34-35:parameter 36-37:operator 37-38:identifier 38-39:punctuation 40-41:function 41-42:punctuation 42-45:keyword 45-46:punctuation 47-53:keyword 53-54:punctuation 55-57:punctuation",
    ),
    (
        Language::Go,
        "var f = func(x int) int { return x }\nm[k](1); g[int](2)",
        "0-3:keyword 4-5:identifier 6-7:operator 8-12:keyword 12-13:punctuation 13-14:parameter 15-18:keyword 18-19:punctuation 20-23:keyword 24-25:punctuation 26-32:keyword 33-34:identifier 35-36:punctuation 37-38:function 38-39:punctuation 39-40:identifier 40-42:punctuation 42-43:number 43-45:punctuation 46-47:function 47-48:punctuation 48-51:keyword 51-53:punctuation 53-54:number 54-55:punctuation",
    ),
    (Language::Go, "package", "0-7:keyword"),
    (Language::Go, "import (", "0-6:keyword 7-8:punctuation"),
    (Language::Go, "func", "0-4:keyword"),
    (Language::Go, "func (", "0-4:keyword 5-6:punctuation"),
    (
        Language::Go,
        "type S struct{}; func (S) m() {}",
        "0-4:keyword 5-6:identifier 7-13:keyword 13-16:punctuation 17-21:keyword 22-23:punctuation 23-24:identifier 24-25:punctuation 26-27:function 27-29:punctuation 30-32:punctuation",
    ),
    (
        Language::Css,
        "a { background: linear-gradient(to right, red /* c */ (x), blue); }",
        "0-1:selector 2-3:punctuation 4-14:property 14-15:punctuation 16-31:function 31-32:punctuation 32-34:identifier 35-40:identifier 40-41:operator 42-45:function 46-51:comment 51-53:comment 54-55:punctuation 55-56:identifier 56-57:punctuation 57-58:operator 59-63:identifier 63-65:punctuation 66-67:punctuation",
    ),
    (
        Language::Css,
        "@supports (display: grid) { .x { width: calc(1px + 2px); } }",
        "0-9:keyword 10-11:punctuation 11-18:keyword 18-19:punctuation 20-24:keyword 24-25:punctuation 26-27:punctuation 28-30:selector_class 31-32:punctuation 33-38:property 38-39:punctuation 40-44:function 44-45:punctuation 45-46:number 46-48:unit 49-50:operator 51-52:number 52-54:unit 54-56:punctuation 57-58:punctuation 59-60:punctuation",
    ),
    (
        Language::Css,
        ".a:not(.b):nth-child(2n+1) { color: rgb(1,2,3); }",
        "0-2:selector_class 2-6:selector_pseudo 6-7:punctuation 7-9:identifier 9-10:punctuation 10-20:selector_pseudo 20-21:punctuation 21-25:identifier 25-26:punctuation 27-28:punctuation 29-34:property 34-35:punctuation 36-39:function 39-40:punctuation 40-41:number 41-42:operator 42-43:number 43-44:operator 44-45:number 45-47:punctuation 48-49:punctuation",
    ),
];

#[test]
fn edge_cases_match_node() {
    let mut failures = Vec::new();
    for &(lang, input, want) in ROWS {
        let got = token_ranges(lang, input)
            .unwrap()
            .into_iter()
            .map(|(s, e, t)| format!("{s}-{e}:{}", t.as_str()))
            .collect::<Vec<_>>()
            .join(" ");
        if got != want {
            failures.push(format!("{lang:?} {input:?}\n  got  {got}\n  want {want}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
