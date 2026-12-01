//! owner: D5-WP9 — 50 §3.2, D5-R105–R108, R113–R122, §7.6: the Doc ↔ TextEdit adapter, `editor()` and
//! `chat_field()` on a real Rune field, headless (50 §9.6 harness note; spikes/d5-wp9a).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rune::{Block, Cx, El, Ime, Mark};
use sloppy_app::AppState;
use sloppy_app::testing::Headless;
use sloppy_app::ui::chat::editor::doc::{Doc, Kind};
use sloppy_app::ui::chat::composer::frame as composer_frame;
use sloppy_app::ui::visual::primitives::popover::{PopoverStack, pointer_over};
use sloppy_app::ui::chat::editor::field::Commands;
use sloppy_app::ui::chat::editor::markdown::{parse, serialize};
use sloppy_app::ui::chat::editor::vim::{Mode, Vim};
use sloppy_app::ui::chat::{ChatFieldOpts, Composer, EditorOpts, EditorState, chat_field, composer, editor};

/// What the view builds, per test.
#[derive(Clone, Default)]
struct Conf {
    ask: bool,
    language: Option<String>,
    people: bool,
    commands: Commands,
    autofocus: bool,
    busy: bool,
    stop: bool,
    escape: bool,
    tab: bool,
    key: String,
    /// in a composer at the bottom of a 360 pt column at the window's right edge, as the chats panel's
    docked: bool,
    /// a pressable row after the field, under where its menu hangs
    after: bool,
}

thread_local! {
    // The field lives outside AppState (no slot for one there); the lens hands out the leaked box.
    static FIELD: Cell<*mut EditorState> = const { Cell::new(std::ptr::null_mut()) };
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static CONF: RefCell<Conf> = RefCell::new(Conf::default());
}

fn st() -> &'static mut EditorState {
    // SAFETY: set once per test thread before the view runs, never freed; one test thread at a time uses it.
    unsafe { &mut *FIELD.get() }
}

fn lens(_: &mut AppState) -> &mut EditorState {
    st()
}

fn log(s: String) {
    LOG.with(|l| l.borrow_mut().push(s));
}

fn logged() -> Vec<String> {
    LOG.with(|l| l.borrow().clone())
}

fn view(_: &AppState, _: &mut Cx<AppState>) -> El {
    let c = CONF.with(|c| c.borrow().clone());
    let send: Rc<dyn Fn(&mut AppState, &mut rune::Tx, String)> = Rc::new(|_, _, t| log(format!("send:{t}")));
    let change: Rc<dyn Fn(&mut AppState, &mut rune::Tx, String)> = Rc::new(|_, _, t| log(format!("change:{t}")));
    let tab = c.tab.then(|| -> Rc<dyn Fn(&mut AppState, &mut rune::Tx) -> bool> {
        Rc::new(|_, _| {
            log("tab".into());
            true
        })
    });
    let shift_tab = tab
        .clone()
        .map(|_| -> Rc<dyn Fn(&mut AppState, &mut rune::Tx) -> bool> {
            Rc::new(|_, _| {
                log("shift-tab".into());
                true
            })
        });
    let escape = c
        .escape
        .then(|| -> Rc<dyn Fn(&mut AppState, &mut rune::Tx)> { Rc::new(|_, _| log("escape".into())) });
    let field = if c.ask {
        chat_field(
            st(),
            lens,
            ChatFieldOpts {
                key: c.key.clone(),
                placeholder: "Ask about this".into(),
                hints: ["Ask anything".into(), "⌘↵ to ask".into()],
                context: Some("src/a.ts".into()),
                language: c.language.clone(),
                busy: c.busy,
                people: c.people,
                commands: c.commands,
                autofocus: c.autofocus,
                on_send: Some(send),
                on_tab: tab.clone(),
                on_shift_tab: shift_tab,
                on_escape: escape,
                on_stop: c
                    .stop
                    .then(|| -> Rc<dyn Fn(&mut AppState, &mut rune::Tx)> { Rc::new(|_, _| log("stop".into())) }),
                on_change: Some(change),
                bare: c.docked,
                frame: c.docked.then(|| composer_frame("dock")),
                ..Default::default()
            },
        )
    } else {
        editor(
            st(),
            lens,
            EditorOpts {
                key: c.key.clone(),
                placeholder: "Reply".into(),
                rows: 1,
                language: c.language.clone(),
                people: c.people,
                commands: c.commands,
                frame: None,
                autofocus: c.autofocus,
                on_send: Some(send),
                on_tab: tab,
                on_shift_tab: shift_tab,
                on_escape: escape,
                on_change: Some(change),
                on_paste: None,
            },
        )
    };
    // the popovers' overlay layer, last at the root, as the window's (`ui::shell::router`)
    let body = match c.docked {
        true => {
            rune::row()
                .w(800.0)
                .justify_end()
                .child(
                    rune::col()
                        .key("dock")
                        .w(360.0)
                        .h(600.0)
                        .justify_end()
                        .child(composer(Composer {
                            key: "dock".into(),
                            children: vec![field],
                            ..Default::default()
                        })),
                )
        }
        false => rune::col().w(600.0).child(field).children(c.after.then(|| {
            rune::el()
                .key("after")
                .w_full()
                .h(200.0)
                .on_press(|_: &mut AppState| log("after".into()))
        })),
    };
    // the page goes inert while the pointer's on a popover, as the window's (`ui::shell::router`)
    let body = match pointer_over(|k| k.ends_with("/body")) {
        true => body.inert(),
        false => body,
    };
    rune::col().child(body).children(PopoverStack::layer())
}

fn mount(md: &str, conf: Conf) -> Headless<AppState> {
    FIELD.with(|f| f.set(Box::into_raw(Box::new(EditorState::new(md)))));
    CONF.with(|c| *c.borrow_mut() = conf);
    LOG.with(|l| l.borrow_mut().clear());
    Headless::new(AppState::default(), view, (800.0, 600.0))
}

/// Mounted and focused, caret at the end.
fn field(md: &str) -> Headless<AppState> {
    focused(md, Conf::default())
}

fn focused(md: &str, conf: Conf) -> Headless<AppState> {
    let mut h = mount(md, conf);
    poke(&mut h, EditorState::focus);
    h.frame();
    assert!(st().edit.focused, "the field took the focus");
    h
}

/// Change the field outside a handler (the lens's box isn't state the runtime watches).
fn poke(h: &mut Headless<AppState>, f: impl FnOnce(&mut EditorState) + 'static) {
    h.rt.update(move |_, _| f(st()));
    h.frame();
}

fn caret(h: &mut Headless<AppState>, a: usize, b: usize) {
    poke(h, move |s| s.edit.set_selection(a, b));
}

/// What `serialize(parse(md))` gives: the round-tripped form.
fn rt(md: &str) -> String {
    serialize(&parse(md))
}

// ---------------------------------------------------------------- D5-R105 projection

#[test]
fn load_projects_lines_blocks_marks_and_headings() {
    let md = "# Title\n\n* one\n* two\n\n> quote\n\n```ts\na\nb\n```\n\n**b** *i* `c` ~~s~~ [l](https://x.test)";
    let s = EditorState::new(md);
    assert_eq!(s.edit.text, "Title\none\ntwo\nquote\na\nb\nb i c s l");
    use Block::*;
    assert_eq!(
        s.edit.blocks(),
        &[Paragraph, Bullet(0), Bullet(0), Quote, Code, Code, Paragraph]
    );
    assert_eq!(s.map.lines.len(), 7);
    assert_eq!(s.map.lines[0].kind, Kind::Heading(1));
    assert_eq!(
        s.map.lines[4].block, s.map.lines[5].block,
        "one code block, two TextEdit lines"
    );
    let last = s.edit.line_range(6).start;
    let at = |n: usize, m: Mark| s.edit.marks().iter().any(|r| r.start == last + n && r.mark == m);
    assert!(at(0, Mark::Bold) && at(2, Mark::Italic) && at(4, Mark::Code) && at(6, Mark::Strike));
    assert!(at(8, Mark::Link("https://x.test".into())));
    assert_eq!(s.value(), rt(md));
    assert_eq!(
        (s.edit.anchor, s.edit.focus),
        (s.edit.text.len(), s.edit.text.len()),
        "cursor at the end"
    );
}

#[test]
fn nested_lists_and_ordered_lists_get_levels() {
    let s = EditorState::new("1. a\n   * b\n     * c\n       * d\n         * e");
    use Block::*;
    assert_eq!(
        &s.edit.blocks()[..5],
        &[Numbered(0), Bullet(1), Bullet(2), Bullet(3), Bullet(3)]
    );
}

#[test]
fn a_hard_break_is_a_soft_line() {
    let s = EditorState::new("one\\\ntwo");
    assert_eq!(s.edit.text, "one\ntwo");
    assert_eq!(s.edit.soft_breaks(), &[1]);
    assert_eq!(s.value(), "one\\\ntwo");
}

#[test]
fn a_rule_is_a_pill_line() {
    let s = EditorState::new("a\n\n---\n\nb");
    let pills: Vec<_> = s
        .edit
        .pills()
        .map(|(r, id)| (s.edit.line_of_byte(r.start), id.to_string()))
        .collect();
    assert_eq!(pills, [(1, "hr".to_string())]);
    assert_eq!(s.value(), "a\n\n---\n\nb");
}

#[test]
fn link_titles_and_images_round_trip_through_the_line_map() {
    let md = "[a](https://x.test \"T\") and ![alt](https://x.test/i.png)";
    let s = EditorState::new(md);
    assert_eq!(s.value(), rt(md));
}

// ---------------------------------------------------------------- D5-R106 edits back

#[test]
fn typing_round_trips_through_value_and_reports_each_change() {
    let mut h = field("");
    h.type_text("hello");
    assert_eq!(st().value(), "hello");
    assert_eq!(st().edit.text, "hello");
    assert_eq!(logged().last().map(String::as_str), Some("change:hello"));
    h.type_text(" there");
    h.key("cmd+z");
    assert_eq!(st().value(), "", "a typing run is one undo step");
}

#[test]
fn multibyte_text_and_pills_map_bytes_to_positions() {
    let mut h = field("");
    h.type_text("naïve 🇫🇷 **x**");
    assert_eq!(st().value(), "naïve 🇫🇷 **x**");
    h.key("left");
    h.key("left");
    h.key("backspace");
    assert_eq!(st().value(), "naïve  **x**", "a flag (two chars) goes as one grapheme");
    h.key("backspace");
    assert_eq!(st().value(), "naïve **x**");
}

#[test]
fn set_value_replaces_the_doc_without_on_change() {
    let mut h = field("old");
    poke(&mut h, |s| {
        s.set_vim(true);
        s.vim.mode = Mode::Normal;
        s.set_value("**new**");
    });
    assert_eq!(st().value(), "**new**");
    assert_eq!(st().edit.text, "new");
    assert_eq!(st().edit.focus, 3, "cursor at the end");
    assert_eq!(st().vim.mode, Mode::Insert);
    assert!(st().edit.focused, "a replaced value keeps the focus");
    assert!(logged().is_empty(), "{:?}", logged());
}

#[test]
fn input_rules_fire_on_typed_text() {
    let mut h = field("");
    h.type_text("**bold** and `c`");
    assert_eq!(st().edit.text, "bold and c");
    assert_eq!(st().value(), "**bold** and `c`");
    let marks = st().edit.marks().to_vec();
    assert!(
        marks.iter().any(|m| (m.start, m.end, &m.mark) == (0, 4, &Mark::Bold)),
        "{marks:?}"
    );
    assert!(
        marks.iter().any(|m| (m.start, m.end, &m.mark) == (9, 10, &Mark::Code)),
        "{marks:?}"
    );
    // never across spaces: 2 * 3 * 4 stays
    h.type_text(", 2 * 3 * 4");
    assert_eq!(st().value(), "**bold** and `c`, 2 \\* 3 \\* 4");
}

#[test]
fn a_list_rule_then_return_continues_the_list() {
    let mut h = field("");
    h.type_text("- one");
    h.key("enter");
    h.type_text("two");
    assert_eq!(st().value(), "* one\n* two");
    assert_eq!(&st().edit.blocks()[..2], &[Block::Bullet(0), Block::Bullet(0)]);
}

#[test]
fn the_heading_rule_is_on_and_decorates_at_weight_600() {
    let mut h = field("");
    h.type_text("## Title");
    assert_eq!(st().edit.text, "Title\n", "the line below the heading");
    assert_eq!(st().map.lines[0].kind, Kind::Heading(2));
    assert_eq!(st().value(), "## Title");
    let spans = st().decorations(None);
    assert!(
        spans.iter().any(|s| (s.start, s.end, s.weight) == (0, 5, Some(600.0))),
        "{spans:?}"
    );
}

#[test]
fn code_blocks_with_a_language_get_token_colours() {
    let s = EditorState::new("```ts\nconst a = 1\n```");
    let spans = s.decorations(None);
    assert!(
        spans.iter().any(|s| s.start == 0 && s.end == 5 && s.color.is_some()),
        "{spans:?}"
    );
    // `suggestion` takes the field's language
    let s = EditorState::new("```suggestion\nconst a = 1\n```");
    assert!(s.decorations(None).iter().all(|s| s.color.is_none()));
    assert!(s.decorations(Some("ts")).iter().any(|s| s.color.is_some()));
}

#[test]
fn fence_then_leave_code() {
    // 50 §9.6 #3 on the real field
    let mut h = field("");
    h.type_text("```ts");
    h.key("enter");
    h.type_text("let a");
    h.key("enter");
    h.key("enter");
    h.type_text("after");
    assert_eq!(st().value(), "```ts\nlet a\n```\n\nafter");
    assert_eq!(&st().edit.blocks()[..2], &[Block::Code, Block::Paragraph]);
}

#[test]
fn return_splits_shift_return_breaks_cmd_return_sends() {
    let mut h = field("");
    h.type_text("a");
    h.key("enter");
    h.type_text("b");
    assert_eq!(st().value(), "a\n\nb");
    assert!(
        !logged().iter().any(|l| l.starts_with("send:")),
        "plain Return never submits"
    );
    h.key("shift+enter");
    h.type_text("c");
    assert_eq!(st().value(), "a\n\nb\\\nc");
    h.key("cmd+enter");
    assert_eq!(logged().last().map(String::as_str), Some("send:a\n\nb\\\nc"));
}

#[test]
fn lists_split_and_merge_through_the_line_map() {
    let mut h = field("* one");
    caret(&mut h, 1, 1);
    h.key("enter");
    assert_eq!(st().value(), "* o\n* ne");
    // joinBackward: the item joins the one before as its second paragraph, then the paragraphs join
    h.key("backspace");
    assert_eq!(st().value(), "* o\n\n  ne");
    h.key("backspace");
    assert_eq!(st().value(), "* one");
    assert_eq!(st().edit.focus, 1);
}

#[test]
fn deleting_a_selection_across_blocks_joins_them() {
    let mut h = field("# one\n\ntwo");
    caret(&mut h, 2, 6);
    h.key("backspace");
    assert_eq!(st().value(), "# ono");
}

#[test]
fn tab_sinks_list_items_else_asks_on_tab() {
    let mut h = focused(
        "* a\n* b",
        Conf {
            tab: true,
            ..Conf::default()
        },
    );
    caret(&mut h, 3, 3);
    h.key("tab");
    assert_eq!(st().value(), rt("* a\n  * b"));
    assert_eq!(st().edit.blocks()[1], Block::Bullet(1));
    assert!(logged().iter().all(|l| l != "tab"));
    h.key("shift+tab");
    assert_eq!(st().value(), "* a\n* b");
    let mut h = focused(
        "x",
        Conf {
            tab: true,
            ..Conf::default()
        },
    );
    h.key("tab");
    assert_eq!(logged(), ["tab"]);
    assert_eq!(st().value(), "x");
    h.key("shift+tab");
    assert_eq!(logged(), ["tab", "shift-tab"]);
}

// ---------------------------------------------------------------- undo (spikes/d5-wp9a R1b, R2, surprise 6)

#[test]
fn undo_steps_restore_the_line_map() {
    let mut h = field("");
    h.type_text("- one");
    assert_eq!(st().value(), "* one");
    h.key("cmd+z");
    assert_eq!(st().edit.text, "\n", "the typing run is one step");
    assert_eq!(st().edit.blocks()[0], Block::Bullet(0));
    h.key("cmd+z");
    assert_eq!(
        st().edit.text,
        "- ",
        "the rule is its own step: the typed text comes back"
    );
    assert_eq!(st().edit.blocks(), &[Block::Paragraph]);
    h.key("cmd+z");
    assert_eq!(st().value(), "");
    for _ in 0..3 {
        h.key("shift+cmd+z");
    }
    assert_eq!(st().value(), "* one");
    assert!(
        logged().iter().filter(|l| l.starts_with("change:")).count() >= 6,
        "undo and redo report changes"
    );
}

#[test]
fn undo_of_a_structural_change_brings_the_structure_back() {
    let mut h = field("* a\n* b");
    caret(&mut h, 3, 3);
    h.key("tab");
    assert_eq!(st().value(), rt("* a\n  * b"));
    h.key("cmd+z");
    assert_eq!(st().value(), "* a\n* b");
    h.key("shift+cmd+z");
    assert_eq!(st().value(), rt("* a\n  * b"));
}

#[test]
fn backspace_undoes_a_mark_rule() {
    let mut h = field("");
    h.type_text("`c`");
    assert_eq!(st().edit.text, "c");
    h.key("backspace");
    assert_eq!(st().edit.text, "`c`");
    assert!(st().edit.marks().is_empty());
    assert_eq!(st().value(), "\\`c\\`");
}

#[test]
fn line_above_a_leading_block() {
    // 50 §9.6 #9 on the real field
    let mut h = field("```suggestion\nlet a\n```");
    caret(&mut h, 0, 0);
    h.key("up");
    h.type_text("Rename it:");
    assert_eq!(st().value().trim(), "Rename it:\n\n```suggestion\nlet a\n```");
}

// ---------------------------------------------------------------- D5-R116 paste and copy

#[test]
fn paste_parses_markdown() {
    let mut h = field("");
    h.rt.paste("**b** and `c`\n\n- one");
    h.frame();
    assert_eq!(st().value(), "**b** and `c`\n\n* one");
    assert_eq!(
        logged().last().map(String::as_str),
        Some("change:**b** and `c`\n\n* one")
    );
}

#[test]
fn paste_of_a_diff_copy_is_a_code_reference_and_other_text_is_not() {
    // S5 / I9: only a copy from our own diff pastes as code, in its file's language
    let copy = Some(("let a = 1\nlet b = 2", "x.typescript"));
    let mut s = EditorState::new("");
    s.paste_text("let a = 1\nlet b = 2\n", false, copy);
    assert_eq!(s.value(), "```typescript\nlet a = 1\nlet b = 2\n```");
    let mut s = EditorState::new("");
    s.paste_text("total", false, Some(("total", "x.ts")));
    assert_eq!(s.value(), "`total`");
    let mut s = EditorState::new("");
    s.paste_text("total", false, Some(("other", "x.ts")));
    assert_eq!(s.value(), "total");
    let mut s = EditorState::new("");
    s.paste_text("let a = 1\nlet b = 2", false, None);
    assert_eq!(
        s.value(),
        "let a = 1\\\nlet b = 2",
        "markdown: a soft break is a hard break"
    );
}

#[test]
fn a_url_pasted_over_words_links_them() {
    // 50 §9.6 #7 on the real field
    let mut h = field("see the docs");
    caret(&mut h, 4, 12);
    h.rt.paste("https://x.test/a");
    h.frame();
    assert_eq!(st().value(), "see [the docs](https://x.test/a)");
}

#[test]
fn copy_and_cut_put_markdown_on_the_clipboard() {
    let mut h = field("**b** and `c`");
    h.key("cmd+a");
    h.key("cmd+c");
    let copied = |h: &Headless<AppState>| h.rt.copy_request.as_ref().map(|w| w.content().text().to_owned());
    assert_eq!(copied(&h).as_deref(), Some("**b** and `c`"));
    assert!(
        h.state().diff.last_copy().is_none(),
        "a field copy is not a diff copy (D5-R89)"
    );
    h.key("cmd+x");
    assert_eq!(copied(&h).as_deref(), Some("**b** and `c`"));
    assert_eq!(st().value(), "");
}

// ---------------------------------------------------------------- D5-R119/R120 mentions

/// The open mention menu's items (each row is keyed `mention/<i>` and labelled with what it inserts), once
/// rows that left have faded out.
fn items(h: &mut Headless<AppState>) -> Vec<String> {
    for _ in 0..40 {
        h.frame();
    }
    (0..8)
        .map_while(|i| h.find_key(&format!("mention/{i}")))
        .map(|e| e["label"].as_str().unwrap_or_default().to_string())
        .collect()
}

fn mention_field(people: bool) -> Headless<AppState> {
    let mut h = focused(
        "",
        Conf {
            people,
            escape: true,
            ..Conf::default()
        },
    );
    h.state_mut().threads.mentionable = sloppy_chat::Mentionable {
        files: vec!["src/lib/cart.ts".into(), "src/routes/+page.svelte".into()],
        people: vec!["carla".into(), "sam".into()],
    };
    h
}

#[test]
fn an_at_offers_files_and_return_puts_a_pill_in() {
    let mut h = mention_field(false);
    h.type_text("see @ca");
    assert_eq!(items(&mut h), ["src/lib/cart.ts"], "files only without `people`");
    h.key("enter");
    let pills: Vec<String> = st().edit.pills().map(|(_, id)| id.to_string()).collect();
    assert_eq!(pills, ["m:f:src/lib/cart.ts"]);
    h.type_text("now");
    assert_eq!(st().value(), "see `src/lib/cart.ts` now");
    assert!(items(&mut h).is_empty(), "the menu closed");
}

#[test]
fn people_come_first_and_arrows_pick() {
    let mut h = mention_field(true);
    h.type_text("@ca");
    assert_eq!(items(&mut h), ["@carla", "src/lib/cart.ts"]);
    h.key("down");
    h.key("enter");
    assert_eq!(st().value(), "`src/lib/cart.ts` ", "a space after the pill");
    let mut h = mention_field(true);
    h.type_text("@ca");
    h.key("tab");
    assert_eq!(st().value(), "@carla ");
}

#[test]
fn escape_dismisses_the_menu_before_on_escape() {
    let mut h = mention_field(false);
    h.type_text("@ca");
    assert_eq!(items(&mut h).len(), 1);
    h.key("escape");
    assert!(items(&mut h).is_empty(), "dismissed");
    assert!(logged().iter().all(|l| l != "escape"), "the menu took the Esc");
    h.key("escape");
    assert!(logged().iter().any(|l| l == "escape"));
}

// ---------------------------------------------------------------- `/` commands

fn command_field(commands: Commands) -> Headless<AppState> {
    // a field that offers commands is always in a composer
    let mut h = focused(
        "",
        Conf {
            ask: true,
            docked: true,
            commands,
            ..Conf::default()
        },
    );
    let c = |name: &str, description: &str| sloppy_core::types::SlashCommand {
        name: name.into(),
        description: description.into(),
        argument_hint: String::new(),
        builtin: name.starts_with("co"),
    };
    let long = "Reviews the whole change for what could be deleted, simplified or replaced, at great length";
    h.state_mut().agents.commands.current = Some(vec![
        c("context", "Show what's using the context"),
        c("compact", "Summarise the conversation so far"),
        c("my_skill", ""),
        c("some-plugin-with-a-long-name:and-a-skill-with-a-longer-one", long),
        c("plugin:compare", long),
    ]);
    h
}

#[test]
fn a_slash_starting_the_field_offers_commands_and_return_types_the_name() {
    let mut h = command_field(Commands::All);
    h.type_text("/co");
    assert_eq!(
        items(&mut h),
        ["/context", "/compact", "/plugin:compare"],
        "names starting with it, then names holding it"
    );
    h.key("down");
    h.key("enter");
    assert_eq!(st().value(), "/compact ", "as text, a space after it");
    assert_eq!(st().edit.pills().count(), 0);
    assert!(items(&mut h).is_empty(), "the menu closed");
    h.type_text("keep the plan");
    assert_eq!(st().value(), "/compact keep the plan");
    // a name the agent reads back as typed: markdown doesn't escape it
    let mut h = command_field(Commands::All);
    h.type_text("/my");
    h.key("tab");
    assert_eq!(st().value(), "/my_skill ");
}

#[test]
fn a_slash_further_in_offers_skills_only_and_a_path_offers_none() {
    let mut h = command_field(Commands::All);
    h.type_text("see /co");
    assert_eq!(
        items(&mut h),
        ["/plugin:compare"],
        "not Claude Code's own: only a skill runs from here"
    );
    h.key("enter");
    assert_eq!(st().value(), "see /plugin:compare ");
    let mut h = command_field(Commands::All);
    h.type_text("first line");
    h.key("enter");
    h.type_text("/my");
    assert_eq!(items(&mut h), ["/my_skill"], "a line's start");
    for path in ["/co/", "src/co", "see a/co"] {
        let mut h = command_field(Commands::All);
        h.type_text(path);
        assert!(items(&mut h).is_empty(), "a path: {path}");
    }
    let mut h = command_field(Commands::None);
    h.type_text("/co");
    assert!(items(&mut h).is_empty(), "not an agent's field");
    let mut h = command_field(Commands::All);
    h.type_text("/co");
    h.key("escape");
    assert!(items(&mut h).is_empty(), "dismissed");
    assert_eq!(st().value(), "/co");
}

#[test]
fn a_chat_offers_skills_only_even_at_the_start() {
    // its first message goes after the diff's context, where Claude Code's own commands never run
    let mut h = command_field(Commands::Skills);
    h.type_text("/");
    assert_eq!(
        items(&mut h),
        [
            "/my_skill",
            "/some-plugin-with-a-long-name:and-a-skill-with-a-longer-one",
            "/plugin:compare"
        ]
    );
}

#[test]
fn a_docked_field_s_commands_menu_is_the_card_s_width_over_it() {
    // the chats panel clips what runs past its edge: the menu is as wide as the composer's card, no wider
    let mut h = focused(
        "",
        Conf {
            ask: true,
            commands: Commands::Skills,
            docked: true,
            ..Conf::default()
        },
    );
    h.state_mut().agents.commands.current = Some(vec![sloppy_core::types::SlashCommand {
        name: "design-manual".into(),
        description: "The team's Software Design Manual, principles for what to build and how to build it".into(),
        ..Default::default()
    }]);
    h.type_text("/");
    assert_eq!(items(&mut h), ["/design-manual"]);
    h.frame();
    let rect = |key: &str| {
        let e = h.find_key(key).unwrap_or_else(|| panic!("no {key}"));
        [0, 1, 2, 3].map(|i| e["rect"][i].as_f64().unwrap() as f32)
    };
    let (card, menu) = (rect("dock/composer/card"), rect("editor/mention/body"));
    assert_eq!(
        [menu[0], menu[2]],
        [card[0], card[2]],
        "the card's width: menu {menu:?}, card {card:?}"
    );
    let gap = card[1] - (menu[1] + menu[3]);
    assert!((8.0..=16.0).contains(&gap), "a gap over the card: {gap}");
    // shaped as the card: its inset, rows as pills concentric with its corners (24 radius, 12 in)
    let row = rect("mention/0");
    assert_eq!(row[0] - menu[0], 12.0, "the card's inset");
    assert!(row[3] >= 24.0, "a row tall enough for its 12 radius: {}", row[3]);
}

#[test]
fn a_long_command_and_description_stay_inside_the_menu() {
    let mut h = command_field(Commands::All);
    // the same name once more, with nothing beside it
    let listed = h.state_mut().agents.commands.current.as_mut().unwrap();
    let mut alone = listed[4].clone();
    alone.description.clear();
    listed.insert(4, alone);
    h.type_text("/plugin");
    assert_eq!(items(&mut h).len(), 3);
    let rect = |h: &Headless<AppState>, key: &str| {
        let e = h.find_key(key).unwrap_or_else(|| panic!("no {key}"));
        [0, 1, 2, 3].map(|i| e["rect"][i].as_f64().unwrap() as f32)
    };
    let menu = rect(&h, "editor/mention/body");
    let rows = [0, 1, 2].map(|i| rect(&h, &format!("mention/{i}")));
    for [x, _, w, height] in rows {
        assert!(x >= menu[0] && x + w <= menu[0] + menu[2], "a row fits the menu");
        assert!(height < 30.0, "one line: {height}");
    }
    assert!(menu[0] >= 0.0 && menu[0] + menu[2] <= 800.0, "in the window: {menu:?}");
    // the names are what's read: a long description takes none of a name's width, a long name is cut at 260
    let [alone, short, long] = [0, 1, 2].map(|i| rect(&h, &format!("mention/{i}/name"))[2]);
    assert!(short > 60.0 && short == alone, "the name whole: {short}, alone {alone}");
    assert!((250.0..=260.0).contains(&long), "the long name, cut: {long} wide");
}

#[test]
fn all_the_commands_are_listed_and_the_picked_one_is_scrolled_to() {
    let mut h = command_field(Commands::All);
    let many: Vec<_> = (0..30)
        .map(|i| sloppy_core::types::SlashCommand {
            name: format!("skill-{i:02}"),
            description: "A sentence about what it does".into(),
            ..Default::default()
        })
        .collect();
    h.state_mut().agents.commands.current = Some(many);
    h.type_text("/");
    items(&mut h);
    assert!(h.find_key("mention/29").is_some(), "past the old 8");
    let rect = |h: &Headless<AppState>, key: &str| {
        let e = h.find_key(key).unwrap_or_else(|| panic!("no {key}"));
        [0, 1, 2, 3].map(|i| e["rect"][i].as_f64().unwrap() as f32)
    };
    let list = rect(&h, "mention/list");
    let field = rect(&h, "editor#field");
    assert!(list[3] < 300.0, "the menu is capped: {list:?}");
    assert!(
        list[1] + list[3] <= field[1] + field[3] || list[1] >= field[1] + field[3],
        "off the text: {list:?}"
    );
    let inside = |h: &Headless<AppState>, key: &str| {
        let (r, list) = (rect(h, key), rect(h, "mention/list"));
        r[1] >= list[1] - 0.5 && r[1] + r[3] <= list[1] + list[3] + 0.5
    };
    assert!(!inside(&h, "mention/20"), "below the fold at first");
    for _ in 0..20 {
        h.key("down");
    }
    items(&mut h);
    assert!(
        inside(&h, "mention/20"),
        "scrolled to the picked row: {:?} in {:?}",
        rect(&h, "mention/20"),
        rect(&h, "mention/list")
    );
    assert!(!inside(&h, "mention/0"), "the top scrolled away");
    h.key("enter");
    assert_eq!(st().value(), "/skill-20 ");
}

// ---------------------------------------------------------------- D5-R108 IME, vim hook point

#[test]
fn ime_text_goes_through_and_a_composition_keeps_its_return() {
    let mut h = field("");
    h.rt.ime(Ime::Preedit("ka".into(), None));
    h.key("enter");
    assert_eq!(st().edit.text, "", "Return went to the composition");
    h.rt.ime(Ime::Commit("か".into()));
    h.frame();
    assert_eq!(st().value(), "か");
}

#[test]
fn vim_normal_mode_reverts_composed_text() {
    let mut h = field("a");
    poke(&mut h, |s| {
        s.vim = Vim {
            on: true,
            mode: Mode::Normal,
            anchor: 0,
        }
    });
    h.rt.ime(Ime::Commit("x".into()));
    h.frame();
    assert_eq!(st().value(), "a");
    assert_eq!(st().edit.text, "a");
}

// ---------------------------------------------------------------- focus, keys (02 §4.4, D5-R122)

#[test]
fn the_field_key_ends_with_field_and_focus_applies_next_frame() {
    let mut h = mount("x", Conf::default());
    assert!(!st().edit.focused);
    poke(&mut h, EditorState::focus);
    h.frame();
    let tree = h.tree();
    let focused: Vec<String> = tree["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["focused"] == true)
        .filter_map(|e| e["key"].as_str().map(String::from))
        .collect();
    assert_eq!(focused, ["editor#field"], "the default key");
    let field = h.find_key(&focused[0]).unwrap();
    assert_eq!(field["label"], "Reply", "the placeholder is the accessible label");
}

#[test]
fn the_menu_is_over_what_follows_the_field() {
    // in the window's overlay layer: a row after the field, as a comment's chips, neither covers it nor takes
    // its press
    let mut h = focused(
        "",
        Conf {
            after: true,
            ..Conf::default()
        },
    );
    h.state_mut().threads.mentionable.files = vec!["src/a.ts".into(), "src/b.ts".into()];
    h.type_text("@");
    assert_eq!(items(&mut h).len(), 2);
    let (row, after) = (h.find_key("mention/1").unwrap(), h.find_key("after").unwrap());
    let (r, a) = (&row["rect"], &after["rect"]);
    assert!(r[1].as_f64() > a[1].as_f64(), "the row is over the one after the field");
    h.click("mention/1");
    assert!(!logged().iter().any(|l| l == "after"), "{:?}", logged());
    assert_eq!(st().edit.pills().count(), 1, "the file went in");
}

#[test]
fn the_pointer_on_the_menu_leaves_the_field_focused() {
    // after dragging lines, the pointer rests where the comment's menu opens: the page under a popover goes inert,
    // and inert drops focus, so the menu doesn't cover the page
    let mut h = command_field(Commands::Skills);
    h.type_text("/");
    assert!(!items(&mut h).is_empty());
    let (x, y) = h.rt.find("mention/0").unwrap();
    h.rt.pointer_move(x, y);
    for _ in 0..3 {
        h.frame();
    }
    assert!(st().edit.focused, "the field kept the focus");
    h.type_text("my");
    assert_eq!(st().value(), "/my");
    assert_eq!(items(&mut h), ["/my_skill"]);
}

#[test]
fn the_key_prop_keys_the_field_and_its_menu() {
    let mut h = focused(
        "",
        Conf {
            key: "chat-dock/t1".into(),
            ..Conf::default()
        },
    );
    assert!(h.find_key("chat-dock/t1#field").is_some_and(|e| e["focused"] == true));
    h.state_mut().threads.mentionable.files = vec!["src/a.ts".into()];
    h.type_text("@a");
    assert!(h.find_key("chat-dock/t1/mention/body").is_some());
    assert_eq!(st().mention.items.len(), 1, "the adapter fills the menu's items");
}

#[test]
fn autofocus_focuses_once() {
    let mut h = mount(
        "",
        Conf {
            autofocus: true,
            ..Conf::default()
        },
    );
    h.frame();
    h.frame();
    assert!(st().edit.focused);
    poke(&mut h, |s| s.edit.focused = false);
    h.frame();
    assert!(!st().edit.focused, "not stolen back");
}

// ---------------------------------------------------------------- §7.6 ChatField

#[test]
fn chat_field_hints_and_send() {
    let mut h = focused(
        "",
        Conf {
            ask: true,
            ..Conf::default()
        },
    );
    assert!(h.find_text("Ask anything").is_some());
    assert!(h.find_text("src/a.ts").is_some(), "the context chip");
    let send = h.find_key("chat-field/send").expect("the send button");
    assert_eq!(send["label"], "Ask");
    h.key("cmd+enter");
    assert!(
        logged().iter().all(|l| !l.starts_with("send:")),
        "nothing typed: no send"
    );
    h.type_text("  hi ");
    assert!(h.find_text("⌘↵ to ask").is_some());
    h.key("cmd+enter");
    assert_eq!(logged().last().map(String::as_str), Some("send:hi"));
    h.click("chat-field/send");
    assert_eq!(logged().last().map(String::as_str), Some("send:hi"));
}

#[test]
fn chat_field_busy_holds_sends() {
    let mut h = focused(
        "hi",
        Conf {
            ask: true,
            busy: true,
            ..Conf::default()
        },
    );
    h.key("cmd+enter");
    assert!(logged().iter().all(|l| !l.starts_with("send:")));
}

#[test]
fn chat_field_stop() {
    let mut h = focused(
        "",
        Conf {
            ask: true,
            stop: true,
            ..Conf::default()
        },
    );
    assert!(h.find_text("⌘. to stop").is_some());
    assert_eq!(h.find_key("chat-field/send").unwrap()["label"], "Stop");
    h.click("chat-field/send");
    assert_eq!(logged(), ["stop"]);
}

#[test]
fn doc_and_field_agree_after_a_session() {
    let mut h = field("");
    h.type_text("> quote **b**");
    h.key("enter");
    h.type_text("1. one");
    h.key("enter");
    h.type_text("two");
    let doc = Doc::new(&st().value());
    assert_eq!(serialize(&doc), st().value());
    assert_eq!(st().value(), "> quote **b**\n>\n> 1. one\n> 2. two");
}
