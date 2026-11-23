//! owner: D4-WP4 — 40 §9.7 S1–S12 (guides.test.ts; S9–S12 added, verified against guides.ts), the render_diff
//! goldens R1–R6, and §9.10 prompt checksums (verified with Node against generate.ts).

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use sloppy_ai::guide::{GUIDE_SCHEMA, prompt, render_diff, render_file};
use sloppy_ai::{
    delete_guide, guide_ending_at, guide_of_pr, list_guides, load_guide, prepare_guide, reconcile, save_guide,
};
use sloppy_core::env::{EnvGuard, override_var, test_lock};
use sloppy_core::types::{
    AgentProvider, DiffFile, Guide, GuideDraft, GuideDraftSection, GuideNote, GuideSection, SectionKind,
};
use sloppy_diff::parse_diff;

fn block_on<T>(f: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(f)
}

/// `GUIDES_DIR` = a fresh temp dir for the test (hold `test_lock()` first).
struct Dir {
    dir: tempfile::TempDir,
    _env: EnvGuard,
}

fn guides_dir() -> Dir {
    let dir = tempfile::Builder::new()
        .prefix("sloppy-code-guides-")
        .tempdir()
        .unwrap();
    let env = override_var("GUIDES_DIR", Some(dir.path().to_str().unwrap()));
    Dir { dir, _env: env }
}

fn guide(repo: &str, start: &str, stop: &str) -> Guide {
    Guide {
        version: 1,
        repo: repo.into(),
        start: start.into(),
        stop: stop.into(),
        created_at: sloppy_core::json::now_iso(),
        model: "m".into(),
        provider: None,
        pr: None,
        review_key: None,
        title: format!("{start}..{stop}"),
        summary: String::new(),
        sections: vec![],
        earlier: false,
        changed: 0,
    }
}

async fn starts(repo: &str) -> Vec<String> {
    list_guides()
        .await
        .into_iter()
        .filter(|g| g.repo == repo)
        .map(|g| g.start)
        .collect()
}

#[test]
fn s1_a_deleted_guide_is_gone_from_the_list_the_others_stay() {
    let _lock = test_lock();
    block_on(async {
        let _dir = guides_dir();
        save_guide(&guide("/work/one", "aaaaaaa", "bbbbbbb")).await.unwrap();
        save_guide(&guide("/work/one", "ccccccc", "ddddddd")).await.unwrap();
        delete_guide("/work/one", "aaaaaaa", "bbbbbbb").await.unwrap();
        assert_eq!(starts("/work/one").await, ["ccccccc"]);
    });
}

#[test]
fn s2_only_a_commit_range_can_name_the_file_to_delete() {
    let _lock = test_lock();
    block_on(async {
        let _dir = guides_dir();
        save_guide(&guide("/work/two", "eeeeeee", "fffffff")).await.unwrap();
        let before = list_guides().await.len();
        let e = delete_guide("/work/two", "../../etc", "fffffff").await.unwrap_err();
        assert!(e.to_string().contains("Invalid commit"), "{e}");
        assert_eq!(e.to_string(), "Invalid commit: ../../etc");
        assert_eq!(list_guides().await.len(), before);
    });
}

#[test]
fn s3_a_guide_is_found_by_where_it_ends() {
    let _lock = test_lock();
    block_on(async {
        let _dir = guides_dir();
        let (a, b, c, d) = ("a".repeat(12), "b".repeat(12), "c".repeat(12), "d".repeat(12));
        save_guide(&guide("/work/three", &a, &b)).await.unwrap();
        save_guide(&guide("/work/three", &c, &d)).await.unwrap();
        let tips = ["e".repeat(40), "d".repeat(40), "b".repeat(40)];
        assert_eq!(guide_ending_at("/work/three", &tips).await.unwrap().start, c);
        assert_eq!(guide_ending_at("/work/three", &["e".repeat(40)]).await, None);
    });
}

#[test]
fn s9_listing_skips_non_guides_and_subdirs_newest_first() {
    let _lock = test_lock();
    block_on(async {
        let dir = guides_dir();
        let repo = dir.dir.path().join("-work-nine");
        std::fs::create_dir_all(repo.join("threads")).unwrap();
        let write = |name: &str, text: &str| std::fs::write(repo.join(name), text).unwrap();
        let saved = |created: &str, start: &str| {
            serde_json::to_string(&Guide {
                created_at: created.into(),
                ..guide("/work/nine", start, "bbbb")
            })
            .unwrap()
        };
        write("aaaa..bbbb.json", &saved("2026-01-02T10:00:00.000Z", "aaaa"));
        write("cccc..bbbb.json", &saved("2026-03-04T10:00:00.000Z", "cccc"));
        write("worktree-scripts.json", r#"{"setup":"","run":""}"#);
        write("broken.json", "{");
        write("threads/dddd..eeee.json", &saved("2026-05-06T10:00:00.000Z", "dddd"));
        let listed = list_guides().await;
        let got: Vec<(&str, &str, u32)> = listed
            .iter()
            .map(|g| (g.start.as_str(), g.created_at.as_str(), g.sections))
            .collect();
        assert_eq!(
            got,
            [
                ("cccc", "2026-03-04T10:00:00.000Z", 0),
                ("aaaa", "2026-01-02T10:00:00.000Z", 0)
            ]
        );
        assert_eq!(listed[0].title, "cccc..bbbb");
        assert_eq!(listed[0].repo, "/work/nine");
    });
}

#[test]
fn s10_the_stop_is_a_prefix_of_the_tip() {
    let _lock = test_lock();
    block_on(async {
        let _dir = guides_dir();
        save_guide(&guide("/work/four", "aaaa", "abc1234")).await.unwrap();
        let tip = format!("abc1234{}", "f".repeat(33));
        assert_eq!(guide_ending_at("/work/four", &[tip]).await.unwrap().stop, "abc1234");
    });
}

#[test]
fn s11_deleting_a_missing_guide_is_fine() {
    let _lock = test_lock();
    block_on(async {
        let _dir = guides_dir();
        delete_guide("/work/four", "aaaa", "bbbb").await.unwrap();
    });
}

#[test]
fn s12_repo_dir_slug() {
    let _lock = test_lock();
    let _g = override_var("GUIDES_DIR", Some("/g"));
    assert_eq!(
        sloppy_core::paths::repo_dir("/Users/me/my repo"),
        Path::new("/g/-Users-me-my-repo")
    );
}

#[test]
fn saved_guides_are_tab_json_without_a_trailing_newline_and_old_files_load() {
    let _lock = test_lock();
    block_on(async {
        let dir = guides_dir();
        let g = Guide {
            provider: Some(AgentProvider::Codex),
            pr: None,
            review_key: None,
            sections: vec![GuideSection {
                id: "s1".into(),
                title: "A".into(),
                kind: SectionKind::Core,
                rationale: "r".into(),
                commits: vec![],
                hunks: vec!["h1".into()],
                notes: vec![],
                changed: true,
            }],
            changed: 3,
            earlier: true,
            ..guide("/r", "aaaa", "bbbb")
        };
        save_guide(&g).await.unwrap();
        let text = std::fs::read_to_string(dir.dir.path().join("-r/aaaa..bbbb.json")).unwrap();
        let expected = format!(
            "{{\n\t\"version\": 1,\n\t\"repo\": \"/r\",\n\t\"start\": \"aaaa\",\n\t\"stop\": \"bbbb\",\n\t\"createdAt\": \"{}\",\n\t\"model\": \"m\",\n\t\"provider\": \"codex\",\n\t\"title\": \"aaaa..bbbb\",\n\t\"summary\": \"\",\n\t\"sections\": [\n\t\t{{\n\t\t\t\"title\": \"A\",\n\t\t\t\"kind\": \"core\",\n\t\t\t\"rationale\": \"r\",\n\t\t\t\"commits\": [],\n\t\t\t\"hunks\": [\n\t\t\t\t\"h1\"\n\t\t\t],\n\t\t\t\"notes\": [],\n\t\t\t\"id\": \"s1\"\n\t\t}}\n\t]\n}}",
            g.created_at
        );
        assert_eq!(text, expected);

        // an old-app file: no provider (= claude), extra keys
        std::fs::write(
            dir.dir.path().join("-r/cccc..dddd.json"),
            "{\n\t\"version\": 1,\n\t\"repo\": \"/r\",\n\t\"start\": \"cccc\",\n\t\"stop\": \"dddd\",\n\t\"createdAt\": \"2026-01-01T00:00:00.000Z\",\n\t\"model\": \"opus\",\n\t\"title\": \"T\",\n\t\"summary\": \"S\",\n\t\"summaryHtml\": \"<p>S</p>\",\n\t\"sections\": [\n\t\t{\n\t\t\t\"title\": \"A\",\n\t\t\t\"kind\": \"chore\",\n\t\t\t\"rationale\": \"r\",\n\t\t\t\"commits\": [],\n\t\t\t\"hunks\": [\"h1\"],\n\t\t\t\"notes\": [{\"hunk\": \"h1\", \"text\": \"x\"}],\n\t\t\t\"id\": \"s1\",\n\t\t\t\"html\": \"<p>r</p>\"\n\t\t}\n\t]\n}",
        )
        .unwrap();
        let old = load_guide("/r", "cccc", "dddd").await.unwrap();
        assert_eq!(old.provider, None);
        assert_eq!(old.model, "opus");
        assert_eq!(old.sections[0].notes[0].text, "x");
        assert_eq!(load_guide("/r", "eeee", "ffff").await, None);
    });
}

// ---- reconcile / prepare (S4–S7) --------------------------------------------------------------------------------

const DIFF: &str = "diff --git a/a.ts b/a.ts\n--- a/a.ts\n+++ b/a.ts\n@@ -1 +1 @@\n-one\n+uno\n@@ -10 +10 @@\n-two\n+dos\ndiff --git a/b.ts b/b.ts\n--- a/b.ts\n+++ b/b.ts\n@@ -1 +1 @@\n-three\n+tres\n";

fn ids(files: &[DiffFile]) -> Vec<String> {
    files
        .iter()
        .flat_map(|f| f.hunks.iter().map(|h| h.id.clone()))
        .collect()
}

fn draft(sections: Vec<(Vec<&str>, Vec<(&str, &str)>)>) -> GuideDraft {
    GuideDraft {
        title: "t".into(),
        summary: "s".into(),
        sections: sections
            .into_iter()
            .enumerate()
            .map(|(i, (hunks, notes))| GuideDraftSection {
                title: format!("section {}", i + 1),
                kind: SectionKind::Core,
                rationale: "why".into(),
                commits: vec![],
                hunks: hunks.into_iter().map(String::from).collect(),
                notes: notes
                    .into_iter()
                    .map(|(hunk, text)| GuideNote {
                        hunk: hunk.into(),
                        text: text.into(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

fn titles_and_hunks(sections: &[GuideSection]) -> Vec<(String, Vec<String>)> {
    sections.iter().map(|s| (s.title.clone(), s.hunks.clone())).collect()
}

#[test]
fn s4_every_hunk_ends_up_in_exactly_one_section() {
    let files = parse_diff(DIFF);
    let [h1, h2, h3] = <[String; 3]>::try_from(ids(&files)).unwrap();
    let sections = reconcile(
        &draft(vec![(vec![&h1, "hnope"], vec![]), (vec![&h2, &h1], vec![])]),
        &files,
    );
    assert_eq!(
        titles_and_hunks(&sections),
        [
            ("section 1".into(), vec![h1]),
            ("section 2".into(), vec![h2]),
            ("Other changes".into(), vec![h3.clone()])
        ]
    );
    let other = &sections[2];
    assert_eq!(
        (other.id.as_str(), other.kind, other.rationale.as_str()),
        (
            "other",
            SectionKind::Chore,
            "Changes the guide did not place in a section."
        )
    );
    assert_eq!((sections[0].id.as_str(), sections[1].id.as_str()), ("s1", "s2"));
}

#[test]
fn s5_an_empty_section_is_dropped_notes_stay_on_their_own_hunks() {
    let files = parse_diff(DIFF);
    let [h1, h2, h3] = <[String; 3]>::try_from(ids(&files)).unwrap();
    let sections = reconcile(
        &draft(vec![
            (vec!["hnope"], vec![]),
            (vec![&h1, &h2, &h3], vec![(&h2, "mind this"), ("hnope", "x")]),
        ]),
        &files,
    );
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].id, "s2");
    assert_eq!(
        sections[0].notes,
        [GuideNote {
            hunk: h2,
            text: "mind this".into()
        }]
    );
}

#[test]
fn s6_reconciling_a_saved_guide_again_does_not_change_it() {
    let files = parse_diff(DIFF);
    let h2 = ids(&files)[1].clone();
    let once = reconcile(&draft(vec![(vec![&h2], vec![])]), &files);
    let again = GuideDraft {
        title: "t".into(),
        summary: "s".into(),
        sections: once
            .iter()
            .map(|s| GuideDraftSection {
                title: s.title.clone(),
                kind: s.kind,
                rationale: s.rationale.clone(),
                commits: s.commits.clone(),
                hunks: s.hunks.clone(),
                notes: s.notes.clone(),
            })
            .collect(),
    };
    let twice = reconcile(&again, &files);
    let hunks = |s: &[GuideSection]| s.iter().map(|s| s.hunks.clone()).collect::<Vec<_>>();
    assert_eq!(hunks(&twice), hunks(&once));
}

#[test]
fn s7_a_step_that_lost_hunks_and_new_ones_left_over_are_changed() {
    let files = parse_diff(DIFF);
    let [h1, h2, h3] = <[String; 3]>::try_from(ids(&files)).unwrap();
    let saved = Guide {
        sections: reconcile(&draft(vec![(vec![&h1], vec![]), (vec![&h2, &h3], vec![])]), &files),
        ..guide("/work/r", "a", "b")
    };
    let now = parse_diff(&DIFF.replace("+dos", "+deux"));
    let prepared = prepare_guide(saved.clone(), &now);
    let got: Vec<(&str, bool)> = prepared
        .sections
        .iter()
        .map(|s| (s.title.as_str(), s.changed))
        .collect();
    assert_eq!(
        got,
        [("section 1", false), ("section 2", true), ("Other changes", true)]
    );
    assert_eq!(prepared.changed, 1);
    assert_eq!(prepare_guide(saved, &files).changed, 0);
}

#[test]
fn a_pull_requests_guide_is_its_newest() {
    let _lock = test_lock();
    let _dir = guides_dir();
    block_on(async {
        let at = |pr, stop: &str, created: &str| Guide {
            pr,
            created_at: created.into(),
            ..guide("/work/pr", "aaaa", stop)
        };
        for g in [
            at(Some(7), "bbbb", "2026-11-01T00:00:00.000Z"),
            at(Some(7), "cccc", "2026-11-02T00:00:00.000Z"),
            at(Some(8), "dddd", "2026-11-03T00:00:00.000Z"),
            at(None, "eeee", "2026-11-04T00:00:00.000Z"),
        ] {
            save_guide(&g).await.unwrap();
        }
        assert_eq!(guide_of_pr("/work/pr", 7).await.unwrap().stop, "cccc");
        assert_eq!(guide_of_pr("/work/pr", 9).await, None);
    });
}

// ---- render_diff (R1–R6) ----------------------------------------------------------------------------------------

const RENDER: &str = "diff --git a/old.ts b/new.ts\nsimilarity index 50%\nrename from old.ts\nrename to new.ts\n--- a/old.ts\n+++ b/new.ts\n@@ -1,2 +1,2 @@\n keep\n-a\n+b\ndiff --git a/img.png b/img.png\nnew file mode 100644\nindex 0000000..1111111\nBinary files /dev/null and b/img.png differ\ndiff --git a/m.sh b/m.sh\nold mode 100644\nnew mode 100755\n";

/// The R1 input in the spec's order (parse_diff returns tree order: img.png, m.sh, new.ts).
fn render_input() -> Vec<DiffFile> {
    let files = parse_diff(RENDER);
    ["new.ts", "img.png", "m.sh"]
        .map(|p| files.iter().find(|f| f.new_path == p).unwrap().clone())
        .into()
}

#[test]
fn r1_r2_files_hunks_binaries_and_cut_hunks() {
    let files = render_input();
    let h1 = &files[0].hunks[0].id;
    assert_eq!(
        render_diff(&files),
        format!(
            "### old.ts → new.ts (renamed)\n[{h1}] @@ -1,2 +1,2 @@\n keep\n-a\n+b\n\n### img.png (added)\nbinary file\n\n### m.sh (modified)"
        )
    );
    assert_eq!(
        render_file(&files[0], Some(1)),
        format!(
            "### old.ts → new.ts (renamed)\n[{h1}] @@ -1,2 +1,2 @@\n keep\n… 2 more lines, read the file to see them"
        )
    );
}

/// One file whose hunk has 30 short lines and one line of `fill` × n.
fn long(fill: &str, n: usize) -> Vec<DiffFile> {
    let lines: String = (0..30).map(|i| format!("+{i}\n")).collect();
    parse_diff(&format!(
        "diff --git a/f.txt b/f.txt\n--- a/f.txt\n+++ b/f.txt\n@@ -0,0 +1,31 @@\n{lines}+{}\n",
        fill.repeat(n)
    ))
}

#[test]
fn r3_r4_the_400_000_unit_limit() {
    let units = |s: &str| s.encode_utf16().count();
    let overhead = units(&render_diff(&long("x", 1))) - 1;
    let exact = long("x", 400_000 - overhead);
    let full = render_file(&exact[0], None);
    assert_eq!(units(&full), 400_000);
    assert_eq!(render_diff(&exact), full);
    let over = long("x", 400_001 - overhead);
    let cut = render_diff(&over);
    assert_eq!(cut, render_file(&over[0], Some(30)));
    assert!(
        cut.ends_with("\n… 1 more lines, read the file to see them"),
        "{}",
        &cut[cut.len() - 80..]
    );
}

#[test]
fn r5_lengths_are_utf16_units_not_bytes() {
    let files = long("é", 300_000);
    assert_eq!(render_diff(&files), render_file(&files[0], None));
}

#[test]
fn r6_the_pr_block_sits_before_the_commits() {
    let files = parse_diff(RENDER);
    let p = prompt(
        "aaaa",
        "bbbb",
        "  log\n",
        &files,
        "The change is GitHub pull request #7.",
    );
    assert!(p.contains("file by file.\n\nThe change is GitHub pull request #7.\n\nWhere the change doesn't do"));
    assert!(p.contains("on the hunk.\n\n<commits>\nlog\n</commits>"));
    let none = prompt("aaaa", "bbbb", "log", &files, "");
    assert!(none.contains("file by file.\n\n<commits>\nlog\n</commits>"));
    assert!(none.contains(&format!("<diff>\n{}\n</diff>", render_diff(&files))));
}

#[test]
fn placeholders_are_filled_once() {
    let p = prompt("{stop}", "{start}", "{diff}", &[], "{log}");
    assert!(p.starts_with(
        "You are preparing a guided code review of the changes between commit {stop} and commit {start} in"
    ));
    assert!(p.contains("\n\n{log}\n\nWhere"));
    assert!(p.contains("<commits>\n{diff}\n</commits>"));
    assert!(p.contains("<diff>\n\n</diff>"));
}

// ---- §9.10 checksums --------------------------------------------------------------------------------------------

/// No hashing crate in the workspace: macOS's shasum (U2).
fn sha256(text: &str) -> String {
    let mut child = Command::new("shasum")
        .args(["-a", "256"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    String::from_utf8(out.stdout).unwrap()[..64].to_string()
}

#[test]
fn prompt_and_schema_checksums() {
    // render_diff of no files is "", so the diff placeholder goes in through the template's own `{diff}`
    let render = |pr: &str| {
        prompt("{start}", "{stop}", "{log}", &[], pr).replace("<diff>\n\n</diff>", "<diff>\n{diff}\n</diff>")
    };
    assert_eq!(
        sha256(&render("")),
        "e30de2f81daa29a04275727599bba535b10715357f7ca11f325ad2cb7ce790f4"
    );
    assert_eq!(
        sha256(&render("{pr}")),
        "802436cb8ec5c03a47569e41dd6897d1dbad4b08cf35b528a7fb712534ced2df"
    );
    // JSON.stringify(GUIDE_SCHEMA) from generate.ts, hashed with Node
    assert_eq!(
        sha256(GUIDE_SCHEMA),
        "28e0bd92d79186c33aba256ce5ccb5888b1606b5b004925431cf0feaa1a12671"
    );
    let asset = include_str!("../assets/guide-prompt.txt");
    assert!(!asset.ends_with('\n'));
}
