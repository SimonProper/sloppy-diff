//! owner: D2-WP0 — 20 §3: the visual surface mounts from outside the crate, and the callbacks reach the state.

use std::rc::Rc;
use std::time::Instant;

use rune::{Cx, El, Tx, col, text};
use sloppy_app::testing::Headless;
use sloppy_app::ui::visual::*;
use sloppy_core::types::guide::StepChip;

#[derive(Default)]
struct S {
    theme: ThemeStore,
    pick: u8,
    open: bool,
    steps: u32,
}

fn view(s: &S, cx: &mut Cx<S>) -> El {
    begin_frame(&s.theme, cx);
    let opts = (0..3u8)
        .map(|v| Opt {
            value: v,
            label: format!("opt {v}"),
            title: None,
        })
        .collect::<Vec<_>>();
    let seg = segmented(Segmented::new(
        opts.clone(),
        s.pick,
        Rc::new(|s: &mut S, _: &mut Tx, v| s.pick = v),
    ))
    .key("seg");
    let pop = popover(
        PopoverProps::new("pop", s.open, Rc::new(|s: &mut S, _: &mut Tx, o| s.open = o)),
        |tp| button(Look::default()).key(tp.id).child(text("open")),
        || text("body").key("pop-body"),
    );
    let step = StepChip {
        n: 2,
        title: "Two".into(),
        target: String::new(),
        done: false,
    };
    col()
        .key("root")
        .child(seg)
        .child(pill_select(PillSelect {
            options: opts,
            value: 1,
            on_change: Rc::new(|s: &mut S, _: &mut Tx, v| s.pick = v),
            label: "Pick".into(),
            disabled: false,
        }))
        .child(pop)
        .child(step_chip(&step, |s: &mut S, _: &mut Tx| s.steps += 1).key("chip"))
        .child(theme_toggle(
            s,
            cx,
            (|s: &S| &s.theme, |s: &mut S| &mut s.theme),
            Rc::new(|_: &mut S, _: &mut Tx| {}),
        ))
        .child(logo())
        .child(file_icon("a.rs"))
        .child(status_badge(FileStatus::Added))
        .child(change_bar(3, 2))
        .child(tool_text("Reading src/a.rs"))
        .child(spinner(Spinner::Accent, 12.0))
        .child(bone(None, 10.0, Radius::Md))
        .child(icon(Icon::Check, 12.0, t().fg))
        .child(rain_orb(RainOrbProps::default()))
}

#[test]
fn surface_mounts_and_callbacks_reach_the_state() {
    let mut h = Headless::new(S::default(), view, (800.0, 600.0));
    assert!(h.find_key("pop-body").is_none());
    h.click("pop/trigger");
    assert!(h.state().open);
    assert!(h.find_key("pop-body").is_some());
    h.click("chip");
    assert_eq!(h.state().steps, 1);
    assert_eq!(t().id, "dark"); // System mode; headless reports system_dark = true (D2-WP2)
    assert!(flash_overlay(Instant::now(), Instant::now()).is_some());
}
