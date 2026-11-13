//! owner: C-WP4 — 02 §12 goldens (B): `next_mode`, `check_model`, `check_effort`, `modes`; 02 §3.5 FromStr

use sloppy_core::Error;
use sloppy_core::types::*;

#[test]
fn next_mode_cycle() {
    use Mode::*;
    for (from, to) in [
        (Default, AcceptEdits),
        (AcceptEdits, Auto),
        (Auto, Plan),
        (Plan, Default),
        (BypassPermissions, Default),
    ] {
        assert_eq!(next_mode(from), to, "{from:?}");
    }
}

#[test]
fn cycles_mode_only_shift_tab_in_rich_field() {
    assert!(cycles_mode(true, true, false, true));
    assert!(!cycles_mode(true, true, true, true));
    assert!(!cycles_mode(true, false, false, true));
    assert!(!cycles_mode(false, true, false, true));
    assert!(!cycles_mode(true, true, false, false));
}

#[test]
fn check_model_golden() {
    for ok in ["default", "claude-opus-4-1[1m]", "gpt-5.1"] {
        assert!(check_model(ok).is_ok(), "{ok}");
    }
    for bad in ["opus 4", "", "é", "a\n"] {
        let e = check_model(bad).unwrap_err();
        assert!(matches!(e, Error::BadRequest(_)), "{bad:?}");
        assert_eq!(e.to_string(), "Not a model");
    }
}

#[test]
fn check_effort_and_mode() {
    assert_eq!(check_effort("xhigh").unwrap(), Effort::Xhigh);
    assert_eq!(check_effort("ultra").unwrap_err().to_string(), "Not an effort level");
    assert_eq!(check_mode("acceptEdits").unwrap(), Mode::AcceptEdits);
    assert_eq!(check_mode("bypassPermissions").unwrap(), Mode::BypassPermissions);
    for bad in ["accept_edits", "Default", ""] {
        assert_eq!(check_mode(bad).unwrap_err().to_string(), "Not a permission mode");
    }
}

#[test]
fn modes_golden() {
    let m = modes(None);
    assert_eq!(m.len(), 4);
    assert_eq!(m[0], (Tab::Agents, "Agents".to_string()));
    assert_eq!(m[1], (Tab::Worktree, "Uncommitted".to_string()));
    assert_eq!(m[3], (Tab::Range, "Range".to_string()));
    let m = modes(Some(12));
    assert_eq!(m.len(), 5);
    assert_eq!(m[4], (Tab::Pr, "PR #12".to_string()));
}

#[test]
fn no_diff_is_empty_with_a_fresh_version() {
    let a = DiffPayload::no_diff(None);
    let b = DiffPayload::no_diff(Some("boom".into()));
    assert!(a.files.is_empty() && a.threads.is_empty() && a.timing.is_empty());
    assert!(a.selection.is_none() && a.lane.is_none() && a.prs.is_none() && a.error.is_none());
    assert_eq!(b.error.as_deref(), Some("boom"));
    assert_ne!(a.files_version, b.files_version);
}

#[test]
fn pr_wire_strings() {
    assert_eq!(
        "REQUEST_CHANGES".parse::<VerdictEvent>().unwrap(),
        VerdictEvent::RequestChanges
    );
    assert_eq!("ready".parse::<PrChange>().unwrap(), PrChange::Ready);
    assert_eq!("SQUASH".parse::<MergeMethod>().unwrap(), MergeMethod::Squash);
    assert_eq!("thread".parse::<CommentPlace>().unwrap(), CommentPlace::Thread);
    for bad in ["__proto__", "", "approve"] {
        let e = bad.parse::<VerdictEvent>().unwrap_err();
        assert!(matches!(e, Error::BadRequest(_)));
        assert_eq!(e.to_string(), "Invalid review");
    }
    assert_eq!("Close".parse::<PrChange>().unwrap_err().to_string(), "Invalid change");
    assert_eq!(
        "squash".parse::<MergeMethod>().unwrap_err().to_string(),
        "Invalid merge method"
    );
    assert_eq!(
        "__proto__".parse::<CommentPlace>().unwrap_err().to_string(),
        "Invalid comment"
    );
}
