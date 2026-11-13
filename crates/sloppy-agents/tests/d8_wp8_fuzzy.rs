//! D8-WP8: 80 §9.5 fzf filter goldens, through the public `fuzzy::fzf`.

use sloppy_agents::fuzzy::fzf;

const TITLES: [&str; 4] = [
    "Fix the sidebar",
    "Sidebar polish",
    "Agents view polish",
    "README update",
];

fn find(query: &str) -> Vec<&'static str> {
    let m = fzf(query);
    TITLES.into_iter().filter(|t| m(t).is_some()).collect()
}

#[test]
fn needs_every_term_any_of_a_bar_set_and_none_of_a_bang() {
    assert_eq!(find("side pol"), ["Sidebar polish"]);
    assert_eq!(find("^side"), ["Sidebar polish"]);
    assert_eq!(find("polish$ !agents"), ["Sidebar polish"]);
    assert_eq!(find("readme | fix"), ["Fix the sidebar", "README update"]);
    assert_eq!(find("'bar"), ["Fix the sidebar", "Sidebar polish"]);
    assert_eq!(find("SIDE"), Vec::<&str>::new());
    assert_eq!(find(""), TITLES);
}

#[test]
fn empty_query_scores_zero_and_hits_report_sorted_positions() {
    assert_eq!(fzf("")("anything").unwrap().score, 0);
    // NEW, checked against the old fuzzy.ts with Node
    let hit = fzf("bar fix")("Fix the sidebar").unwrap();
    assert_eq!((hit.score, hit.positions), (144, vec![0, 1, 2, 12, 13, 14]));
}
