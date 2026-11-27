use super::*;

// ---- view toolbar (§7.4)

pub(super) fn guide_dot(o: &Opt<View>) -> El {
    if o.value == View::Guide {
        dot(t().accent).help("A guide exists for this range")
    } else {
        el()
    }
}

pub(super) fn view_toolbar(s: &AppState, cx: &mut Cx<AppState>, d: &Derived, column: (f32, f32), window_w: f32) -> El {
    let t = t();
    let guide = d.diff.guide.is_some();
    // narrower than its column (a narrow window, a wide rail), the left side gives way and the right cluster
    // keeps its size and place, as the old `ml-auto flex shrink-0` one did
    let mut inner = row().h_full().items_center().gap(8.0).ml(column.0).w(column.1).shrink();
    let tabs = tabs(d.mode, d.range.is_some());
    if tabs.len() > 1 {
        let options = tabs
            .into_iter()
            .map(|(value, label)| Opt {
                value,
                label: label.into(),
                title: None,
            })
            .collect();
        let on: Rc<dyn Fn(&mut AppState, &mut Tx, View)> = Rc::new(|s, tx, v| switch_view(s, tx, v, None));
        let mut seg = Segmented::new(options, d.url_view, on);
        seg.label = Some("View".into());
        seg.after = guide.then_some(guide_dot as fn(&Opt<View>) -> El);
        if !has_modes(d) {
            s.actions.attach(seg.place_actions());
        }
        s.actions.attach(seg.goto_actions());
        inner = inner.child(row().shrink().clip_rounded(0.0).child(segmented(seg)));
    }
    let diffs = d.view == View::Files || (d.view == View::Guide && guide);
    inner = inner.child(el().grow(1.0));
    if diffs {
        inner = inner.child(find_bar(s, (|s: &AppState| &s.diff, |s: &mut AppState| &mut s.diff)));
    }
    match d.pr {
        Some(pr) if d.view == View::Overview => {
            let url = pr.url.clone();
            let link = text("Open on GitHub ↗")
                .key("page-github")
                .font(ty::UI)
                .color(t.muted)
                .role("link")
                .on_press_tx(move |_: &mut AppState, tx: &mut Tx| {
                    let _ = tx.open_url(&url);
                });
            inner = inner.child(link);
        }
        _ if diffs => {
            // ChangesToolbar's callbacks get no Tx (D3b-WP7's signature); set_changes navigates with
            // no_scroll, which uses nothing from the Tx.
            inner = inner.child(changes_toolbar(
                s,
                d.data.change_mode,
                d.diff.changes.as_ref(),
                Rc::new(|s, m| set_changes(s, &mut Tx::default(), m)),
                d.shown_layout(window_w),
                Rc::new(|s, next| {
                    s.page.layout = next;
                    s.page.split_anyway = next == Layout::Split;
                }),
                s.page.width,
                Rc::new(|s, w| s.page.width = w),
                (
                    |s: &AppState| &s.page.toolbar_open,
                    |s: &mut AppState| &mut s.page.toolbar_open,
                ),
            ));
        }
        _ => {}
    }
    if let Some(pr) = d.pr.filter(|p| d.view == View::Files && !p.threads.is_empty()) {
        inner = inner.child(review_nav(s, cx, &pr.threads, d.files()));
    }
    if d.asking && (matches!(d.view, View::Files | View::Overview) || (d.view == View::Guide && guide)) {
        inner = inner.child(agent_button(s));
    }
    row()
        .key("view-toolbar")
        .h(44.0)
        .w_full()
        .px(space::EDGE)
        .fill(t.canvas)
        .child(inner)
}

pub(super) fn agent_button(s: &AppState) -> El {
    let t = t();
    let th = &s.threads;
    // the view toolbar's height (Lg): its segmented control's track
    let look = Look {
        pressed: th.panel,
        size: Size::Lg,
        ..Look::default()
    };
    let b = button(look)
        .key("page-agent")
        .ml(4.0) // the old `ml-3`, less the row's 8 gap
        .help(format!(
            "{} the agent panel  q",
            if th.panel { "Close" } else { "Open" }
        ))
        .on_press_tx(|s: &mut AppState, tx: &mut Tx| {
            if s.threads.panel {
                s.threads.close();
            } else {
                s.threads.show();
            }
            let b = s.shell.bridge().clone();
            sync_threads(s, &b, tx);
        });
    let running = th.running();
    if running > 0 {
        b.child(spinner(Spinner::Ink, 12.0))
            .child(look.label(format!("{running} answering")))
    } else if th.list.is_empty() {
        b.child(look.label("Agent"))
    } else {
        let n = text(th.list.len().to_string())
            .font(ty::UI.features(ty::TNUM))
            .color(t.faint);
        b.child(look.label("Agent")).child(n)
    }
}

/// The toolbar's column in a full-width body (D1-R118a): `Wide`, or `Full` with `Width::Full`.
pub(super) fn band_column(s: &AppState, window_w: f32) -> (f32, f32) {
    let cap = if s.page.width == Width::Full {
        Cap::Full
    } else {
        Cap::Wide
    };
    page_column(window_w - 2.0 * space::EDGE, 0.0, 0.0, cap)
}

/// `band()` over a full-width body, in one scroll viewport; the band sticks at its top (§7.1).
pub(super) fn banded(s: &AppState, cx: &mut Cx<AppState>, d: &Derived, window_w: f32, content: El) -> El {
    let t = t();
    let column = band_column(s, window_w);
    // 07 §6.3: the band's popover triggers are held by sticky_top(0) inside the body viewport
    let toolbar = PopoverStack::in_sticky(BODY, Some(0.0), None, || view_toolbar(s, cx, d, column, window_w));
    let fade = el()
        .pin(Some(0.0), Some(44.0), Some(0.0), None)
        .h(16.0)
        .gradient(t.canvas, alpha(t.canvas, 0.0))
        .inert();
    let band = col()
        .key("page-band")
        .w_full()
        .h(44.0)
        .sticky_top(0.0)
        .raise()
        .child(toolbar)
        .child(fade);
    viewport(BODY).child(band).child(content)
}

/// The body's column, as tall as the page leaves it, not scrolling: what's in it scrolls a part of its own.
pub(super) fn bounded(key: &str) -> El {
    col().key(key).grow(1.0).min_h(0.0).w_full()
}

pub(super) fn viewport(key: &str) -> El {
    col()
        .key(key)
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .scroll(ScrollSpec { stick_bottom: false })
}
