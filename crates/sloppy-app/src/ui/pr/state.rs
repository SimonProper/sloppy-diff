//! owner: D7-WP7 — 70 §7.0: PrUi, actions dispatch (relocated from mod.rs, 04 §1 rule 3)

use rune::Tx;

use super::actions::ActionsUi;
use super::comment_field::FieldsUi;
use super::comment_menu::MenuUi;
use super::comments::CommentsUi;
use super::fresh::FreshUi;
use super::images::Images;
use super::list::ListUi;
use super::merge::MergeUi;
use super::overview::OverviewUi;
use super::resolve::ResolveUi;
use super::review_card::CardUi;
use super::review_nav::NavUi;
use super::started::StartedUi;
use crate::AppState;

/// All per-PR UI state (`AppState.pr`, 70 §7.0): one sub-struct per file, each owned with its file.
#[derive(Default)]
pub struct PrUi {
    pub list: ListUi,
    pub overview: OverviewUi,
    pub actions: ActionsUi,
    pub merge: MergeUi,
    pub comments: CommentsUi,
    pub fields: FieldsUi,
    pub menu: MenuUi,
    pub resolve: ResolveUi,
    pub started: StartedUi,
    pub card: CardUi,
    pub nav: NavUi,
    pub fresh: FreshUi,
    /// None until the app's `setup` hands over its waker (`Images::new`)
    pub images: Option<Images>,
}

/// The page's repo, which every write names with the number of the PR on screen (70 §3.2).
pub fn repo(s: &AppState) -> std::path::PathBuf {
    s.shell
        .page_data()
        .map_or_else(Default::default, |d| d.repo.clone().into())
}

/// 70 §7.0 async: spawns the write; on success `refresh()` (D7-R60) and waits for it, so `done` (which clears the
/// busy state) lands as the change shows. `done` gets the write's error text, if any.
pub fn write(
    s: &mut AppState,
    fut: impl Future<Output = sloppy_core::Result<()>> + Send + 'static,
    done: impl FnOnce(&mut AppState, &mut Tx, Result<(), String>) + Send + 'static,
) {
    let b = s.shell.bridge().clone();
    let b2 = b.clone();
    b.command(fut, move |s, tx, r| match r {
        Ok(()) => {
            let reload = super::fresh::refresh(s, &b2);
            b2.command(
                async move {
                    let _ = reload.await;
                    Ok(())
                },
                move |s, tx, _| done(s, tx, Ok(())),
            );
        }
        Err(e) => done(s, tx, Err(sloppy_core::error_message(&e))),
    });
}
