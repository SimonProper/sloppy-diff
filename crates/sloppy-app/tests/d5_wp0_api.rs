//! D5-WP0: the frozen 50 §3.2 field API compiles the way D7 and D8 call it, and the stubs mount.

use std::collections::HashMap;
use std::rc::Rc;

use rune::{Cx, El};
use sloppy_app::AppState;
use sloppy_app::testing::Headless;
use sloppy_app::ui::chat;
use sloppy_app::ui::chat::{ChatFieldOpts, EditorOpts, EditorState, chat_field, editor};

thread_local! {
    // D7 keeps fields in a map keyed by thread; the test can't add one to AppState, so the lens leaks one.
    static FIELDS: HashMap<String, EditorState> = HashMap::from([("t1".to_string(), EditorState::new("**hi**"))]);
}

fn field(_: &mut AppState) -> &mut EditorState {
    Box::leak(Box::new(EditorState::default()))
}

fn view(_: &AppState, _: &mut Cx<AppState>) -> El {
    let key = String::from("t1");
    let st = FIELDS.with(|f| f[&key].clone());
    let sent: Rc<dyn Fn(&mut AppState, &mut rune::Tx, String)> = Rc::new(|s, _, text| s.vim_keys = !text.is_empty());
    rune::el()
        .child(editor(
            &st,
            move |s| {
                let _ = &key; // a lens capturing its map key
                field(s)
            },
            EditorOpts {
                placeholder: "Reply".into(),
                on_send: Some(sent.clone()),
                ..Default::default()
            },
        ))
        .child(chat_field(
            &st,
            field,
            ChatFieldOpts {
                hints: ["".into(), "⌘↵ to ask".into()],
                on_send: Some(sent),
                ..Default::default()
            },
        ))
        .child(chat::working(chat::Working::default()))
}

#[test]
fn editor_state_holds_its_value() {
    let mut st = EditorState::new("a");
    assert_eq!(st.value(), "a");
    st.set_vim(true);
    st.set_value("b");
    assert_eq!(st.value(), "b");
    assert!(st.vim.on, "set_value keeps vim on, back in insert mode");
    st.focus();
    assert!(st.focus_requested);
}

#[test]
fn field_stubs_mount() {
    let h = Headless::new(AppState::default(), view, (800.0, 600.0));
    for name in ["Editor", "ChatField"] {
        assert!(h.find_key(&format!("stub/{name}")).is_none(), "{name} is real");
    }
}
