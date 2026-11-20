//! owner: INT — the sloppy-app tests that run on fixtures (gaps/INT-fixtures.md). Their own binary, because the
//! switch is process-wide: every test here turns it on before any IO, so nothing in this process runs on real
//! backends. `fixture_only!` keeps its input here and drops it in `app.rs`, for files shared by both binaries.

macro_rules! fixture_only {
    ($($t:tt)*) => { $($t)* };
}

mod d1_fixture_page;
mod d4_wp6_guide_ui;
mod d5_wp3_async;
mod d5_wp7_lens;
mod d7_overview;
mod d7_wp8_threads;
mod d8_wp7_terminal;
mod d8_wp9_page;
mod factory;
mod m5_pr_review;
