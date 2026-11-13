//! owner: D5-WP8 — 50 §6.10b, R110–R116: the Doc model against the old editor, case by case.
//!
//! Each line of `CASES` is a scenario and what guided-diff's `src/lib/ask/editor.ts` gave for it, recorded
//! with Node through its real `createState` plugins (typing through `handleTextInput`, keys through
//! `handleKeyDown`, paste through `handlePaste` then prosemirror-view's `parseFromClipboard`/`doPaste`, copy
//! and cut through `clipboardTextSerializer` on `selection.content()`). Ops: `new md [language]`, `type`,
//! `press key {metaKey, shiftKey}`, `select from [to]`, `selb [textblock, offset] [..]`, `paste text [lang]
//! [plain]` (a lang = a diff copy of a `x.<lang>` file), `copy`, `cut`; observations: `md`, `sel`, `rt md`
//! (serialize ∘ parse), `lossless md`, `sent` ([sends, tabs]). The v1 task rule is off (D5-R108), so the old
//! task-typing cases are left out here (g12 keeps them).

use rune::{Key, KeyEvent, Mods};
use serde_json::{Value, json};
use sloppy_app::ui::chat::editor::clipboard::paste;
use sloppy_app::ui::chat::editor::doc::{Doc, Kind};
use sloppy_app::ui::chat::editor::keys::{Press, press};
use sloppy_app::ui::chat::editor::markdown::{lossless, parse, serialize};
use sloppy_app::ui::chat::editor::rules::type_text;

fn run(ops: &[Value]) -> Vec<Value> {
    let mut res = vec![];
    let mut doc = Doc::new("");
    let mut lang: Option<String> = None;
    let (mut sent, mut tabs) = (0, 0);
    for op in ops {
        let s = |i: usize| op[i].as_str().unwrap_or("").to_string();
        match op[0].as_str().unwrap() {
            "new" => {
                doc = Doc::new(&s(1));
                lang = op[2].as_str().map(String::from);
            }
            "type" => type_text(&mut doc, &s(1), lang.as_deref()),
            k @ ("press" | "copy" | "cut") => {
                let flag = |f: &str| op[2][f].as_bool().unwrap_or(false);
                let mods = Mods {
                    cmd: flag("metaKey") || k != "press",
                    shift: flag("shiftKey"),
                    ..Mods::default()
                };
                let key = match (k, s(1).as_str()) {
                    ("copy", _) => Key::Command('c'),
                    ("cut", _) => Key::Command('x'),
                    (_, "Enter") => Key::Enter,
                    (_, "Backspace") => Key::Backspace,
                    (_, "Tab") => Key::Tab,
                    (_, "ArrowUp") => Key::Up,
                    (_, "ArrowLeft") => Key::Left,
                    (_, c) => Key::Command(c.chars().next().unwrap()),
                };
                match press(&mut doc, &KeyEvent { key: key.clone(), mods }, lang.as_deref()) {
                    Press::Send => sent += 1,
                    Press::Tab => tabs += 1,
                    Press::Copy(t) => res.push(json!(t)),
                    Press::Unhandled if k != "press" => res.push(Value::Null),
                    Press::Unhandled if key == Key::Enter => res.push(json!("enter-unhandled")),
                    _ => {}
                }
            }
            "select" => {
                let a = op[1].as_u64().unwrap() as usize;
                doc.select(a, op[2].as_u64().map_or(a, |b| b as usize));
            }
            "selb" => {
                let tb: Vec<usize> = (0..doc.blocks.len())
                    .filter(|&i| doc.blocks[i].kind != Kind::Rule)
                    .collect();
                let at = |v: &Value| doc.pos(tb[v[0].as_u64().unwrap() as usize], v[1].as_u64().unwrap() as usize);
                let a = at(&op[1]);
                let b = if op[2].is_null() { a } else { at(&op[2]) };
                doc.select(a, b);
            }
            "paste" => {
                let text = s(1);
                let path = op[2].as_str().map(|l| format!("x.{l}"));
                let plain = op[3].as_bool().unwrap_or(false);
                paste(&mut doc, &text, plain, path.as_deref().map(|p| (text.as_str(), p)));
            }
            "md" => res.push(json!(serialize(&doc))),
            "sel" => res.push(json!([doc.sel.anchor, doc.sel.head])),
            "rt" => res.push(json!(serialize(&parse(&s(1))))),
            "lossless" => res.push(json!(lossless(&s(1)))),
            "sent" => res.push(json!([sent, tabs])),
            o => panic!("op {o}"),
        }
    }
    res
}

#[test]
fn the_doc_model_does_what_the_old_editor_did() {
    let mut failed = vec![];
    let cases: Vec<Value> = CASES.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    for case in &cases {
        let got = run(case["ops"].as_array().unwrap());
        if json!(got) != case["expect"] {
            failed.push(format!("{}: got {}, old {}", case["name"], json!(got), case["expect"]));
        }
    }
    assert!(
        failed.is_empty(),
        "{} of {} cases differ:\n{}",
        failed.len(),
        cases.len(),
        failed.join("\n")
    );
}

// eight `#`s: a case has a seven-hash heading
const CASES: &str = r########"{"name": "rt0", "ops": [["rt", ""]], "expect": [""]}
{"name": "rt1", "ops": [["rt", "plain"]], "expect": ["plain"]}
{"name": "rt2", "ops": [["rt", "# H1\n\n## H2\n\n###### H6"]], "expect": ["# H1\n\n## H2\n\n###### H6"]}
{"name": "rt3", "ops": [["rt", "Setext\n======"]], "expect": ["# Setext"]}
{"name": "rt4", "ops": [["rt", "* a\n* b\n\n  * c\n  * d"]], "expect": ["* a\n\n* b\n\n  * c\n  * d"]}
{"name": "rt5", "ops": [["rt", "1. a\n2. b"]], "expect": ["1. a\n2. b"]}
{"name": "rt6", "ops": [["rt", "3. a\n4. b"]], "expect": ["3. a\n4. b"]}
{"name": "rt7", "ops": [["rt", "10. x\n11. y\n12. z"]], "expect": ["10. x\n11. y\n12. z"]}
{"name": "rt8", "ops": [["rt", "- a\n\n- b"]], "expect": ["* a\n\n* b"]}
{"name": "rt9", "ops": [["rt", "> quote\n> more"]], "expect": ["> quote\\\n> more"]}
{"name": "rt10", "ops": [["rt", "> a\n>\n> > b"]], "expect": ["> a\n>\n> > b"]}
{"name": "rt11", "ops": [["rt", "> * a\n> * b"]], "expect": ["> * a\n> * b"]}
{"name": "rt12", "ops": [["rt", "* > q\n* r"]], "expect": ["* > q\n\n* r"]}
{"name": "rt13", "ops": [["rt", "```\nplain\n```"]], "expect": ["```\nplain\n```"]}
{"name": "rt14", "ops": [["rt", "```js extra\nx\n```"]], "expect": ["```js extra\nx\n```"]}
{"name": "rt15", "ops": [["rt", "````\n```\n````"]], "expect": ["````\n```\n````"]}
{"name": "rt16", "ops": [["rt", "    indented"]], "expect": ["```\nindented\n```"]}
{"name": "rt17", "ops": [["rt", "`a`` b`"]], "expect": ["``` a`` b ```"]}
{"name": "rt18", "ops": [["rt", "`` ` ``"]], "expect": ["`` ` ``"]}
{"name": "rt19", "ops": [["rt", "[l](http://x.test \"t\")"]], "expect": ["[l](http://x.test \"t\")"]}
{"name": "rt20", "ops": [["rt", "[l](http://x.test/(a))"]], "expect": ["[l](http://x.test/\\(a\\))"]}
{"name": "rt21", "ops": [["rt", "<http://x.test>"]], "expect": ["<http://x.test>"]}
{"name": "rt22", "ops": [["rt", "<b>html</b>"]], "expect": ["<b>html</b>"]}
{"name": "rt23", "ops": [["rt", "![i](x.png)"]], "expect": ["\\![i](x.png)"]}
{"name": "rt24", "ops": [["rt", "a\\*b"]], "expect": ["a\\*b"]}
{"name": "rt25", "ops": [["rt", "a_b_c"]], "expect": ["a_b_c"]}
{"name": "rt26", "ops": [["rt", "_em_ and __strong__"]], "expect": ["*em* and **strong**"]}
{"name": "rt27", "ops": [["rt", "***both***"]], "expect": ["***both***"]}
{"name": "rt28", "ops": [["rt", "~~s~~"]], "expect": ["~~s~~"]}
{"name": "rt29", "ops": [["rt", "x  \ny"]], "expect": ["x\\\ny"]}
{"name": "rt30", "ops": [["rt", "line\\\nnext"]], "expect": ["line\\\nnext"]}
{"name": "rt31", "ops": [["rt", "* [ ] t\n* [X] u"]], "expect": ["* [ ] t\n* [x] u"]}
{"name": "rt32", "ops": [["rt", "1. [x] n"]], "expect": ["1. [x] n"]}
{"name": "rt33", "ops": [["rt", "---"]], "expect": ["---"]}
{"name": "rt34", "ops": [["rt", "***"]], "expect": ["---"]}
{"name": "rt35", "ops": [["rt", "a\n\n---\n\nb"]], "expect": ["a\n\n---\n\nb"]}
{"name": "rt36", "ops": [["rt", "+ plus"]], "expect": ["* plus"]}
{"name": "rt37", "ops": [["rt", "\\# not"]], "expect": ["\\# not"]}
{"name": "rt38", "ops": [["rt", "1\\. not"]], "expect": ["1\\. not"]}
{"name": "rt39", "ops": [["rt", "a | b\n--|--\n1 | 2"]], "expect": ["a | b\\\n--|--\\\n1 | 2"]}
{"name": "rt40", "ops": [["rt", "&amp; &copy;"]], "expect": ["& ©"]}
{"name": "rt41", "ops": [["rt", "tab\there"]], "expect": ["tab\there"]}
{"name": "rt42", "ops": [["rt", "* a\n\n  para\n* b"]], "expect": ["* a\n\n  para\n\n* b"]}
{"name": "rt43", "ops": [["rt", "* a\n  ```\n  code\n  ```"]], "expect": ["* a\n\n  ```\n  code\n  ```"]}
{"name": "rt44", "ops": [["rt", "> ```\n> c\n> ```"]], "expect": ["> ```\n> c\n> ```"]}
{"name": "rt45", "ops": [["rt", "**a *b* c**"]], "expect": ["**a *b* c**"]}
{"name": "rt46", "ops": [["rt", "*a **b** c*"]], "expect": ["*a **b** c*"]}
{"name": "rt47", "ops": [["rt", "[*e*](u)"]], "expect": ["*[e](u)*"]}
{"name": "rt48", "ops": [["rt", "x `c` y"]], "expect": ["x `c` y"]}
{"name": "rt49", "ops": [["rt", "trailing  "]], "expect": ["trailing"]}
{"name": "rt50", "ops": [["rt", "  lead"]], "expect": ["lead"]}
{"name": "rt51", "ops": [["rt", "a\n\n\n\nb"]], "expect": ["a\n\nb"]}
{"name": "rt52", "ops": [["rt", "1) paren"]], "expect": ["1. paren"]}
{"name": "rt53", "ops": [["rt", "- a\n- b\n\n\n- c"]], "expect": ["* a\n\n* b\n\n* c"]}
{"name": "rt54", "ops": [["rt", "*"]], "expect": ["* "]}
{"name": "rt55", "ops": [["rt", "**"]], "expect": ["\\*\\*"]}
{"name": "rt56", "ops": [["rt", "_"]], "expect": ["\\_"]}
{"name": "rt57", "ops": [["rt", "["]], "expect": ["\\["]}
{"name": "rt58", "ops": [["rt", "]"]], "expect": ["\\]"]}
{"name": "rt59", "ops": [["rt", "\\"]], "expect": ["\\\\"]}
{"name": "rt60", "ops": [["rt", "a\\"]], "expect": ["a\\\\"]}
{"name": "rt61", "ops": [["rt", "`"]], "expect": ["\\`"]}
{"name": "rt62", "ops": [["rt", "~"]], "expect": ["\\~"]}
{"name": "rt63", "ops": [["rt", "#"]], "expect": ["# "]}
{"name": "rt64", "ops": [["rt", "####### seven"]], "expect": ["####### seven"]}
{"name": "rt65", "ops": [["rt", "#hash"]], "expect": ["#hash"]}
{"name": "rt66", "ops": [["rt", "> "]], "expect": ["> "]}
{"name": "rt67", "ops": [["rt", "-"]], "expect": ["* "]}
{"name": "rt68", "ops": [["rt", "1."]], "expect": ["1. "]}
{"name": "rt69", "ops": [["rt", "5"]], "expect": ["5"]}
{"name": "rt70", "ops": [["rt", "x <y> z"]], "expect": ["x <y> z"]}
{"name": "rt71", "ops": [["rt", "&"]], "expect": ["&"]}
{"name": "rt72", "ops": [["rt", "é ü 中文 🎉"]], "expect": ["é ü 中文 🎉"]}
{"name": "rt73", "ops": [["rt", "[a]: http://ref\n\n[a]"]], "expect": ["[a](http://ref)"]}
{"name": "rt74", "ops": [["rt", "h1\n# h"]], "expect": ["h1\n\n# h"]}
{"name": "rt75", "ops": [["rt", "* a\n1. b"]], "expect": ["* a\n\n1. b"]}
{"name": "ll0", "ops": [["lossless", "Fine, *really*.\nA new line\n\n- [x] done\n- `code`"]], "expect": [true]}
{"name": "ll1", "ops": [["lossless", "<img width=\"300\" src=\"a\">"]], "expect": [false]}
{"name": "ll2", "ops": [["lossless", "<!-- a template -->\nText"]], "expect": [false]}
{"name": "ll3", "ops": [["lossless", "a | b\n--|--\n1 | 2"]], "expect": [false]}
{"name": "ll4", "ops": [["lossless", "![shot](x.png)"]], "expect": [false]}
{"name": "ll5", "ops": [["lossless", "plain"]], "expect": [true]}
{"name": "ll6", "ops": [["lossless", "# h"]], "expect": [true]}
{"name": "ll7", "ops": [["lossless", "* a\n* b"]], "expect": [true]}
{"name": "ll8", "ops": [["lossless", "1. a\n1. b"]], "expect": [true]}
{"name": "ll9", "ops": [["lossless", "x  \ny"]], "expect": [true]}
{"name": "ll10", "ops": [["lossless", "http://x.test"]], "expect": [true]}
{"name": "ll11", "ops": [["lossless", "a_b"]], "expect": [true]}
{"name": "ll12", "ops": [["lossless", "***"]], "expect": [true]}
{"name": "ll13", "ops": [["lossless", "Setext\n---"]], "expect": [true]}
{"name": "ll14", "ops": [["lossless", "* a\n\n* b"]], "expect": [true]}
{"name": "ll15", "ops": [["lossless", "> q"]], "expect": [true]}
{"name": "ll16", "ops": [["lossless", "\\<b>"]], "expect": [false]}
{"name": "ll17", "ops": [["lossless", "&amp;"]], "expect": [true]}
{"name": "ll18", "ops": [["lossless", "~~a~~"]], "expect": [true]}
{"name": "ll19", "ops": [["lossless", "[a](b)"]], "expect": [true]}
{"name": "ll20", "ops": [["lossless", "    code"]], "expect": [true]}
{"name": "ll21", "ops": [["lossless", "````\n```\n````"]], "expect": [true]}
{"name": "ll22", "ops": [["lossless", "hi <span>x</span>"]], "expect": [false]}
{"name": "ty_bold", "ops": [["new", "", null], ["type", "**bold** x"], ["md"], ["sel"]], "expect": ["**bold** x", [7, 7]]}
{"name": "ty_em", "ops": [["new", "", null], ["type", "*em* x"], ["md"], ["sel"]], "expect": ["*em* x", [5, 5]]}
{"name": "ty_code", "ops": [["new", "", null], ["type", "`c` x"], ["md"], ["sel"]], "expect": ["`c` x", [4, 4]]}
{"name": "ty_strike", "ops": [["new", "", null], ["type", "~~s~~ x"], ["md"], ["sel"]], "expect": ["~~s~~ x", [4, 4]]}
{"name": "ty_em_space", "ops": [["new", "", null], ["type", "a * b * c"], ["md"], ["sel"]], "expect": ["a \\* b \\* c", [10, 10]]}
{"name": "ty_em_star", "ops": [["new", "", null], ["type", "**a*"], ["md"], ["sel"]], "expect": ["\\*\\*a\\*", [5, 5]]}
{"name": "ty_h1", "ops": [["new", "", null], ["type", "# T"], ["md"], ["sel"]], "expect": ["# T", [2, 2]]}
{"name": "ty_h3", "ops": [["new", "", null], ["type", "### T"], ["md"], ["sel"]], "expect": ["### T", [2, 2]]}
{"name": "ty_h4", "ops": [["new", "", null], ["type", "#### T"], ["md"], ["sel"]], "expect": ["\\#### T", [7, 7]]}
{"name": "ty_quote", "ops": [["new", "", null], ["type", "> q"], ["md"], ["sel"]], "expect": ["> q", [3, 3]]}
{"name": "ty_quote_sp", "ops": [["new", "", null], ["type", "  > q"], ["md"], ["sel"]], "expect": ["> q", [3, 3]]}
{"name": "ty_bul", "ops": [["new", "", null], ["type", "* a"], ["md"], ["sel"]], "expect": ["* a", [4, 4]]}
{"name": "ty_dash", "ops": [["new", "", null], ["type", "- a"], ["md"], ["sel"]], "expect": ["* a", [4, 4]]}
{"name": "ty_ord", "ops": [["new", "", null], ["type", "1. a"], ["md"], ["sel"]], "expect": ["1. a", [4, 4]]}
{"name": "ty_ord5", "ops": [["new", "", null], ["type", "5. a"], ["md"], ["sel"]], "expect": ["5. a", [4, 4]]}
{"name": "ty_fence", "ops": [["new", "", null], ["type", "```py x"], ["md"], ["sel"]], "expect": ["```py\nx\n```", [2, 2]]}
{"name": "ty_fence_lang", "ops": [["new", "", "ts"], ["type", "``` x"], ["md"], ["sel"]], "expect": ["```ts\nx\n```", [2, 2]]}
{"name": "ty_mid_bold", "ops": [["new", "", null], ["type", "a **b** c **d**"], ["md"], ["sel"]], "expect": ["a **b** c **d**", [8, 8]]}
{"name": "ty_code_star", "ops": [["new", "", null], ["type", "`*a*`"], ["md"], ["sel"]], "expect": ["*`a`*", [2, 2]]}
{"name": "ty_nested", "ops": [["new", "", null], ["type", "> - a"], ["md"], ["sel"]], "expect": ["> * a", [5, 5]]}
{"name": "ty_bold_in_word", "ops": [["new", "", null], ["type", "x**y**z"], ["md"], ["sel"]], "expect": ["x**y**z", [4, 4]]}
{"name": "ty_em_after_star", "ops": [["new", "", null], ["type", "**x** *y*"], ["md"], ["sel"]], "expect": ["**x** *y*", [4, 4]]}
{"name": "ty_hash_mid", "ops": [["new", "", null], ["type", "a # b"], ["md"], ["sel"]], "expect": ["a # b", [6, 6]]}
{"name": "ty_fence_in_list", "ops": [["new", "", null], ["type", "- ```ts "], ["md"], ["sel"]], "expect": ["* ```ts\n  \n  ```", [3, 3]]}
{"name": "ord_join", "ops": [["new", ""], ["type", "1. a"], ["press", "Enter"], ["press", "Enter"], ["type", "2. b"], ["md"]], "expect": ["1. a\n2. b"]}
{"name": "ord_join2", "ops": [["new", "1. a\n2. b\n\nx"], ["select", 14], ["type", "3. c"], ["md"]], "expect": ["1. a\n2. b\n\nx3. c"]}
{"name": "ord_nojoin", "ops": [["new", "1. a\n\nx"], ["select", 9], ["type", "5. c"], ["md"]], "expect": ["1. a\n\nx5. c"]}
{"name": "bul_join", "ops": [["new", "* a\n\nx"], ["select", 9], ["type", "* c"], ["md"]], "expect": ["* a\n\nx\\* c"]}
{"name": "en_split", "ops": [["new", "abcd"], ["select", 3], ["press", "Enter"], ["md"], ["sel"]], "expect": ["ab\n\ncd", [5, 5]]}
{"name": "en_start", "ops": [["new", "abcd"], ["select", 1], ["press", "Enter"], ["md"], ["sel"]], "expect": ["\nabcd", [3, 3]]}
{"name": "en_end", "ops": [["new", "abcd"], ["select", 5], ["press", "Enter"], ["md"], ["sel"]], "expect": ["abcd", [7, 7]]}
{"name": "en_li_split", "ops": [["new", "* abcd"], ["select", 4], ["press", "Enter"], ["md"], ["sel"]], "expect": ["* a\n* bcd", [8, 8]]}
{"name": "en_li_empty", "ops": [["new", "* a\n* "], ["selb", [1, 0]], ["press", "Enter"], ["md"], ["sel"]], "expect": ["* a", [8, 8]]}
{"name": "en_li_empty_mid", "ops": [["new", "* a\n*\n* c"], ["selb", [1, 0]], ["press", "Enter"], ["md"], ["sel"]], "expect": ["* a\n\n* c", [8, 8]]}
{"name": "en_li_nested_empty", "ops": [["new", "* a\n  * b\n  *"], ["selb", [2, 0]], ["press", "Enter"], ["md"], ["sel"]], "expect": ["* a\n  * b\n* ", [15, 15]]}
{"name": "en_heading", "ops": [["new", "# Head"], ["select", 4], ["press", "Enter"], ["md"], ["sel"]], "expect": ["# Hea\n\n# d", [6, 6]]}
{"name": "en_heading_end", "ops": [["new", "# Head"], ["select", 7], ["press", "Enter"], ["md"], ["sel"]], "expect": ["# Head", [9, 9]]}
{"name": "en_heading_start", "ops": [["new", "# Head"], ["select", 1], ["press", "Enter"], ["md"], ["sel"]], "expect": ["\n# Head", [3, 3]]}
{"name": "en_quote", "ops": [["new", "> abc"], ["select", 3], ["press", "Enter"], ["md"], ["sel"]], "expect": ["> a\n>\n> bc", [5, 5]]}
{"name": "en_quote_empty", "ops": [["new", "> a\n>\n> b"], ["selb", [1, 0]], ["press", "Enter"], ["md"], ["sel"]], "expect": ["> a\n>\n> b", [7, 7]]}
{"name": "en_code", "ops": [["new", "```\nab\n```"], ["select", 2], ["press", "Enter"], ["md"], ["sel"]], "expect": ["```\na\nb\n```", [3, 3]]}
{"name": "en_code_end", "ops": [["new", "```\nab\n```"], ["select", 3], ["press", "Enter"], ["press", "Enter"], ["md"], ["sel"]], "expect": ["```\nab\n```", [5, 5]]}
{"name": "en_fence", "ops": [["new", ""], ["type", "```rs"], ["press", "Enter"], ["md"], ["sel"]], "expect": ["```rs\n\n```", [1, 1]]}
{"name": "en_fence_lang", "ops": [["new", "\\`\\`\\`"], ["select", 4], ["press", "Enter"], ["md"], ["sel"]], "expect": ["```\n\n```", [1, 1]]}
{"name": "en_sel", "ops": [["new", "abcdef"], ["select", 2, 5], ["press", "Enter"], ["md"], ["sel"]], "expect": ["a\n\nef", [4, 4]]}
{"name": "en_li_sel", "ops": [["new", "* abc\n* def"], ["select", 3, 10], ["press", "Enter"], ["md"], ["sel"]], "expect": ["* \n\n  def", [5, 5]]}
{"name": "en_task", "ops": [["new", "* [x] abc"], ["select", 4], ["press", "Enter"], ["md"], ["sel"]], "expect": ["* [x] a\n* [x] bc", [8, 8]]}
{"name": "en_ord", "ops": [["new", "3. abc"], ["select", 5], ["press", "Enter"], ["md"], ["sel"]], "expect": ["3. ab\n4. c", [9, 9]]}
{"name": "en_li_start", "ops": [["new", "* abc"], ["select", 3], ["press", "Enter"], ["md"], ["sel"]], "expect": ["* \n* abc", [7, 7]]}
{"name": "en_li_para2", "ops": [["new", "* a\n\n  b"], ["selb", [1, 1]], ["press", "Enter"], ["md"], ["sel"]], "expect": ["* a\n\n  b\n\n* ", [11, 11]]}
{"name": "en_li_para2_empty", "ops": [["new", "* a\n\n  b"], ["selb", [1, 1]], ["press", "Enter"], ["press", "Enter"], ["md"], ["sel"]], "expect": ["* a\n\n  b", [11, 11]]}
{"name": "sen_code", "ops": [["new", "```\nab\n```"], ["select", 2], ["press", "Enter", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["```\nab\n```", [5, 5]]}
{"name": "sen_para", "ops": [["new", "abc"], ["select", 2], ["press", "Enter", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["a\\\nbc", [3, 3]]}
{"name": "sen_li", "ops": [["new", "* abc"], ["select", 4], ["press", "Enter", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["* a\\\n  bc", [5, 5]]}
{"name": "bs_join", "ops": [["new", "a\n\nb"], ["select", 4], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["ab", [2, 2]]}
{"name": "bs_li_start", "ops": [["new", "* a\n* b"], ["select", 8], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* a\n\n  b", [6, 6]]}
{"name": "bs_li_first", "ops": [["new", "* a"], ["select", 3], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["a", [1, 1]]}
{"name": "bs_quote_start", "ops": [["new", "> a"], ["select", 2], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["a", [1, 1]]}
{"name": "bs_after_quote", "ops": [["new", "> a\n\nb"], ["select", 6], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["> a\n>\n> b", [5, 5]]}
{"name": "bs_after_list", "ops": [["new", "* a\n\nb"], ["selb", [1, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* a\n* b", [8, 8]]}
{"name": "bs_after_code", "ops": [["new", "```\na\n```\n\nb"], ["select", 5], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["```\na\n```", [4, 4]]}
{"name": "bs_after_hr", "ops": [["new", "---\n\nb"], ["select", 2], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["b", [1, 1]]}
{"name": "bs_hr_first", "ops": [["new", "a\n\n---\n\nb"], ["selb", [1, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["a\n\nb", [4, 4]]}
{"name": "bs_code_start", "ops": [["new", "```\na\n```"], ["select", 1], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["a", [1, 1]]}
{"name": "bs_heading_start", "ops": [["new", "## a"], ["select", 1], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["a", [1, 1]]}
{"name": "bs_sel", "ops": [["new", "abcdef"], ["select", 2, 5], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["aef", [2, 2]]}
{"name": "bs_sel_blocks", "ops": [["new", "abc\n\ndef"], ["select", 2, 7], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["aef", [2, 2]]}
{"name": "bs_li_nested", "ops": [["new", "* a\n  * b"], ["select", 9], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* a\n  * ", [8, 8]]}
{"name": "bs_li_second_para", "ops": [["new", "* a\n\n  b"], ["select", 7], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* a", [6, 6]]}
{"name": "bs_ord_second", "ops": [["new", "1. a\n2. b"], ["select", 8], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["1. a\n\n   b", [6, 6]]}
{"name": "bs_heading_after", "ops": [["new", "a\n\n# b"], ["select", 4], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["a\n\nb", [4, 4]]}
{"name": "bs_into_heading", "ops": [["new", "# a\n\nb"], ["select", 5], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["# a", [4, 4]]}
{"name": "bs_hardbreak", "ops": [["new", "a\\\nb"], ["select", 3], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["ab", [2, 2]]}
{"name": "bs_quote_two", "ops": [["new", "> a\n>\n> b"], ["select", 6], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["> a", [5, 5]]}
{"name": "bs_sel_li", "ops": [["new", "* abc\n* def"], ["select", 3, 10], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* def", [3, 3]]}
{"name": "bs_sel_across_quote", "ops": [["new", "a\n\n> bc"], ["select", 2, 6], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["ac", [2, 2]]}
{"name": "bs_sel_all", "ops": [["new", "a\n\n* b\n\n```\nc\n```"], ["select", 1, 14], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["", [1, 1]]}
{"name": "undo_rule_h", "ops": [["new", ""], ["type", "# "], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["", [1, 1]]}
{"name": "undo_rule_q", "ops": [["new", ""], ["type", "> "], ["press", "Backspace"], ["md"]], "expect": [""]}
{"name": "undo_rule_b", "ops": [["new", ""], ["type", "x **b**"], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["x \\*\\*b\\*\\*", [8, 8]]}
{"name": "undo_rule_li", "ops": [["new", ""], ["type", "- "], ["press", "Backspace"], ["md"]], "expect": [""]}
{"name": "undo_rule_fence", "ops": [["new", ""], ["type", "```ts "], ["press", "Backspace"], ["md"]], "expect": [""]}
{"name": "undo_rule_then_type", "ops": [["new", ""], ["type", "**b**"], ["type", "x"], ["press", "Backspace"], ["md"]], "expect": ["**b**"]}
{"name": "undo_rule_ord", "ops": [["new", ""], ["type", "2. "], ["press", "Backspace"], ["md"]], "expect": [""]}
{"name": "undo_rule_em", "ops": [["new", ""], ["type", "*e*"], ["press", "Backspace"], ["press", "Backspace"], ["md"]], "expect": ["\\*e"]}
{"name": "tab_sink", "ops": [["new", "* a\n* b"], ["select", 8], ["press", "Tab"], ["md"], ["sel"]], "expect": ["* a\n  * b", [8, 8]]}
{"name": "tab_first", "ops": [["new", "* a\n* b"], ["select", 3], ["press", "Tab"], ["md"], ["sel"]], "expect": ["* a\n* b", [3, 3]]}
{"name": "tab_para", "ops": [["new", "abc"], ["select", 2], ["press", "Tab"], ["sent"], ["md"], ["sel"]], "expect": [[0, 1], "abc", [2, 2]]}
{"name": "tab_ord", "ops": [["new", "1. a\n2. b"], ["select", 9], ["press", "Tab"], ["md"], ["sel"]], "expect": ["1. a\n   1. b", [9, 9]]}
{"name": "tab_sink_two", "ops": [["new", "* a\n* b\n* c"], ["select", 13], ["press", "Tab"], ["press", "Tab"], ["md"], ["sel"]], "expect": ["* a\n* b\n  * c", [13, 13]]}
{"name": "tab_sink_with_children", "ops": [["new", "* a\n* b\n  * c"], ["select", 8], ["press", "Tab"], ["md"], ["sel"]], "expect": ["* a\n  * b\n\n    * c", [8, 8]]}
{"name": "stab_lift", "ops": [["new", "* a\n  * b"], ["select", 9], ["press", "Tab", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["* a\n* b", [9, 9]]}
{"name": "stab_out", "ops": [["new", "* a\n* b"], ["select", 8], ["press", "Tab", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["* a\n\nb", [8, 8]]}
{"name": "stab_out_first", "ops": [["new", "* a\n* b"], ["select", 3], ["press", "Tab", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["a\n\n* b", [1, 1]]}
{"name": "stab_mid_nested", "ops": [["new", "* a\n  * b\n  * c\n  * d"], ["select", 14], ["press", "Tab", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["* a\n  * b\n* c\n  * d", [16, 16]]}
{"name": "stab_para", "ops": [["new", "abc"], ["select", 2], ["press", "Tab", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["abc", [2, 2]]}
{"name": "stab_out_mid", "ops": [["new", "* a\n* b\n* c"], ["select", 8], ["press", "Tab", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["* a\n\nb\n\n* c", [8, 8]]}
{"name": "tab_in_quote_list", "ops": [["new", "> * a\n> * b"], ["select", 9], ["press", "Tab"], ["md"], ["sel"]], "expect": ["> * a\n>   * b", [9, 9]]}
{"name": "stab_task", "ops": [["new", "* [ ] a\n  * [x] b"], ["select", 9], ["press", "Tab", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["* [ ] a\n* [x] b", [9, 9]]}
{"name": "tab_loose", "ops": [["new", "* a\n\n* b"], ["select", 8], ["press", "Tab"], ["md"], ["sel"]], "expect": ["* a\n\n  * b", [8, 8]]}
{"name": "tab_sel", "ops": [["new", "* a\n* b\n* c\n* d"], ["select", 8, 14], ["press", "Tab"], ["md"], ["sel"]], "expect": ["* a\n  * b\n\n  * c\n* d", [8, 14]]}
{"name": "stab_sel_nested", "ops": [["new", "* a\n  * b\n  * c"], ["select", 9, 14], ["press", "Tab", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["* a\n* b\n* c", [9, 14]]}
{"name": "up_code", "ops": [["new", "```\na\n```"], ["select", 1], ["press", "ArrowUp"], ["md"], ["sel"]], "expect": ["\n```\na\n```", [1, 1]]}
{"name": "left_list", "ops": [["new", "* a"], ["select", 3], ["press", "ArrowLeft"], ["md"], ["sel"]], "expect": ["\n* a", [1, 1]]}
{"name": "up_para", "ops": [["new", "a"], ["select", 1], ["press", "ArrowUp"], ["md"], ["sel"]], "expect": ["a", [1, 1]]}
{"name": "up_quote", "ops": [["new", "> a"], ["select", 2], ["press", "ArrowUp"], ["md"], ["sel"]], "expect": ["\n> a", [1, 1]]}
{"name": "up_heading", "ops": [["new", "# a"], ["select", 1], ["press", "ArrowUp"], ["md"], ["sel"]], "expect": ["\n# a", [1, 1]]}
{"name": "up_hr", "ops": [["new", "---\n\na"], ["selb", [0, 0]], ["press", "ArrowUp"], ["md"], ["sel"]], "expect": ["---\n\na", [2, 2]]}
{"name": "mb_sel", "ops": [["new", "abc def"], ["select", 2, 7], ["press", "b", {"metaKey": true, "shiftKey": false}], ["md"], ["sel"]], "expect": ["a**bc de**f", [2, 7]]}
{"name": "mb_toggle_off", "ops": [["new", "**abc**"], ["select", 1, 4], ["press", "b", {"metaKey": true, "shiftKey": false}], ["md"], ["sel"]], "expect": ["abc", [1, 4]]}
{"name": "mb_partial", "ops": [["new", "a**bc**d"], ["select", 1, 4], ["press", "b", {"metaKey": true, "shiftKey": false}], ["md"], ["sel"]], "expect": ["abcd", [1, 4]]}
{"name": "mi_sel", "ops": [["new", "abc"], ["select", 1, 4], ["press", "i", {"metaKey": true, "shiftKey": false}], ["md"], ["sel"]], "expect": ["*abc*", [1, 4]]}
{"name": "me_sel", "ops": [["new", "abc"], ["select", 1, 4], ["press", "e", {"metaKey": true, "shiftKey": false}], ["md"], ["sel"]], "expect": ["`abc`", [1, 4]]}
{"name": "mx_sel", "ops": [["new", "abc"], ["select", 1, 4], ["press", "x", {"metaKey": true, "shiftKey": true}], ["md"], ["sel"]], "expect": ["~~abc~~", [1, 4]]}
{"name": "mb_ws", "ops": [["new", "a b c"], ["select", 1, 6], ["press", "b", {"metaKey": true, "shiftKey": false}], ["md"], ["sel"]], "expect": ["**a b c**", [1, 6]]}
{"name": "mb_ws_ends", "ops": [["new", "x abc y"], ["select", 2, 7], ["press", "b", {"metaKey": true, "shiftKey": false}], ["md"], ["sel"]], "expect": ["x **abc** y", [2, 7]]}
{"name": "mb_stored", "ops": [["new", "ab"], ["select", 2], ["press", "b", {"metaKey": true, "shiftKey": false}], ["type", "X"], ["md"]], "expect": ["a**X**b"]}
{"name": "mb_stored_off", "ops": [["new", "**ab**"], ["select", 3], ["press", "b", {"metaKey": true, "shiftKey": false}], ["type", "X"], ["md"]], "expect": ["**ab**X"]}
{"name": "mb_stored_twice", "ops": [["new", "ab"], ["select", 2], ["press", "b", {"metaKey": true, "shiftKey": false}], ["press", "b", {"metaKey": true, "shiftKey": false}], ["type", "X"], ["md"]], "expect": ["aXb"]}
{"name": "me_stored", "ops": [["new", "ab"], ["select", 3], ["press", "e", {"metaKey": true, "shiftKey": false}], ["type", "X"], ["md"]], "expect": ["ab`X`"]}
{"name": "mb_blocks", "ops": [["new", "a\n\nb"], ["select", 1, 5], ["press", "b", {"metaKey": true, "shiftKey": false}], ["md"], ["sel"]], "expect": ["**a**\n\n**b**", [1, 5]]}
{"name": "me_code_block", "ops": [["new", "```\na\n```"], ["select", 1, 2], ["press", "e", {"metaKey": true, "shiftKey": false}], ["md"], ["sel"]], "expect": ["```\na\n```", [1, 2]]}
{"name": "mb_link", "ops": [["new", "[a](u)"], ["select", 1, 2], ["press", "b", {"metaKey": true, "shiftKey": false}], ["md"], ["sel"]], "expect": ["**[a](u)**", [1, 2]]}
{"name": "mi_in_bold", "ops": [["new", "**abc**"], ["select", 2, 3], ["press", "i", {"metaKey": true, "shiftKey": false}], ["md"], ["sel"]], "expect": ["**a*b*c**", [2, 3]]}
{"name": "p_md", "ops": [["new", ""], ["select", 1], ["paste", "**b** and `c`\n\n- one", null, false], ["md"], ["sel"]], "expect": ["**b** and `c`\n\n* one", [15, 15]]}
{"name": "p_url", "ops": [["new", "see the docs"], ["select", 5, 13], ["paste", "https://x.test/a", null, false], ["md"], ["sel"]], "expect": ["see [the docs](https://x.test/a)", [5, 13]]}
{"name": "p_url_nosel", "ops": [["new", "see"], ["select", 4], ["paste", "https://x.test/a", null, false], ["md"], ["sel"]], "expect": ["seehttps://x.test/a", [20, 20]]}
{"name": "p_url_space", "ops": [["new", "ab"], ["select", 1, 3], ["paste", "https://x.test/a b", null, false], ["md"], ["sel"]], "expect": ["https://x.test/a b", [19, 19]]}
{"name": "p_code_multi", "ops": [["new", ""], ["select", 1], ["paste", "let a = 1\nlet b = 2\n", "typescript", false], ["md"], ["sel"]], "expect": ["```typescript\nlet a = 1\nlet b = 2\n```", [20, 20]]}
{"name": "p_code_single", "ops": [["new", "x"], ["select", 2], ["paste", " total \n", "typescript", false], ["md"], ["sel"]], "expect": ["x`total`", [7, 7]]}
{"name": "p_plain", "ops": [["new", ""], ["select", 1], ["paste", "**a**\n\nb\n# c", null, true], ["md"], ["sel"]], "expect": ["\\*\\*a\\*\\*\n\nb\n\n\\# c", [14, 14]]}
{"name": "p_in_code", "ops": [["new", "```\nab\n```"], ["select", 2], ["paste", "x\n\ny", null, false], ["md"], ["sel"]], "expect": ["```\nax\n\nyb\n```", [6, 6]]}
{"name": "p_blank", "ops": [["new", "ab"], ["select", 2], ["paste", "   ", null, false], ["md"], ["sel"]], "expect": ["ab", [2, 2]]}
{"name": "p_crlf", "ops": [["new", ""], ["select", 1], ["paste", "a\r\nb\r\rc", null, false], ["md"], ["sel"]], "expect": ["a\\\nb\n\nc", [7, 7]]}
{"name": "p_mid_para", "ops": [["new", "abcd"], ["select", 3], ["paste", "X\n\nY", null, false], ["md"], ["sel"]], "expect": ["abX\n\nYcd", [7, 7]]}
{"name": "p_mid_para_list", "ops": [["new", "abcd"], ["select", 3], ["paste", "* X\n* Y", null, false], ["md"], ["sel"]], "expect": ["abX\n\n* Ycd", [9, 9]]}
{"name": "p_list_into_list", "ops": [["new", "* abcd"], ["select", 4], ["paste", "* X\n* Y", null, false], ["md"], ["sel"]], "expect": ["* aX\n* Ybcd", [10, 10]]}
{"name": "p_para_into_list", "ops": [["new", "* abcd"], ["select", 4], ["paste", "X\n\nY", null, false], ["md"], ["sel"]], "expect": ["* aX\n\n  Ybcd", [8, 8]]}
{"name": "p_heading_mid", "ops": [["new", "abcd"], ["select", 3], ["paste", "# H", null, false], ["md"], ["sel"]], "expect": ["abHcd", [4, 4]]}
{"name": "p_code_fence_mid", "ops": [["new", "abcd"], ["select", 3], ["paste", "```ts\nx\n```", null, false], ["md"], ["sel"]], "expect": ["abxcd", [4, 4]]}
{"name": "p_into_heading", "ops": [["new", "# abcd"], ["select", 4], ["paste", "x\n\ny", null, false], ["md"], ["sel"]], "expect": ["# abcx\n\nyd", [8, 8]]}
{"name": "p_into_quote", "ops": [["new", "> abcd"], ["select", 4], ["paste", "x\n\ny", null, false], ["md"], ["sel"]], "expect": ["> abx\n>\n> ycd", [8, 8]]}
{"name": "p_quote_into_para", "ops": [["new", "abcd"], ["select", 3], ["paste", "> q\n> r", null, false], ["md"], ["sel"]], "expect": ["abq\\\nrcd", [6, 6]]}
{"name": "p_over_sel", "ops": [["new", "abcdef"], ["select", 2, 5], ["paste", "X\n\nY", null, false], ["md"], ["sel"]], "expect": ["aX\n\nYef", [6, 6]]}
{"name": "p_code_over_sel", "ops": [["new", "abcdef"], ["select", 2, 5], ["paste", "a\nb", "rs", false], ["md"], ["sel"]], "expect": ["a\n\n```rs\na\nb\n```\n\nef", [9, 9]]}
{"name": "p_code_in_list", "ops": [["new", "* ab"], ["select", 4], ["paste", "a\nb", "rs", false], ["md"], ["sel"]], "expect": ["* a\n\n  ```rs\n  a\n  b\n  ```\n\n  b", [11, 11]]}
{"name": "p_hr", "ops": [["new", "ab"], ["select", 2], ["paste", "---", null, false], ["md"], ["sel"]], "expect": ["a\n\n---\n\nb", [5, 5]]}
{"name": "p_hr_end", "ops": [["new", "ab"], ["select", 3], ["paste", "a\n\n---", null, false], ["md"], ["sel"]], "expect": ["aba\n\n---", [5, 6]]}
{"name": "p_start", "ops": [["new", "abcd"], ["select", 1], ["paste", "X\n\nY", null, false], ["md"], ["sel"]], "expect": ["X\n\nYabcd", [5, 5]]}
{"name": "p_end", "ops": [["new", "abcd"], ["select", 5], ["paste", "X\n\nY", null, false], ["md"], ["sel"]], "expect": ["abcdX\n\nY", [9, 9]]}
{"name": "p_empty_para_list", "ops": [["new", ""], ["select", 1], ["paste", "* a\n* b", null, false], ["md"], ["sel"]], "expect": ["* a\n* b", [9, 9]]}
{"name": "p_task_list", "ops": [["new", "x"], ["select", 2], ["paste", "* [ ] t", null, false], ["md"], ["sel"]], "expect": ["xt", [3, 3]]}
{"name": "p_nested_into_list", "ops": [["new", "* ab"], ["select", 3], ["paste", "* a\n  * b", null, false], ["md"], ["sel"]], "expect": ["* * a\n    * bab", [11, 11]]}
{"name": "p_ord_into_bul", "ops": [["new", "* ab"], ["select", 3], ["paste", "1. x\n2. y", null, false], ["md"], ["sel"]], "expect": ["* 1. x\n  2. yab", [11, 11]]}
{"name": "p_quote_into_quote", "ops": [["new", "> ab"], ["select", 3], ["paste", "> x\n>\n> y", null, false], ["md"], ["sel"]], "expect": ["> ax\n>\n> yb", [7, 7]]}
{"name": "p_code_into_empty_li", "ops": [["new", "* a\n*"], ["selb", [1, 0]], ["paste", "x\ny", "ts", false], ["md"], ["sel"]], "expect": ["* a\n* ```ts\n  x\n  y\n  ```", [15, 15]]}
{"name": "p_hardbreak", "ops": [["new", "ab"], ["select", 2], ["paste", "x\ny", null, false], ["md"], ["sel"]], "expect": ["ax\\\nyb", [5, 5]]}
{"name": "p_plain_into_li", "ops": [["new", "* ab"], ["select", 3], ["paste", "x\ny", null, true], ["md"], ["sel"]], "expect": ["* x\n\n  yab", [7, 7]]}
{"name": "p_url_in_code_sel", "ops": [["new", "```\nab\n```"], ["select", 1, 3], ["paste", "https://x.test", null, false], ["md"], ["sel"]], "expect": ["```\nhttps://x.test\n```", [15, 15]]}
{"name": "c_inline", "ops": [["new", "**b** and `c`"], ["select", 1, 8], ["copy"], ["md"], ["sel"]], "expect": ["**b** and `c`", "**b** and `c`", [1, 8]]}
{"name": "c_all", "ops": [["new", "**b** and `c`\n\n* x"], ["select", 1, 17], ["copy"], ["md"], ["sel"]], "expect": ["**b** and `c`\n\n* x", "**b** and `c`\n\n* x", [1, 17]]}
{"name": "c_code", "ops": [["new", "```ts\nab\n```"], ["select", 1, 3], ["copy"], ["md"], ["sel"]], "expect": ["ab", "```ts\nab\n```", [1, 3]]}
{"name": "c_code_all", "ops": [["new", "```ts\nab\n```"], ["select", 0, 4], ["copy"], ["md"], ["sel"]], "expect": ["ab", "```ts\nab\n```", [0, 4]]}
{"name": "c_li", "ops": [["new", "* a\n* b"], ["select", 3, 8], ["copy"], ["md"], ["sel"]], "expect": ["* a\n* ", "* a\n* b", [3, 8]]}
{"name": "c_li_text", "ops": [["new", "* abc"], ["select", 3, 5], ["copy"], ["md"], ["sel"]], "expect": ["* ab", "* abc", [3, 5]]}
{"name": "c_heading_text", "ops": [["new", "# abc"], ["select", 1, 3], ["copy"], ["md"], ["sel"]], "expect": ["# ab", "# abc", [1, 3]]}
{"name": "c_heading_all", "ops": [["new", "# abc\n\nd"], ["select", 0, 6], ["copy"], ["md"], ["sel"]], "expect": ["# abc", "# abc\n\nd", [0, 6]]}
{"name": "c_quote_part", "ops": [["new", "> a\n>\n> b"], ["selb", [0, 0], [1, 1]], ["copy"], ["md"], ["sel"]], "expect": ["> a\n>\n> b", "> a\n>\n> b", [2, 6]]}
{"name": "c_across", "ops": [["new", "a\n\n* b\n\nc"], ["select", 1, 11], ["copy"], ["md"], ["sel"]], "expect": ["a\n\n* b", "a\n\n* b\n\nc", [1, 11]]}
{"name": "c_hr", "ops": [["new", "a\n\n---\n\nb"], ["selb", [0, 0], [1, 1]], ["copy"], ["md"], ["sel"]], "expect": ["a\n\n---\n\nb", "a\n\n---\n\nb", [1, 6]]}
{"name": "c_hr_only", "ops": [["new", "---\n\nb"], ["select", 0, 1], ["copy"], ["md"], ["sel"]], "expect": ["---", "---\n\nb", [0, 1]]}
{"name": "c_task", "ops": [["new", "* [x] a\n* b"], ["select", 3, 9], ["copy"], ["md"], ["sel"]], "expect": ["* [x] a\n* b", "* [x] a\n* b", [3, 9]]}
{"name": "c_empty", "ops": [["new", "ab"], ["select", 2], ["copy"], ["md"], ["sel"]], "expect": [null, "ab", [2, 2]]}
{"name": "c_nested", "ops": [["new", "* a\n  * b\n  * c"], ["selb", [1, 0], [2, 1]], ["copy"], ["md"], ["sel"]], "expect": ["* * b\n  * c", "* a\n  * b\n  * c", [8, 14]]}
{"name": "c_ord", "ops": [["new", "3. a\n4. b"], ["select", 3, 8], ["copy"], ["md"], ["sel"]], "expect": ["3. a\n4. ", "3. a\n4. b", [3, 8]]}
{"name": "c_bold_part", "ops": [["new", "a **bcd** e"], ["select", 3, 5], ["copy"], ["md"], ["sel"]], "expect": ["**bc**", "a **bcd** e", [3, 5]]}
{"name": "c_code_and_para", "ops": [["new", "```\nx\n```\n\ny"], ["selb", [0, 0], [1, 1]], ["copy"], ["md"], ["sel"]], "expect": ["```\nx\n```\n\ny", "```\nx\n```\n\ny", [1, 5]]}
{"name": "c_quote_text", "ops": [["new", "> abc"], ["select", 2, 4], ["copy"], ["md"], ["sel"]], "expect": ["> ab", "> abc", [2, 4]]}
{"name": "x_cut", "ops": [["new", "abcdef"], ["select", 2, 5], ["cut"], ["md"], ["sel"]], "expect": ["bcd", "aef", [2, 2]]}
{"name": "x_cut_blocks", "ops": [["new", "a\n\nb\n\nc"], ["select", 1, 5], ["cut"], ["md"], ["sel"]], "expect": ["a\n\nb", "\nc", [1, 1]]}
{"name": "x_cut_li", "ops": [["new", "* a\n* b"], ["select", 3, 8], ["cut"], ["md"], ["sel"]], "expect": ["* a\n* ", "* b", [3, 3]]}
{"name": "x_cut_hr", "ops": [["new", "---\n\ntext"], ["select", 0, 1], ["cut"], ["md"], ["sel"]], "expect": ["---", "text", [1, 1]]}
{"name": "x_cut_code", "ops": [["new", "```\nab\n```"], ["select", 1, 3], ["cut"], ["md"], ["sel"]], "expect": ["ab", "```\n\n```", [1, 1]]}
{"name": "x_cut_all", "ops": [["new", "a\n\n* b"], ["selb", [0, 0], [1, 1]], ["cut"], ["md"], ["sel"]], "expect": ["a\n\n* b", "", [1, 1]]}
{"name": "a3", "ops": [["new", "* ab"], ["select", 3], ["paste", "* X\n* Y"], ["md"], ["sel"]], "expect": ["* * X\n  * Yab", [11, 11]]}
{"name": "a4", "ops": [["new", "* ab"], ["select", 4], ["paste", "* X\n* Y"], ["md"], ["sel"]], "expect": ["* aX\n* Yb", [10, 10]]}
{"name": "a5", "ops": [["new", "* ab"], ["select", 5], ["paste", "* X\n* Y"], ["md"], ["sel"]], "expect": ["* abX\n* Y", [11, 11]]}
{"name": "n3", "ops": [["new", "* ab"], ["select", 3], ["paste", "* X\n  * Y"], ["md"], ["sel"]], "expect": ["* * X\n    * Yab", [11, 11]]}
{"name": "n4", "ops": [["new", "* ab"], ["select", 4], ["paste", "* X\n  * Y"], ["md"], ["sel"]], "expect": ["* aX\n  * Yb", [10, 10]]}
{"name": "n5", "ops": [["new", "* ab"], ["select", 5], ["paste", "* X\n  * Y"], ["md"], ["sel"]], "expect": ["* abX\n  * Y", [11, 11]]}
{"name": "o3", "ops": [["new", "* ab"], ["select", 3], ["paste", "1. X\n2. Y"], ["md"], ["sel"]], "expect": ["* 1. X\n  2. Yab", [11, 11]]}
{"name": "o4", "ops": [["new", "* ab"], ["select", 4], ["paste", "1. X\n2. Y"], ["md"], ["sel"]], "expect": ["* aX\n* Yb", [10, 10]]}
{"name": "o5", "ops": [["new", "* ab"], ["select", 5], ["paste", "1. X\n2. Y"], ["md"], ["sel"]], "expect": ["* abX\n* Y", [11, 11]]}
{"name": "p1", "ops": [["new", "ab"], ["select", 1], ["paste", "* X\n* Y"], ["md"], ["sel"]], "expect": ["* X\n* Yab", [9, 9]]}
{"name": "p2", "ops": [["new", "ab"], ["select", 2], ["paste", "* X\n* Y"], ["md"], ["sel"]], "expect": ["aX\n\n* Yb", [8, 8]]}
{"name": "p3", "ops": [["new", "ab"], ["select", 3], ["paste", "* X\n* Y"], ["md"], ["sel"]], "expect": ["abX\n\n* Y", [9, 9]]}
{"name": "e1", "ops": [["new", ""], ["select", 1], ["paste", "* X\n  * Y"], ["md"], ["sel"]], "expect": ["* X\n  * Y", [9, 9]]}
{"name": "q3", "ops": [["new", "> ab"], ["select", 2], ["paste", "> X\n>\n> Y"], ["md"], ["sel"]], "expect": ["> X\n>\n> Yab", [6, 6]]}
{"name": "q4", "ops": [["new", "> ab"], ["select", 3], ["paste", "> X\n>\n> Y"], ["md"], ["sel"]], "expect": ["> aX\n>\n> Yb", [7, 7]]}
{"name": "q5", "ops": [["new", "> ab"], ["select", 4], ["paste", "> X\n>\n> Y"], ["md"], ["sel"]], "expect": ["> abX\n>\n> Y", [8, 8]]}
{"name": "l3", "ops": [["new", "* ab"], ["select", 3], ["paste", "X\n\nY"], ["md"], ["sel"]], "expect": ["* X\n\n  Yab", [7, 7]]}
{"name": "l5", "ops": [["new", "* ab"], ["select", 5], ["paste", "X\n\nY"], ["md"], ["sel"]], "expect": ["* abX\n\n  Y", [9, 9]]}
{"name": "hr2", "ops": [["new", "ab"], ["select", 2], ["paste", "---"], ["md"], ["sel"]], "expect": ["a\n\n---\n\nb", [5, 5]]}
{"name": "hr1", "ops": [["new", "ab"], ["select", 1], ["paste", "---"], ["md"], ["sel"]], "expect": ["---\n\nab", [2, 2]]}
{"name": "hr3", "ops": [["new", "ab"], ["select", 3], ["paste", "---"], ["md"], ["sel"]], "expect": ["ab\n\n---", [4, 5]]}
{"name": "hre", "ops": [["new", ""], ["select", 1], ["paste", "---"], ["md"], ["sel"]], "expect": ["---", [0, 1]]}
{"name": "hrl", "ops": [["new", "* ab"], ["select", 4], ["paste", "---"], ["md"], ["sel"]], "expect": ["* a\n\n  ---\n\n  b", [7, 7]]}
{"name": "h3", "ops": [["new", "* ab"], ["select", 4], ["paste", "# H"], ["md"], ["sel"]], "expect": ["* aHb", [5, 5]]}
{"name": "hp", "ops": [["new", "ab"], ["select", 2], ["paste", "# H"], ["md"], ["sel"]], "expect": ["aHb", [3, 3]]}
{"name": "hpe", "ops": [["new", "ab"], ["select", 3], ["paste", "# H"], ["md"], ["sel"]], "expect": ["abH", [4, 4]]}
{"name": "ce", "ops": [["new", "ab"], ["select", 3], ["paste", "```\nx\n```"], ["md"], ["sel"]], "expect": ["abx", [4, 4]]}
{"name": "c1", "ops": [["new", "ab"], ["select", 1], ["paste", "```\nx\n```"], ["md"], ["sel"]], "expect": ["```\nxab\n```", [2, 2]]}
{"name": "bs2_quote_next", "ops": [["new", "> a\n\nb\n\n> c"], ["selb", [1, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["> a\n>\n> b\n>\n> c", [5, 5]]}
{"name": "bs2_list_next", "ops": [["new", "* a\n\nb\n\n* c"], ["selb", [1, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* a\n* b\n* c", [8, 8]]}
{"name": "bs2_list_next_ord", "ops": [["new", "* a\n\nb\n\n1. c"], ["selb", [1, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* a\n* b\n\n1. c", [8, 8]]}
{"name": "bs2_heading_after_list", "ops": [["new", "* a\n\n# b"], ["selb", [1, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* a\n\nb", [8, 8]]}
{"name": "bs2_code_after_quote", "ops": [["new", "> a\n\n```\nb\n```"], ["selb", [1, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["> a\n\nb", [6, 6]]}
{"name": "bs2_list_after_quote", "ops": [["new", "> a\n\n* b\n* c"], ["selb", [1, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["> a\n>\n> * b\n> * c", [7, 7]]}
{"name": "bs2_lists", "ops": [["new", "* a\n\n1. b\n2. c"], ["selb", [1, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* a\n* b\n* c", [8, 8]]}
{"name": "bs2_quote_after_list", "ops": [["new", "* a\n\n> b"], ["selb", [1, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* a\n* > b", [9, 9]]}
{"name": "bs2_para_in_item_after_quote", "ops": [["new", "* > a\n\n  b"], ["selb", [1, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* > a\n  >\n  > b", [7, 7]]}
{"name": "bs2_empty_after_list", "ops": [["new", "* a\n\nb"], ["selb", [1, 0]], ["press", "Backspace"], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* a\n\n  b", [6, 6]]}
{"name": "bs2_ord_after", "ops": [["new", "3. a\n\nb"], ["selb", [1, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["3. a\n4. b", [8, 8]]}
{"name": "p2_h_start", "ops": [["new", "ab"], ["select", 1], ["paste", "# H", null, false], ["md"], ["sel"]], "expect": ["# Hab", [2, 2]]}
{"name": "p2_q_start", "ops": [["new", "ab"], ["select", 1], ["paste", "> q", null, false], ["md"], ["sel"]], "expect": ["qab", [2, 2]]}
{"name": "p2_h_start_li", "ops": [["new", "* ab"], ["select", 3], ["paste", "# H", null, false], ["md"], ["sel"]], "expect": ["* # Hab", [4, 4]]}
{"name": "p2_code_start_li", "ops": [["new", "* ab"], ["select", 3], ["paste", "```\nx\n```", null, false], ["md"], ["sel"]], "expect": ["* ```\n  xab\n  ```", [4, 4]]}
{"name": "p2_two_start", "ops": [["new", "# ab"], ["select", 1], ["paste", "x\n\ny", null, false], ["md"], ["sel"]], "expect": ["# x\n\nyab", [5, 5]]}
{"name": "p2_list_end_next", "ops": [["new", "ab\n\nc"], ["select", 3], ["paste", "a\nb", "rs", false], ["md"], ["sel"]], "expect": ["ab\n\n```rs\na\nb\n```\n\nc", [10, 10]]}
{"name": "p2_quote_mid_q", "ops": [["new", "> ab"], ["select", 3], ["paste", "> x", null, false], ["md"], ["sel"]], "expect": ["> axb", [4, 4]]}
{"name": "p2_list_in_quote", "ops": [["new", "> ab"], ["select", 3], ["paste", "* x\n* y", null, false], ["md"], ["sel"]], "expect": ["> ax\n>\n> * yb", [9, 9]]}
{"name": "p2_empty_heading", "ops": [["new", "# x\n\n"], ["selb", [1, 0]], ["paste", "* a\n* b", null, false], ["md"], ["sel"]], "expect": ["# x\n\n* a\n* b", [12, 12]]}
{"name": "c2_sel_in_code_in_list", "ops": [["new", "* ```\n  abc\n  ```"], ["selb", [0, 1], [0, 2]], ["copy"], ["md"], ["sel"]], "expect": ["* ```\n  b\n  ```", "* ```\n  abc\n  ```", [4, 5]]}
{"name": "c2_li_whole", "ops": [["new", "* a\n* b"], ["selb", [0, 0], [1, 1]], ["copy"], ["md"], ["sel"]], "expect": ["* a\n* b", "* a\n* b", [3, 9]]}
{"name": "c2_two_quotes_text", "ops": [["new", "> ab\n\nc"], ["selb", [0, 1], [1, 1]], ["copy"], ["md"], ["sel"]], "expect": ["> b\n\nc", "> ab\n\nc", [3, 8]]}
{"name": "x2_cut_word_li", "ops": [["new", "* abc def"], ["select", 5, 8], ["cut"], ["md"], ["sel"]], "expect": ["* c d", "* abef", [5, 5]]}
{"name": "x2_cut_heading_word", "ops": [["new", "# abc"], ["select", 2, 4], ["cut"], ["md"], ["sel"]], "expect": ["# bc", "# a", [2, 2]]}
{"name": "rule_mid_undo", "ops": [["new", "x\n\ny"], ["select", 1], ["type", "# "], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["\\# x\n\ny", [3, 3]]}
{"name": "rule_mid_undo_q", "ops": [["new", "x\n\ny"], ["select", 1], ["type", "> "], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["\\> x\n\ny", [3, 3]]}
{"name": "rule_mid_undo_fence", "ops": [["new", "x\n\ny"], ["select", 1], ["type", "```ts "], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["\\`\\`\\`ts x\n\ny", [7, 7]]}
{"name": "rule_end_then", "ops": [["new", ""], ["type", "- "], ["type", "a"], ["press", "Backspace"], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["", [1, 1]]}
{"name": "p3_hr_last_mid", "ops": [["new", "ab"], ["select", 2], ["paste", "x\n\n---", null, false], ["md"], ["sel"]], "expect": ["ax\n\n---\n\nb", [6, 6]]}
{"name": "p3_hr_first_mid", "ops": [["new", "ab"], ["select", 2], ["paste", "---\n\nx", null, false], ["md"], ["sel"]], "expect": ["a\n\n---\n\nxb", [6, 6]]}
{"name": "p3_hr_first_end", "ops": [["new", "ab"], ["select", 3], ["paste", "---\n\nx", null, false], ["md"], ["sel"]], "expect": ["ab\n\n---\n\nx", [7, 7]]}
{"name": "p3_hr_mid3", "ops": [["new", "ab"], ["select", 2], ["paste", "x\n\n---\n\ny", null, false], ["md"], ["sel"]], "expect": ["ax\n\n---\n\nyb", [7, 7]]}
{"name": "p3_hr_li", "ops": [["new", "* ab"], ["select", 4], ["paste", "x\n\n---", null, false], ["md"], ["sel"]], "expect": ["* ax\n\n  ---\n\n  b", [8, 8]]}
{"name": "rt2_0", "ops": [["rt", "**bold *both* bold**"]], "expect": ["**bold *both* bold**"]}
{"name": "ll2_0", "ops": [["lossless", "**bold *both* bold**"]], "expect": [true]}
{"name": "rt2_1", "ops": [["rt", "*em **strong** em* tail"]], "expect": ["*em **strong** em* tail"]}
{"name": "ll2_1", "ops": [["lossless", "*em **strong** em* tail"]], "expect": [true]}
{"name": "rt2_2", "ops": [["rt", "a **b** c"]], "expect": ["a **b** c"]}
{"name": "ll2_2", "ops": [["lossless", "a **b** c"]], "expect": [true]}
{"name": "rt2_3", "ops": [["rt", "**a**b"]], "expect": ["**a**b"]}
{"name": "ll2_3", "ops": [["lossless", "**a**b"]], "expect": [true]}
{"name": "rt2_4", "ops": [["rt", "a*b*c"]], "expect": ["a*b*c"]}
{"name": "ll2_4", "ops": [["lossless", "a*b*c"]], "expect": [true]}
{"name": "rt2_5", "ops": [["rt", "**  spaced  **"]], "expect": ["\\*\\*  spaced  \\*\\*"]}
{"name": "ll2_5", "ops": [["lossless", "**  spaced  **"]], "expect": [true]}
{"name": "rt2_6", "ops": [["rt", "[a **b**](u) c"]], "expect": ["[a **b**](u) c"]}
{"name": "ll2_6", "ops": [["lossless", "[a **b**](u) c"]], "expect": [true]}
{"name": "rt2_7", "ops": [["rt", "[`c`](u)"]], "expect": ["[`c`](u)"]}
{"name": "ll2_7", "ops": [["lossless", "[`c`](u)"]], "expect": [true]}
{"name": "rt2_8", "ops": [["rt", "~~a **b** c~~"]], "expect": ["~~a **b** c~~"]}
{"name": "ll2_8", "ops": [["lossless", "~~a **b** c~~"]], "expect": [true]}
{"name": "rt2_9", "ops": [["rt", "`a` `b`"]], "expect": ["`a` `b`"]}
{"name": "ll2_9", "ops": [["lossless", "`a` `b`"]], "expect": [true]}
{"name": "rt2_10", "ops": [["rt", "``a``"]], "expect": ["`a`"]}
{"name": "ll2_10", "ops": [["lossless", "``a``"]], "expect": [true]}
{"name": "rt2_11", "ops": [["rt", "` a `"]], "expect": ["`a`"]}
{"name": "ll2_11", "ops": [["lossless", "` a `"]], "expect": [true]}
{"name": "rt2_12", "ops": [["rt", "`  `"]], "expect": ["`  `"]}
{"name": "ll2_12", "ops": [["lossless", "`  `"]], "expect": [true]}
{"name": "rt2_13", "ops": [["rt", "[](u)"]], "expect": [""]}
{"name": "ll2_13", "ops": [["lossless", "[](u)"]], "expect": [false]}
{"name": "rt2_14", "ops": [["rt", "[a](<u v>)"]], "expect": ["[a](u%20v)"]}
{"name": "ll2_14", "ops": [["lossless", "[a](<u v>)"]], "expect": [true]}
{"name": "rt2_15", "ops": [["rt", "[a](u 'single')"]], "expect": ["[a](u \"single\")"]}
{"name": "ll2_15", "ops": [["lossless", "[a](u 'single')"]], "expect": [true]}
{"name": "rt2_16", "ops": [["rt", "[a](u (paren))"]], "expect": ["[a](u \"paren\")"]}
{"name": "ll2_16", "ops": [["lossless", "[a](u (paren))"]], "expect": [true]}
{"name": "rt2_17", "ops": [["rt", "<mailto:a@b.c>"]], "expect": ["<mailto:a@b.c>"]}
{"name": "ll2_17", "ops": [["lossless", "<mailto:a@b.c>"]], "expect": [true]}
{"name": "rt2_18", "ops": [["rt", "http://bare.test"]], "expect": ["http://bare.test"]}
{"name": "ll2_18", "ops": [["lossless", "http://bare.test"]], "expect": [true]}
{"name": "rt2_19", "ops": [["rt", "a\\_b"]], "expect": ["a_b"]}
{"name": "ll2_19", "ops": [["lossless", "a\\_b"]], "expect": [true]}
{"name": "rt2_20", "ops": [["rt", "foo_bar_baz"]], "expect": ["foo_bar_baz"]}
{"name": "ll2_20", "ops": [["lossless", "foo_bar_baz"]], "expect": [true]}
{"name": "rt2_21", "ops": [["rt", "_a_b"]], "expect": ["\\_a_b"]}
{"name": "ll2_21", "ops": [["lossless", "_a_b"]], "expect": [true]}
{"name": "rt2_22", "ops": [["rt", "*a*b"]], "expect": ["*a*b"]}
{"name": "ll2_22", "ops": [["lossless", "*a*b"]], "expect": [true]}
{"name": "rt2_23", "ops": [["rt", "1. a\n\n   b\n2. c"]], "expect": ["1. a\n\n   b\n\n2. c"]}
{"name": "ll2_23", "ops": [["lossless", "1. a\n\n   b\n2. c"]], "expect": [true]}
{"name": "rt2_24", "ops": [["rt", "* a\n    * b\n        * c"]], "expect": ["* a\n  * b\n    * c"]}
{"name": "ll2_24", "ops": [["lossless", "* a\n    * b\n        * c"]], "expect": [true]}
{"name": "rt2_25", "ops": [["rt", "- [ ] a\n  - [x] b"]], "expect": ["* [ ] a\n  * [x] b"]}
{"name": "ll2_25", "ops": [["lossless", "- [ ] a\n  - [x] b"]], "expect": [true]}
{"name": "rt2_26", "ops": [["rt", "> # h\n> text"]], "expect": ["> # h\n>\n> text"]}
{"name": "ll2_26", "ops": [["lossless", "> # h\n> text"]], "expect": [true]}
{"name": "rt2_27", "ops": [["rt", "> 1. a\n> 2. b"]], "expect": ["> 1. a\n> 2. b"]}
{"name": "ll2_27", "ops": [["lossless", "> 1. a\n> 2. b"]], "expect": [true]}
{"name": "rt2_28", "ops": [["rt", "* a\n\n  > q\n\n* b"]], "expect": ["* a\n\n  > q\n\n* b"]}
{"name": "ll2_28", "ops": [["lossless", "* a\n\n  > q\n\n* b"]], "expect": [true]}
{"name": "rt2_29", "ops": [["rt", "```\n```"]], "expect": ["```\n\n```"]}
{"name": "ll2_29", "ops": [["lossless", "```\n```"]], "expect": [false]}
{"name": "rt2_30", "ops": [["rt", "```\n\n\n```"]], "expect": ["```\n\n\n```"]}
{"name": "ll2_30", "ops": [["lossless", "```\n\n\n```"]], "expect": [true]}
{"name": "rt2_31", "ops": [["rt", "~~~\ntilde\n~~~"]], "expect": ["```\ntilde\n```"]}
{"name": "ll2_31", "ops": [["lossless", "~~~\ntilde\n~~~"]], "expect": [true]}
{"name": "rt2_32", "ops": [["rt", "```ts\na ``` b\n```"]], "expect": ["````ts\na ``` b\n````"]}
{"name": "ll2_32", "ops": [["lossless", "```ts\na ``` b\n```"]], "expect": [true]}
{"name": "rt2_33", "ops": [["rt", "line1\nline2\nline3"]], "expect": ["line1\\\nline2\\\nline3"]}
{"name": "ll2_33", "ops": [["lossless", "line1\nline2\nline3"]], "expect": [true]}
{"name": "rt2_34", "ops": [["rt", "a  \n  b"]], "expect": ["a\\\nb"]}
{"name": "ll2_34", "ops": [["lossless", "a  \n  b"]], "expect": [true]}
{"name": "rt2_35", "ops": [["rt", "*a\nb*"]], "expect": ["*a\\\nb*"]}
{"name": "ll2_35", "ops": [["lossless", "*a\nb*"]], "expect": [true]}
{"name": "rt2_36", "ops": [["rt", "**a\nb**"]], "expect": ["**a\\\nb**"]}
{"name": "ll2_36", "ops": [["lossless", "**a\nb**"]], "expect": [true]}
{"name": "rt2_37", "ops": [["rt", "[a\nb](u)"]], "expect": ["[a\\\nb](u)"]}
{"name": "ll2_37", "ops": [["lossless", "[a\nb](u)"]], "expect": [true]}
{"name": "rt2_38", "ops": [["rt", "100. x"]], "expect": ["100. x"]}
{"name": "ll2_38", "ops": [["lossless", "100. x"]], "expect": [true]}
{"name": "rt2_39", "ops": [["rt", "9. a\n10. b"]], "expect": [" 9. a\n10. b"]}
{"name": "ll2_39", "ops": [["lossless", "9. a\n10. b"]], "expect": [true]}
{"name": "rt2_40", "ops": [["rt", "0. zero"]], "expect": ["1. zero"]}
{"name": "ll2_40", "ops": [["lossless", "0. zero"]], "expect": [false]}
{"name": "rt2_41", "ops": [["rt", "1. a\n1. b\n1. c"]], "expect": ["1. a\n2. b\n3. c"]}
{"name": "ll2_41", "ops": [["lossless", "1. a\n1. b\n1. c"]], "expect": [true]}
{"name": "rt2_42", "ops": [["rt", "-1. no"]], "expect": ["\\-1. no"]}
{"name": "ll2_42", "ops": [["lossless", "-1. no"]], "expect": [true]}
{"name": "rt2_43", "ops": [["rt", "+ a\n+ b"]], "expect": ["* a\n* b"]}
{"name": "ll2_43", "ops": [["lossless", "+ a\n+ b"]], "expect": [true]}
{"name": "rt2_44", "ops": [["rt", "* a\n- b"]], "expect": ["* a\n\n\n* b"]}
{"name": "ll2_44", "ops": [["lossless", "* a\n- b"]], "expect": [false]}
{"name": "rt2_45", "ops": [["rt", "text\n* list"]], "expect": ["text\n\n* list"]}
{"name": "ll2_45", "ops": [["lossless", "text\n* list"]], "expect": [true]}
{"name": "rt2_46", "ops": [["rt", "text\n1. list"]], "expect": ["text\n\n1. list"]}
{"name": "ll2_46", "ops": [["lossless", "text\n1. list"]], "expect": [true]}
{"name": "rt2_47", "ops": [["rt", "text\n> q"]], "expect": ["text\n\n> q"]}
{"name": "ll2_47", "ops": [["lossless", "text\n> q"]], "expect": [true]}
{"name": "rt2_48", "ops": [["rt", "# a #"]], "expect": ["# a"]}
{"name": "ll2_48", "ops": [["lossless", "# a #"]], "expect": [true]}
{"name": "rt2_49", "ops": [["rt", "#  spaced"]], "expect": ["# spaced"]}
{"name": "ll2_49", "ops": [["lossless", "#  spaced"]], "expect": [true]}
{"name": "rt2_50", "ops": [["rt", "\\* not list"]], "expect": ["\\* not list"]}
{"name": "ll2_50", "ops": [["lossless", "\\* not list"]], "expect": [true]}
{"name": "rt2_51", "ops": [["rt", "\\- not"]], "expect": ["\\- not"]}
{"name": "ll2_51", "ops": [["lossless", "\\- not"]], "expect": [true]}
{"name": "rt2_52", "ops": [["rt", "\\+ plus"]], "expect": ["\\+ plus"]}
{"name": "ll2_52", "ops": [["lossless", "\\+ plus"]], "expect": [true]}
{"name": "rt2_53", "ops": [["rt", "\\> not"]], "expect": ["\\> not"]}
{"name": "ll2_53", "ops": [["lossless", "\\> not"]], "expect": [true]}
{"name": "rt2_54", "ops": [["rt", "a\n\n\\# b"]], "expect": ["a\n\n\\# b"]}
{"name": "ll2_54", "ops": [["lossless", "a\n\n\\# b"]], "expect": [true]}
{"name": "rt2_55", "ops": [["rt", "\\\\"]], "expect": ["\\\\"]}
{"name": "ll2_55", "ops": [["lossless", "\\\\"]], "expect": [true]}
{"name": "rt2_56", "ops": [["rt", "a\\\\b"]], "expect": ["a\\\\b"]}
{"name": "ll2_56", "ops": [["lossless", "a\\\\b"]], "expect": [true]}
{"name": "rt2_57", "ops": [["rt", "&lt;tag&gt;"]], "expect": ["<tag>"]}
{"name": "ll2_57", "ops": [["lossless", "&lt;tag&gt;"]], "expect": [false]}
{"name": "rt2_58", "ops": [["rt", "&#35;"]], "expect": ["\\#"]}
{"name": "ll2_58", "ops": [["lossless", "&#35;"]], "expect": [true]}
{"name": "rt2_59", "ops": [["rt", " nbsp"]], "expect": [" nbsp"]}
{"name": "ll2_59", "ops": [["lossless", " nbsp"]], "expect": [true]}
{"name": "rt2_60", "ops": [["rt", "a b"]], "expect": ["a b"]}
{"name": "ll2_60", "ops": [["lossless", "a b"]], "expect": [true]}
{"name": "rt2_61", "ops": [["rt", "em—dash"]], "expect": ["em—dash"]}
{"name": "ll2_61", "ops": [["lossless", "em—dash"]], "expect": [true]}
{"name": "rt2_62", "ops": [["rt", "@user"]], "expect": ["@user"]}
{"name": "ll2_62", "ops": [["lossless", "@user"]], "expect": [true]}
{"name": "rt2_63", "ops": [["rt", "x * y"]], "expect": ["x \\* y"]}
{"name": "ll2_63", "ops": [["lossless", "x * y"]], "expect": [true]}
{"name": "rt2_64", "ops": [["rt", "x _ y"]], "expect": ["x \\_ y"]}
{"name": "ll2_64", "ops": [["lossless", "x _ y"]], "expect": [true]}
{"name": "rt2_65", "ops": [["rt", "snake_case_name"]], "expect": ["snake_case_name"]}
{"name": "ll2_65", "ops": [["lossless", "snake_case_name"]], "expect": [true]}
{"name": "rt2_66", "ops": [["rt", "__init__"]], "expect": ["**init**"]}
{"name": "ll2_66", "ops": [["lossless", "__init__"]], "expect": [true]}
{"name": "rt2_67", "ops": [["rt", "*"]], "expect": ["* "]}
{"name": "ll2_67", "ops": [["lossless", "*"]], "expect": [true]}
{"name": "rt2_68", "ops": [["rt", "a [b] c"]], "expect": ["a \\[b\\] c"]}
{"name": "ll2_68", "ops": [["lossless", "a [b] c"]], "expect": [true]}
{"name": "rt2_69", "ops": [["rt", "[b]"]], "expect": ["\\[b\\]"]}
{"name": "ll2_69", "ops": [["lossless", "[b]"]], "expect": [true]}
{"name": "rt2_70", "ops": [["rt", "![alt](src \"t\")"]], "expect": ["\\![alt](src \"t\")"]}
{"name": "ll2_70", "ops": [["lossless", "![alt](src \"t\")"]], "expect": [false]}
{"name": "rt2_71", "ops": [["rt", "a\tb\tc"]], "expect": ["a\tb\tc"]}
{"name": "ll2_71", "ops": [["lossless", "a\tb\tc"]], "expect": [true]}
{"name": "rt2_72", "ops": [["rt", "<div>\nblock\n</div>"]], "expect": ["<div>\\\nblock\\\n</div>"]}
{"name": "ll2_72", "ops": [["lossless", "<div>\nblock\n</div>"]], "expect": [false]}
{"name": "rt2_73", "ops": [["rt", "*a* *b*"]], "expect": ["*a* *b*"]}
{"name": "ll2_73", "ops": [["lossless", "*a* *b*"]], "expect": [true]}
{"name": "rt2_74", "ops": [["rt", "***a*** b"]], "expect": ["***a*** b"]}
{"name": "ll2_74", "ops": [["lossless", "***a*** b"]], "expect": [true]}
{"name": "rt2_75", "ops": [["rt", "**a** **b**"]], "expect": ["**a** **b**"]}
{"name": "ll2_75", "ops": [["lossless", "**a** **b**"]], "expect": [true]}
{"name": "rt2_76", "ops": [["rt", "~a~"]], "expect": ["\\~a\\~"]}
{"name": "ll2_76", "ops": [["lossless", "~a~"]], "expect": [true]}
{"name": "rt2_77", "ops": [["rt", "~~~a~~~"]], "expect": ["```a~~~\n\n```"]}
{"name": "ll2_77", "ops": [["lossless", "~~~a~~~"]], "expect": [false]}
{"name": "rt2_78", "ops": [["rt", "a~~b~~c"]], "expect": ["a~~b~~c"]}
{"name": "ll2_78", "ops": [["lossless", "a~~b~~c"]], "expect": [true]}
{"name": "rt2_79", "ops": [["rt", "`a\nb`"]], "expect": ["`a b`"]}
{"name": "ll2_79", "ops": [["lossless", "`a\nb`"]], "expect": [true]}
{"name": "rt2_80", "ops": [["rt", "  \n  "]], "expect": [""]}
{"name": "ll2_80", "ops": [["lossless", "  \n  "]], "expect": [true]}
{"name": "rt2_81", "ops": [["rt", "\n\n\nx\n\n\n"]], "expect": ["x"]}
{"name": "ll2_81", "ops": [["lossless", "\n\n\nx\n\n\n"]], "expect": [true]}
{"name": "ty2_strike_mid", "ops": [["new", "", null], ["type", "a ~~b~~ c"], ["md"], ["sel"]], "expect": ["a ~~b~~ c", [6, 6]]}
{"name": "ty2_bold_em", "ops": [["new", "", null], ["type", "***x***"], ["md"], ["sel"]], "expect": ["***x***", [2, 2]]}
{"name": "ty2_em_us", "ops": [["new", "", null], ["type", "_x_"], ["md"], ["sel"]], "expect": ["\\_x\\_", [4, 4]]}
{"name": "ty2_ord10", "ops": [["new", "", null], ["type", "10. x"], ["md"], ["sel"]], "expect": ["10. x", [4, 4]]}
{"name": "ty2_ord0", "ops": [["new", "", null], ["type", "0. x"], ["md"], ["sel"]], "expect": ["0. x", [4, 4]]}
{"name": "ty2_dashdash", "ops": [["new", "", null], ["type", "-- x"], ["md"], ["sel"]], "expect": ["\\-- x", [5, 5]]}
{"name": "ty2_quote_list", "ops": [["new", "", null], ["type", "> 1. x"], ["md"], ["sel"]], "expect": ["> 1. x", [5, 5]]}
{"name": "ty2_code_in_bold", "ops": [["new", "", null], ["type", "**`c`**"], ["md"], ["sel"]], "expect": ["**`c`**", [2, 2]]}
{"name": "ty2_two_codes", "ops": [["new", "", null], ["type", "`a` and `b`"], ["md"], ["sel"]], "expect": ["`a` and `b`", [8, 8]]}
{"name": "ty2_fence_plus", "ops": [["new", "", null], ["type", "```c++ x"], ["md"], ["sel"]], "expect": ["```c++\nx\n```", [2, 2]]}
{"name": "ty2_fence_bad", "ops": [["new", "", null], ["type", "```a.b x"], ["md"], ["sel"]], "expect": ["\\`\\`\\`a.b x", [9, 9]]}
{"name": "ty2_h_in_li", "ops": [["new", "", null], ["type", "- # x"], ["md"], ["sel"]], "expect": ["* # x", [4, 4]]}
{"name": "ty2_space_star", "ops": [["new", "", null], ["type", "* * x"], ["md"], ["sel"]], "expect": ["* * x", [6, 6]]}
{"name": "ty2_em_end_space", "ops": [["new", "", null], ["type", "*a *"], ["md"], ["sel"]], "expect": ["\\*a \\*", [5, 5]]}
{"name": "ty2_mid_word_em", "ops": [["new", "", null], ["type", "a*b*"], ["md"], ["sel"]], "expect": ["a*b*", [3, 3]]}
{"name": "ty2_bold_then_type", "ops": [["new", "", null], ["type", "**b**c"], ["md"], ["sel"]], "expect": ["**b**c", [3, 3]]}
{"name": "ty2_link_text", "ops": [["new", "", null], ["type", "[a](b)"], ["md"], ["sel"]], "expect": ["\\[a\\](b)", [7, 7]]}
{"name": "ty2_li_enter_enter", "ops": [["new", ""], ["type", "- a"], ["press", "Enter"], ["press", "Enter"], ["type", "b"], ["md"], ["sel"]], "expect": ["* a\n\nb", [9, 9]]}
{"name": "ty2_quote_enter_enter", "ops": [["new", ""], ["type", "> a"], ["press", "Enter"], ["press", "Enter"], ["type", "b"], ["md"], ["sel"]], "expect": ["> a\n\nb", [7, 7]]}
{"name": "ty2_nested_list", "ops": [["new", ""], ["type", "- a"], ["press", "Enter"], ["press", "Tab"], ["type", "b"], ["press", "Enter"], ["press", "Enter"], ["type", "c"], ["md"], ["sel"]], "expect": ["* a\n  * b\n* c", [16, 16]]}
{"name": "ty2_code_enter_shift", "ops": [["new", ""], ["type", "```js "], ["type", "x"], ["press", "Enter", {"shiftKey": true}], ["type", "y"], ["md"], ["sel"]], "expect": ["```js\nx\n```\n\ny", [5, 5]]}
{"name": "ty2_hardbreak_type", "ops": [["new", ""], ["type", "a"], ["press", "Enter", {"shiftKey": true}], ["type", "b"], ["md"]], "expect": ["a\\\nb"]}
{"name": "ty2_stored_bold_rule", "ops": [["new", ""], ["type", "**a**"], ["type", " b"], ["md"]], "expect": ["**a** b"]}
{"name": "ty2_ord_join_3", "ops": [["new", ""], ["type", "1. a"], ["press", "Enter"], ["type", "b"], ["press", "Enter"], ["press", "Enter"], ["type", "3. c"], ["md"]], "expect": ["1. a\n2. b\n3. c"]}
{"name": "rt3_0", "ops": [["rt", "[a](http://x.test/ü)"]], "expect": ["[a](http://x.test/%C3%BC)"]}
{"name": "ll3_0", "ops": [["lossless", "[a](http://x.test/ü)"]], "expect": [true]}
{"name": "rt3_1", "ops": [["rt", "[a](javascript:alert(1))"]], "expect": ["\\[a\\](javascript:alert(1))"]}
{"name": "ll3_1", "ops": [["lossless", "[a](javascript:alert(1))"]], "expect": [true]}
{"name": "rt3_2", "ops": [["rt", "<javascript:x>"]], "expect": ["<javascript:x>"]}
{"name": "ll3_2", "ops": [["lossless", "<javascript:x>"]], "expect": [true]}
{"name": "rt3_3", "ops": [["rt", "<a@b.c>"]], "expect": ["[a@b.c](mailto:a@b.c)"]}
{"name": "ll3_3", "ops": [["lossless", "<a@b.c>"]], "expect": [true]}
{"name": "rt3_4", "ops": [["rt", "[a](data:image/png;base64,AAA)"]], "expect": ["[a](data:image/png;base64,AAA)"]}
{"name": "ll3_4", "ops": [["lossless", "[a](data:image/png;base64,AAA)"]], "expect": [true]}
{"name": "rt3_5", "ops": [["rt", "[a](data:text/html,x)"]], "expect": ["\\[a\\](data:text/html,x)"]}
{"name": "ll3_5", "ops": [["lossless", "[a](data:text/html,x)"]], "expect": [true]}
{"name": "rt3_6", "ops": [["rt", "[a](a%20b)"]], "expect": ["[a](a%20b)"]}
{"name": "ll3_6", "ops": [["lossless", "[a](a%20b)"]], "expect": [true]}
{"name": "rt3_7", "ops": [["rt", "[a](a%zz)"]], "expect": ["[a](a%25zz)"]}
{"name": "ll3_7", "ops": [["lossless", "[a](a%zz)"]], "expect": [true]}
{"name": "rt3_8", "ops": [["rt", "<http://x.test/a|b>"]], "expect": ["[http://x.test/a|b](http://x.test/a%7Cb)"]}
{"name": "ll3_8", "ops": [["lossless", "<http://x.test/a|b>"]], "expect": [true]}
{"name": "rt3_9", "ops": [["rt", "[a](http://x.test/[x])"]], "expect": ["[a](http://x.test/%5Bx%5D)"]}
{"name": "ll3_9", "ops": [["lossless", "[a](http://x.test/[x])"]], "expect": [true]}
{"name": "rt3_10", "ops": [["rt", "[**b**](javascript:x) c"]], "expect": ["\\[**b**\\](javascript:x) c"]}
{"name": "ll3_10", "ops": [["lossless", "[**b**](javascript:x) c"]], "expect": [true]}
{"name": "rt3_11", "ops": [["rt", "x [a](u) y [b](javascript:z)"]], "expect": ["x [a](u) y \\[b\\](javascript:z)"]}
{"name": "ll3_11", "ops": [["lossless", "x [a](u) y [b](javascript:z)"]], "expect": [true]}
{"name": "rt3_12", "ops": [["rt", "0. a\n1. b"]], "expect": ["1. a\n2. b"]}
{"name": "ll3_12", "ops": [["lossless", "0. a\n1. b"]], "expect": [false]}
{"name": "rt3_13", "ops": [["rt", "~a~ and ~~b~~"]], "expect": ["\\~a\\~ and ~~b~~"]}
{"name": "ll3_13", "ops": [["lossless", "~a~ and ~~b~~"]], "expect": [true]}
{"name": "rt3_14", "ops": [["rt", "a~b~c"]], "expect": ["a\\~b\\~c"]}
{"name": "ll3_14", "ops": [["lossless", "a~b~c"]], "expect": [true]}
{"name": "k_tab3", "ops": [["new", "* a\n  * b\n  * c"], ["selb", [2, 1]], ["press", "Tab"], ["md"], ["sel"]], "expect": ["* a\n  * b\n    * c", [14, 14]]}
{"name": "k_stab3", "ops": [["new", "* a\n  * b\n    * c"], ["selb", [2, 1]], ["press", "Tab", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["* a\n  * b\n  * c", [14, 14]]}
{"name": "k_stab_task_out", "ops": [["new", "* [x] a\n* b"], ["selb", [0, 1]], ["press", "Tab", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["a\n\n* b", [2, 2]]}
{"name": "k_tab_ord_nested", "ops": [["new", "1. a\n2. b\n3. c"], ["selb", [2, 0]], ["press", "Tab"], ["press", "Tab"], ["md"], ["sel"]], "expect": ["1. a\n2. b\n   1. c", [13, 13]]}
{"name": "k_stab_ord_mid", "ops": [["new", "1. a\n   1. b\n   2. c\n2. d"], ["selb", [1, 0]], ["press", "Tab", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["1. a\n2. b\n   1. c\n3. d", [8, 8]]}
{"name": "k_en_nested_quote", "ops": [["new", "> > a"], ["selb", [0, 1]], ["press", "Enter"], ["press", "Enter"], ["press", "Enter"], ["md"], ["sel"]], "expect": ["> > a", [8, 8]]}
{"name": "k_en_li_in_quote", "ops": [["new", "> * a"], ["selb", [0, 1]], ["press", "Enter"], ["press", "Enter"], ["md"], ["sel"]], "expect": ["> * a", [9, 9]]}
{"name": "k_en_li_para_in_item", "ops": [["new", "* a\n\n  b"], ["selb", [1, 1]], ["press", "Enter"], ["press", "Enter"], ["md"], ["sel"]], "expect": ["* a\n\n  b", [11, 11]]}
{"name": "k_bs_nested_li_start", "ops": [["new", "* a\n  * b\n  * c"], ["selb", [2, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* a\n  * b\n\n    c", [11, 11]]}
{"name": "k_bs_quote_in_li", "ops": [["new", "* a\n\n  > b"], ["selb", [1, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* a\n\n  b", [6, 6]]}
{"name": "k_bs_li_in_quote", "ops": [["new", "> * a\n> * b"], ["selb", [1, 0]], ["press", "Backspace"], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["> * ab", [5, 5]]}
{"name": "k_bs_after_nested", "ops": [["new", "* a\n  * b\n\nc"], ["selb", [2, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* a\n  * b\n* c", [15, 15]]}
{"name": "k_bs_empty_para_after_list", "ops": [["new", "* a\n\n\n\nc"], ["selb", [1, 0]], ["press", "Backspace"], ["md"], ["sel"]], "expect": ["* a\n* c", [8, 8]]}
{"name": "k_sen_heading", "ops": [["new", "# ab"], ["selb", [0, 1]], ["press", "Enter", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["# a\n\n\\\nb", [5, 5]]}
{"name": "k_sen_code_mid", "ops": [["new", "```\nab\n```\n\nx"], ["selb", [0, 1]], ["press", "Enter", {"shiftKey": true}], ["md"], ["sel"]], "expect": ["```\nab\n```\n\nx", [5, 5]]}
{"name": "k_en_code_end_nonl", "ops": [["new", "```\nab\n```"], ["selb", [0, 2]], ["press", "Enter"], ["md"], ["sel"]], "expect": ["```\nab\n\n```", [4, 4]]}
{"name": "k_leave_code_li", "ops": [["new", "* ```\n  a\n  ```"], ["selb", [0, 1]], ["press", "Enter"], ["press", "Enter"], ["md"], ["sel"]], "expect": ["* ```\n  a\n  ```", [8, 8]]}
{"name": "k_mb_sel_two_blocks", "ops": [["new", "ab\n\ncd"], ["selb", [0, 1], [1, 1]], ["press", "b", {"metaKey": true}], ["md"], ["sel"]], "expect": ["a**b**\n\n**c**d", [2, 6]]}
{"name": "k_mx_strike_off", "ops": [["new", "~~ab~~"], ["selb", [0, 0], [0, 2]], ["press", "x", {"metaKey": true, "shiftKey": true}], ["md"], ["sel"]], "expect": ["ab", [1, 3]]}
{"name": "k_me_mixed", "ops": [["new", "a `b` c"], ["selb", [0, 0], [0, 5]], ["press", "e", {"metaKey": true}], ["md"], ["sel"]], "expect": ["a b c", [1, 6]]}
{"name": "k_up_li_middle", "ops": [["new", "* a"], ["selb", [0, 1]], ["press", "ArrowUp"], ["md"], ["sel"]], "expect": ["* a", [4, 4]]}
{"name": "k_left_code_twice", "ops": [["new", "```\na\n```"], ["selb", [0, 0]], ["press", "ArrowLeft"], ["press", "ArrowLeft"], ["md"], ["sel"]], "expect": ["\n```\na\n```", [1, 1]]}
{"name": "p4_plain_blank_lines", "ops": [["new", ""], ["selb", [0, 0]], ["paste", "a\n\n\nb\n", null, true], ["md"], ["sel"]], "expect": ["a\n\nb", [7, 7]]}
{"name": "p4_plain_into_li", "ops": [["new", "* xy"], ["selb", [0, 1]], ["paste", "a\nb", null, true], ["md"], ["sel"]], "expect": ["* xa\n\n  by", [8, 8]]}
{"name": "p4_code_inline_marks", "ops": [["new", "**x**"], ["selb", [0, 1]], ["paste", "y", "ts", false], ["md"], ["sel"]], "expect": ["**x**`y`", [3, 3]]}
{"name": "p4_url_trim", "ops": [["new", "ab"], ["selb", [0, 0], [0, 2]], ["paste", "  https://x.test  ", null, false], ["md"], ["sel"]], "expect": ["[ab](https://x.test)", [1, 3]]}
{"name": "p4_md_nested_quote", "ops": [["new", ""], ["selb", [0, 0]], ["paste", "> a\n> > b", null, false], ["md"], ["sel"]], "expect": ["a\n\n> b", [6, 6]]}
{"name": "p4_url_in_bold", "ops": [["new", "**ab**"], ["selb", [0, 0], [0, 2]], ["paste", "https://x.test", null, false], ["md"], ["sel"]], "expect": ["**[ab](https://x.test)**", [1, 3]]}
{"name": "p4_code_multi_trailing", "ops": [["new", ""], ["selb", [0, 0]], ["paste", "a\nb\n\n\n", "py", false], ["md"], ["sel"]], "expect": ["```py\na\nb\n```", [4, 4]]}
{"name": "m_type_after_mark_rule", "ops": [["new", ""], ["type", "`a` b"], ["md"]], "expect": ["`a` b"]}
{"name": "m_bold_then_cmd_b", "ops": [["new", ""], ["press", "b", {"metaKey": true}], ["type", "x"], ["press", "b", {"metaKey": true}], ["type", "y"], ["md"]], "expect": ["**x**y"]}
{"name": "q_mid", "ops": [["new", "ab"], ["select", 2], ["paste", "> x\n>\n> y"], ["md"], ["sel"]], "expect": ["ax\n\nyb", [6, 6]]}
{"name": "li_mid_2p", "ops": [["new", "ab"], ["select", 2], ["paste", "* x\n\n  y\n* z"], ["md"], ["sel"]], "expect": ["ax\n\ny\n\n* zb", [11, 11]]}
{"name": "q_empty", "ops": [["new", ""], ["select", 1], ["paste", "> q"], ["md"], ["sel"]], "expect": ["q", [2, 2]]}
{"name": "q_empty2", "ops": [["new", ""], ["select", 1], ["paste", "> a\n>\n> b"], ["md"], ["sel"]], "expect": ["a\n\nb", [5, 5]]}
{"name": "li_empty_2p", "ops": [["new", ""], ["select", 1], ["paste", "* a\n\n  b\n* c"], ["md"], ["sel"]], "expect": ["* a\n\n  b\n\n* c", [12, 12]]}
{"name": "q_in_empty_item", "ops": [["new", "* a\n*"], ["selb", [1, 0]], ["paste", "> q\n>\n> r"], ["md"], ["sel"]], "expect": ["* a\n* q\n\n  r", [12, 12]]}
{"name": "q_start", "ops": [["new", "ab"], ["select", 1], ["paste", "> x\n>\n> y"], ["md"], ["sel"]], "expect": ["x\n\nyab", [5, 5]]}
{"name": "qq_mid", "ops": [["new", "ab"], ["select", 2], ["paste", "> > x\n>\n> y"], ["md"], ["sel"]], "expect": ["ax\n\nyb", [6, 6]]}
{"name": "q_then_p", "ops": [["new", "ab"], ["select", 2], ["paste", "> x\n\ny"], ["md"], ["sel"]], "expect": ["ax\n\nyb", [6, 6]]}
{"name": "q_in_quote_empty", "ops": [["new", "> a\n>\n> "], ["selb", [0, 1]], ["paste", "> x\n> > y"], ["md"], ["sel"]], "expect": ["> ax\n>\n> > y", [8, 8]]}
{"name": "h_empty", "ops": [["new", ""], ["select", 1], ["paste", "# h\n\nx"], ["md"], ["sel"]], "expect": ["# h\n\nx", [5, 5]]}
"########;
