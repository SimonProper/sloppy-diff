//! owner: INT (written by P0) — 04 §2.6, §7: named states for `--scene` snapshots

use crate::AppState;

/// `(name, modify the initial state)`, as `AppSpec::scenes` takes them.
pub type Scene = (&'static str, fn(&mut AppState));

pub const SCENES: &[Scene] = &[("ask-open", chat_open)];

/// refs-svg: with `--fixture`, the page opens on the fixture thread (`sloppy-chat`'s fake), its refs and drawing.
fn chat_open(s: &mut AppState) {
    s.shell.location.set("ask", "0123456789ab");
}
