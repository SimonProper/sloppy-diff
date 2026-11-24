//! owner: D5-WP8 — 50 §9.6 `editor.test.ts` #1–13, #18 (headless doc model: type = input rules per char,
//! press = keymap).

use rune::{Key, KeyEvent, Mods};
use sloppy_app::ui::chat::editor::clipboard::{copy_range, paste};
use sloppy_app::ui::chat::editor::doc::{Doc, Kind};
use sloppy_app::ui::chat::editor::keys::{Press, press};
use sloppy_app::ui::chat::editor::markdown::{lossless, parse, serialize};
use sloppy_app::ui::chat::editor::mentions::{insert_mention, mention_at};
use sloppy_app::ui::chat::editor::rules::{type_text, type_with};
use sloppy_chat::{Mention, MentionKind, Mentionable, mentions_for};

/// Types into a field as the old test did, each key through the editor's commands.
struct Field {
    doc: Doc,
    language: Option<String>,
    sent: usize,
}

impl Field {
    fn new(md: &str) -> Field {
        Field {
            doc: Doc::new(md),
            language: None,
            sent: 0,
        }
    }
    fn lang(md: &str, language: &str) -> Field {
        Field {
            language: Some(language.into()),
            ..Field::new(md)
        }
    }
    fn type_(&mut self, s: &str) {
        type_text(&mut self.doc, s, self.language.as_deref());
    }
    fn press_with(&mut self, key: Key, mods: Mods) {
        if press(&mut self.doc, &KeyEvent { key, mods }, self.language.as_deref()) == Press::Send {
            self.sent += 1;
        }
    }
    fn press(&mut self, key: Key) {
        self.press_with(key, Mods::default());
    }
    fn paste(&mut self, text: &str, last_copy: Option<(&str, &str)>) {
        paste(&mut self.doc, text, false, last_copy);
    }
    fn select(&mut self, from: usize, to: usize) {
        self.doc.select(from, to);
    }
    fn copy(&self) -> String {
        copy_range(&self.doc, 0, self.doc.size())
    }
    fn markdown(&self) -> String {
        serialize(&self.doc)
    }
}

fn rt(md: &str) -> String {
    serialize(&parse(md))
}

#[test]
fn g01_markdown_goes_through_unchanged() {
    let fenced = "```ts\nconst a_b = 1\n```";
    assert_eq!(rt(fenced), fenced);
    assert_eq!(rt("snake_case and `code`"), "snake_case and `code`");
    assert_eq!(rt("one\ntwo"), "one\\\ntwo");
    assert!(!rt("![x](https://x.test/a.png)").contains("<img"));
}

#[test]
fn g02_typed_markdown_becomes_formatting() {
    let mut f = Field::new("");
    f.type_("**bold** and *em* and `code`, but 2 * 3 * 4");
    assert_eq!(f.markdown(), "**bold** and *em* and `code`, but 2 \\* 3 \\* 4");

    let mut list = Field::new("");
    list.type_("- one");
    list.press(Key::Enter);
    list.type_("two");
    assert_eq!(list.markdown(), "* one\n* two");
}

#[test]
fn g03_a_fence_starts_a_code_block_and_enter_on_an_empty_last_line_leaves_it() {
    let mut f = Field::new("");
    f.type_("```ts");
    f.press(Key::Enter);
    f.type_("let a");
    f.press(Key::Enter);
    f.press(Key::Enter);
    f.type_("after");
    assert_eq!(f.markdown(), "```ts\nlet a\n```\n\nafter");
}

#[test]
fn g04_cmd_enter_sends() {
    let mut f = Field::new("hi");
    f.press_with(
        Key::Enter,
        Mods {
            cmd: true,
            ..Mods::default()
        },
    );
    assert_eq!(f.sent, 1);
}

#[test]
fn g05_a_title_is_the_first_line_without_the_escapes() {
    assert_eq!(rt("Why *2 \\* 3*?\nmore"), "Why *2 \\* 3*?\\\nmore");
}

#[test]
fn g05_first_line() {
    assert_eq!(sloppy_chat::first_line(&rt("Why *2 \\* 3*?\nmore")), "Why *2 * 3*?");
}

#[test]
fn g06_pasted_text_is_read_as_markdown_code_from_the_diff_as_code() {
    let mut f = Field::new("");
    f.paste("**b** and `c`\n\n- one", None);
    assert_eq!(f.markdown(), "**b** and `c`\n\n* one");

    // the VS Code cases (dropped, S5) with the language from D3b's last diff copy
    let copied = "let a = 1\nlet b = 2\n";
    let mut code = Field::new("");
    code.paste(copied, Some((copied, "x.typescript")));
    assert_eq!(code.markdown(), "```typescript\nlet a = 1\nlet b = 2\n```");

    let mut word = Field::new("");
    word.paste("total", Some(("total", "x.typescript")));
    assert_eq!(word.markdown(), "`total`");
}

#[test]
fn g07_a_link_pasted_over_words_links_them() {
    let mut f = Field::new("see the docs");
    f.select(5, 13);
    f.paste("https://x.test/a", None);
    assert_eq!(f.markdown(), "see [the docs](https://x.test/a)");
}

#[test]
fn g08_copied_out_as_markdown() {
    assert_eq!(Field::new("**b** and `c`").copy(), "**b** and `c`");
}

#[test]
fn g09_a_suggestion_can_have_text_before_and_after_it() {
    let mut f = Field::new("```suggestion\nlet a\n```");
    f.select(1, 1);
    f.press(Key::Up);
    f.type_("Rename it:");
    assert_eq!(f.markdown().trim(), "Rename it:\n\n```suggestion\nlet a\n```");
    assert_eq!(Field::new("```ts\nlet a\n```").markdown().trim(), "```ts\nlet a\n```");
}

#[test]
fn g10_a_block_typed_at_the_end_gets_an_empty_line_after_it() {
    let mut f = Field::new("");
    f.type_("```ts ");
    assert_eq!(f.doc.child_count(), 2);
    assert_eq!(f.doc.blocks.last().unwrap().kind, Kind::Paragraph);
}

#[test]
fn g11_a_fence_without_a_language_takes_the_files() {
    let mut f = Field::lang("", "ts");
    f.type_("``` ");
    f.type_("let a");
    assert_eq!(f.markdown().trim(), "```ts\nlet a\n```");
    let mut named = Field::lang("", "ts");
    named.type_("```py ");
    assert_eq!(named.doc.blocks[0].kind, Kind::Code("py".into()));
}

#[test]
fn g12_strikethrough_and_task_lists_go_through_as_github_writes_them() {
    let tasks = "* [ ] open\n* [x] done\n* plain";
    assert_eq!(rt(tasks), tasks);
    assert_eq!(rt("~~gone~~ and \\[ \\] not a task"), "~~gone~~ and \\[ \\] not a task");

    // v1: the task rule is off (D5-R108)
    let mut f = Field::new("");
    f.type_("- [ ] write tests and ~~skip~~");
    assert_eq!(f.markdown().trim(), "* \\[ \\] write tests and ~~skip~~");

    // the old expectation, with the rule on
    let mut old = Field::new("");
    type_with(&mut old.doc, "- [ ] write tests and ~~skip~~", None, true);
    assert_eq!(old.markdown().trim(), "* [ ] write tests and ~~skip~~");
}

fn offered() -> Mentionable {
    Mentionable {
        files: vec!["src/lib/cart.ts".into(), "src/routes/+page.svelte".into()],
        people: vec!["carla".into(), "sam".into()],
    }
}

#[test]
fn g13_mentions_for() {
    let texts = |q: &str| {
        mentions_for(q, &offered(), 8)
            .into_iter()
            .map(|m| m.text)
            .collect::<Vec<_>>()
    };
    assert_eq!(texts("ca"), ["@carla", "src/lib/cart.ts"]);
    assert_eq!(texts("routes"), ["src/routes/+page.svelte"]);
}

// NEW: checked against the old editor.ts and ProseMirror commands/clipboard serializer.
#[test]
fn backspace_at_the_first_container_lifts_it() {
    for md in ["* one", "> one"] {
        let mut f = Field::new(md);
        f.press(Key::Backspace);
        assert_eq!(f.markdown(), "one");
    }
}

#[test]
fn enter_in_an_empty_middle_quote_line_splits_the_quote() {
    let mut f = Field::new("> a\n>\n> b");
    let empty = f.doc.para(f.doc.blocks[0].path.clone(), vec![]);
    f.doc.blocks.insert(1, empty);
    let pos = f.doc.pos(1, 0);
    f.select(pos, pos);
    f.press(Key::Enter);
    f.type_("between");
    assert_eq!(f.markdown(), "> a\n\n> between\n>\n> b");
}

#[test]
// the view copies `selection.content()`, every ancestor included
fn copied_slices_keep_their_containers_and_rules() {
    let f = Field::new("* one\n* two");
    assert_eq!(copy_range(&f.doc, 3, 6), "* one");
    assert_eq!(copy_range(&f.doc, 3, 13), "* one\n* two");
    assert_eq!(Field::new("---\n\ntext").copy(), "---\n\ntext");
    let mut f = Field::new("---\n\ntext");
    f.select(0, 1);
    assert_eq!(
        press(
            &mut f.doc,
            &KeyEvent {
                key: Key::Command('x'),
                mods: Mods {
                    cmd: true,
                    ..Mods::default()
                }
            },
            None
        ),
        Press::Copy("---".into())
    );
    assert_eq!(f.markdown(), "text");
}

#[test]
fn code_paste_leaves_the_cursor_in_the_inserted_code() {
    let mut f = Field::new("");
    f.paste("a\nb", Some(("a\nb", "x.ts")));
    f.type_("c");
    assert_eq!(f.markdown(), "```ts\na\nbc\n```");
}

#[test]
fn markdown_paste_fits_open_blocks_to_the_cursor_context() {
    for (md, pos, pasted, expected) in [
        ("* beforeafter", 9, "* one\n* two", "* beforeone\n* twoafter"),
        ("beforeafter", 7, "* one\n* two", "beforeone\n\n* twoafter"),
        ("beforeafter", 7, "```ts\nx\n```", "beforexafter"),
        ("* beforeafter", 9, "plain\n\nsecond", "* beforeplain\n\n  secondafter"),
    ] {
        let mut f = Field::new(md);
        f.select(pos, pos);
        f.paste(pasted, None);
        assert_eq!(f.markdown(), expected);
    }
}

#[test]
fn tab_moves_all_selected_items_and_preserves_the_selection() {
    let mut f = Field::new("* a\n* b\n* c");
    let anchor = f.doc.pos(1, 0);
    let head = f.doc.pos(2, 1);
    f.select(anchor, head);
    f.press(Key::Tab);
    assert_eq!(f.markdown(), "* a\n  * b\n\n  * c");
    assert!(!f.doc.sel.empty());
    f.press_with(
        Key::Tab,
        Mods {
            shift: true,
            ..Mods::default()
        },
    );
    assert_eq!(f.markdown(), "* a\n* b\n* c");
    assert_eq!(f.doc.sel.anchor, anchor);
    assert_eq!(f.doc.sel.head, head);
}

#[test]
fn whitespace_matches_javascript_input_rules_and_mentions() {
    let mut f = Field::new("");
    f.type_("#\u{feff}Title");
    assert_eq!(f.markdown(), "# Title");
    let mut f = Field::new("");
    f.type_("#\u{85}Title");
    assert_eq!(f.doc.blocks[0].kind, Kind::Paragraph);
    let mut f = Field::new("");
    f.type_("a\u{feff}@ca");
    assert_eq!(mention_at(&f.doc).unwrap().query, "ca");
    let mut f = Field::new("");
    f.type_("a\u{85}@ca");
    assert!(mention_at(&f.doc).is_none());
}

#[test]
fn mention_menu_wraps_and_keeps_a_dismissal_until_the_query_is_left() {
    use sloppy_app::ui::chat::editor::mentions::{MentionAt, MentionMenu};
    let mut menu = MentionMenu::default();
    let mut at = MentionAt {
        from: 1,
        query: "c".into(),
        slash: false,
        first: false,
    };
    assert!(menu.sync(Some(&at)));
    menu.step(2, false);
    assert_eq!(menu.picked, 1);
    menu.step(2, true);
    assert_eq!(menu.picked, 0);
    menu.dismiss(&at);
    at.query = "ca".into();
    assert!(!menu.sync(Some(&at)));
    assert!(!menu.sync(None));
    assert!(menu.sync(Some(&at)));
}

#[test]
fn g13_at_offers_and_puts_one_in() {
    let mut f = Field::new("");
    f.type_("see @ca");
    let at = mention_at(&f.doc).expect("a mention");
    assert_eq!(at.query, "ca");
    // mentions_for("ca", offered())[1]
    let cart = Mention {
        kind: MentionKind::File,
        label: "cart.ts".into(),
        detail: Some("src/lib".into()),
        text: "src/lib/cart.ts".into(),
    };
    insert_mention(&mut f.doc, at.from, &cart);
    f.type_("now");
    assert_eq!(f.markdown().trim(), "see `src/lib/cart.ts` now");
    assert_eq!(mention_at(&Field::new("`a @b`").doc), None);
    // and with the cursor after it: still inside code
    let mut code = Field::new("`a @b`");
    let end = code.doc.end_pos();
    code.select(end, end);
    assert_eq!(mention_at(&code.doc), None);
}

#[test]
fn g18_edited_in_the_field_only_when_it_comes_back_out_as_it_went_in() {
    assert!(lossless("Fine, *really*.\nA new line\n\n- [x] done\n- `code`"));
    assert!(!lossless(
        "<img width=\"300\" src=\"https://github.com/user-attachments/assets/1\">"
    ));
    assert!(!lossless("<!-- a template -->\nText"));
    assert!(!lossless("| a | b |\n| - | - |\n| 1 | 2 |"));
    assert!(!lossless("![shot](https://github.com/user-attachments/assets/1)"));
}
