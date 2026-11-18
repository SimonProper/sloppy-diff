use super::*;

fn branch(name: &str, kind: BranchKind) -> Branch {
    Branch {
        name: name.into(),
        kind,
        sha: "abc1234".into(),
        current: name == "main",
        date: String::new(),
        subject: format!("{name} tip"),
    }
}

fn commit(sha: &str, subject: &str) -> Commit {
    Commit {
        sha: sha.into(),
        subject: subject.into(),
        author: "Ann".into(),
        date: String::new(),
        refs: Vec::new(),
        parents: Vec::new(),
    }
}

fn props() -> RefPickerProps {
    RefPickerProps {
        label: "From".into(),
        compact: false,
        value: String::new(),
        fallback: "default".into(),
        branches: vec![
            branch("main", BranchKind::Local),
            branch("origin/x", BranchKind::Remote),
        ],
        commits: vec![commit("1111111", "first"), commit("2222222", "second")],
        more: vec![commit("3333333", "third"), commit("4444444", "fourth")],
        more_label: "Older".into(),
        prs: Vec::new(),
        only: None,
        placeholder: "Filter, or type any revision".into(),
        on_select: Rc::new(|_, _, _| {}),
    }
}

#[test]
fn tabs_drop_tags_without_tag_refs() {
    let mut p = props();
    assert_eq!(tabs(&p), [RefTab::Branches, RefTab::Commits]);
    p.branches.push(branch("v1", BranchKind::Tag));
    assert_eq!(tabs(&p), [RefTab::Branches, RefTab::Commits, RefTab::Tags]);
    assert_eq!(items(&p, RefTab::Tags, "").len(), 1);
    assert_eq!(items(&p, RefTab::Branches, "").len(), 2);
}

#[test]
fn the_more_heading_follows_the_filter() {
    let p = props();
    let all = items(&p, RefTab::Commits, "");
    assert_eq!(all[2].group.as_deref(), Some("Older"));
    assert_eq!(all[0].detail, "1111111 · Ann");
    let found = items(&p, RefTab::Commits, "  FOURTH ");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].group.as_deref(), Some("Older"));
}

#[test]
fn display_label_and_guess() {
    let mut p = props();
    assert_eq!(display(&p), ("default".into(), String::new()));
    p.value = "2222222abcdef".into();
    let d = display(&p);
    assert_eq!(d, ("second".into(), "2222222".into()));
    assert_eq!(full_label("From", &d), "From: 2222222 · second");
    assert_eq!(guess_tab(&p, &tabs(&p)), RefTab::Commits);
    p.value = "nope".into();
    assert_eq!(full_label("From", &display(&p)), "From: nope");
    assert_eq!(guess_tab(&p, &[RefTab::Commits]), RefTab::Commits);
    assert_eq!(shown_sha(true, "0123456789abcdef"), "0123456");
    assert_eq!(shown_sha(true, "#12"), "#12");
    assert_eq!(shown_sha(false, "0123456789abcdef"), "0123456789abcdef");
}

#[test]
fn pr_detail() {
    let mut p = props();
    p.prs = vec![PrSummary {
        number: 7,
        title: "Fix".into(),
        author: "bo".into(),
        head_ref_name: "fix".into(),
        base_ref_name: "main".into(),
        is_draft: true,
        updated_at: String::new(),
        review_decision: None,
        mine: false,
        requested: false,
        reviewed: None,
        stack: None,
    }];
    assert_eq!(items(&p, RefTab::Prs, "")[0].detail, "#7 · bo · main ← fix · draft");
    p.value = "7".into();
    assert_eq!(display(&p), ("Fix".into(), "#7".into()));
}
