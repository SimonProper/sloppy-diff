//! owner: INT — one test binary for every sloppy-app integration test (links the app once, not
//! once per file). New test files must be listed here. Files that touch process-global state
//! (the animation thread, repo scans, timing-sensitive hosts) get their own [[test]] in Cargo.toml.
//! Tests that need fixtures run in `fixtures.rs` (gaps/INT-fixtures.md).

/// Fixture-mode tests in files shared with `fixtures.rs` are left out here.
macro_rules! fixture_only {
    ($($t:tt)*) => {};
}

mod c_wp8_nav;
mod c_wp9_bridge;
mod d1_wp0_root;
mod d1_wp2_discover;
mod d1_wp3_page;
mod d1_wp5_places;
mod d1_wp6_sidebar;
mod d1_wp7_goldens;
mod d1_wp8_page;
mod d2_wp0_surface;
mod d2_wp1_themes;
mod d2_wp2_store;
mod d2_wp3_primitives;
mod d2_wp6_goldens;
mod d3b_wp1_model;
mod d3b_wp2_rows;
mod d3b_wp3_container;
mod d3b_wp3_states;
mod d3b_wp4_goldens;
mod d3b_wp4_select;
mod d3b_wp5_file_list;
mod d3b_wp6_find_bar;
mod d3b_wp6_goldens;
mod d3b_wp7_views;
mod d4_wp6_guide_ui;
mod d4_wp7a_rows;
mod d4_wp7b_view;
mod d5_wp0_api;
mod d5_wp4_layer;
mod d5_wp5_markdown;
mod d5_wp6_chat;
mod d5_wp7_lens;
mod d5_wp8_corpus;
mod d5_wp8_editor;
mod d5_wp9_adapter;
mod d7_doc;
mod d7_list;
mod d7_wp8_threads;
mod d8_wp10_session_view;
mod d8_wp9_rules;
mod m5_pr_review;
mod orb_theme;
mod p0_boot;
