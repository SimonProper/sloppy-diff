//! owner: D3a-WP7 — 30 §9.5 T-HL-1..6, §9.4 T-WHOLE-1..4

use sloppy_core::Error;
use sloppy_core::types::{DiffLine, WholeFile};
use sloppy_diff::{
    Language, LineToken, Sources, TokenType, detect_language, fence_language, gaps_of, get_whole_file, highlight_file,
    highlight_text, open_block, parse_diff,
};
use sloppy_git::testing::TestRepo;

const S: &str = "<script lang=\"ts\">\n\tlet a = 1;\n\tlet b = 2;\n</script>\n\n<p>{a}</p>";

fn tok(start: u32, end: u32, ty: TokenType) -> LineToken {
    LineToken { start, end, ty }
}

#[test]
fn t_hl_1_open_block() {
    assert_eq!(open_block(Some(S), 1), "");
    assert_eq!(open_block(Some(S), 3), "<script lang=\"ts\">\n");
    assert_eq!(open_block(Some(S), 5), "");
    assert_eq!(open_block(None, 3), "");
}

#[test]
fn open_block_collapses_whitespace_and_ignores_case() {
    let src = "<SCRIPT\n  lang=\"ts\"\tsetup>\nlet a;\n";
    assert_eq!(open_block(Some(src), 4), "<SCRIPT lang=\"ts\" setup>\n");
    assert_eq!(open_block(Some(""), 3), "");
    // `\b` after the name: `<scripts>` is not a script tag
    assert_eq!(open_block(Some("<scripts>\nx\n"), 3), "");
}

/// Needs html/svelte embedding (`embed_grammars`, D3a-WP4); the lexer-only stopgap leaves `raw_script`.
#[test]
fn t_hl_2_svelte_hunk_inside_script() {
    let diff = "diff --git a/A.svelte b/A.svelte\n--- a/A.svelte\n+++ b/A.svelte\n@@ -3,1 +3,1 @@\n-\tlet b = 3;\n+\tlet b = 2;\n";
    let mut files = parse_diff(diff);
    let sources = Sources {
        old: Some(S.replace("= 2", "= 3")),
        new: Some(S.into()),
    };
    highlight_file(&mut files[0], Some(&sources));
    assert_eq!(files[0].language.as_deref(), Some("svelte"));
    for line in &files[0].hunks[0].lines {
        assert!(
            line.tokens
                .iter()
                .any(|t| t.ty == TokenType::Keyword && &line.text[t.start as usize..t.end as usize] == "let"),
            "{:?}: {:?}",
            line.text,
            line.tokens
        );
    }
}

#[test]
fn highlight_file_takes_del_tokens_from_the_old_side() {
    let diff = "diff --git a/a.ts b/a.ts\n--- a/a.ts\n+++ b/a.ts\n@@ -1,3 +1,3 @@\n /* x\n-old */ a\n+new */ b\n c\n";
    let mut files = parse_diff(diff);
    highlight_file(&mut files[0], None);
    assert_eq!(files[0].language.as_deref(), Some("typescript"));
    let lines = &files[0].hunks[0].lines;
    assert_eq!(lines[0].tokens, vec![tok(0, 4, TokenType::Comment)]);
    // both sides continue the comment opened on the ctx line
    assert_eq!(lines[1].tokens[0].ty, TokenType::Comment);
    assert_eq!(lines[2].tokens[0].ty, TokenType::Comment);
    assert_eq!(lines[3].tokens, vec![tok(0, 1, TokenType::Identifier)]);

    let mut plain = parse_diff("diff --git a/x.txt b/x.txt\n--- a/x.txt\n+++ b/x.txt\n@@ -1 +1 @@\n-a\n+b\n");
    highlight_file(&mut plain[0], None);
    assert_eq!(plain[0].language, None);
    assert!(plain[0].hunks[0].lines.iter().all(|l| l.tokens.is_empty()));
}

#[test]
fn t_hl_3_highlight_text_cuts_multiline_tokens() {
    let rows = highlight_text("a.ts", &["/* a".into(), "b */".into(), "let c = 1;".into()]);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0], vec![tok(0, 4, TokenType::Comment)]);
    assert_eq!(
        rows[1],
        vec![tok(0, 2, TokenType::Comment), tok(2, 4, TokenType::Comment)]
    );
    assert_eq!(
        rows[2],
        vec![
            tok(0, 3, TokenType::Keyword),
            tok(4, 5, TokenType::Identifier),
            tok(6, 7, TokenType::Operator),
            tok(8, 9, TokenType::Number),
            tok(9, 10, TokenType::Punctuation),
        ]
    );
}

#[test]
fn t_hl_4_no_grammar_is_plain() {
    assert_eq!(
        highlight_text("notes.txt", &["<b>".into()]),
        vec![Vec::<LineToken>::new()]
    );
    assert_eq!(highlight_text("a.ts", &[]), Vec::<Vec<LineToken>>::new());
}

#[test]
fn t_hl_5_fence_language() {
    use Language::*;
    let got: Vec<_> = [
        "typescript",
        "ts",
        "TS",
        "Typescript",
        "sh",
        "jsx",
        "js",
        "cpp",
        "c++",
        "diff",
        "",
    ]
    .iter()
    .map(|n| fence_language(n))
    .collect();
    assert_eq!(
        got,
        vec![
            Some(Typescript),
            Some(Typescript),
            Some(Typescript),
            None,
            Some(Bash),
            Some(Tsx),
            Some(Javascript),
            Some(Cpp),
            None,
            None,
            None
        ]
    );
}

#[test]
fn t_hl_6_detect_language() {
    use Language::*;
    let got: Vec<_> = ["a/.bashrc", ".gitignore", "Makefile", "X.HPP", "x.jsonc", ".prettierrc"]
        .iter()
        .map(|p| detect_language(p))
        .collect();
    assert_eq!(got, vec![Some(Bash), None, None, Some(Cpp), Some(Json), Some(Json)]);
}

#[test]
fn token_ranges_are_byte_offsets() {
    // "é" is 2 bytes, "😀" is 4 (2 UTF-16 units)
    let got = sloppy_diff::token_ranges(Language::Typescript, "'é😀' + x").unwrap();
    assert_eq!(
        got,
        vec![
            (0, 8, TokenType::String),
            (9, 10, TokenType::Operator),
            (11, 12, TokenType::Identifier)
        ]
    );
    assert_eq!(
        sloppy_diff::highlight_block(Language::Json, "1"),
        Some(vec![(0, 1, TokenType::Number)])
    );
}

// ---- whole file ----

const HEADER: &str = "diff --git a/f.ts b/f.ts\n--- a/f.ts\n+++ b/f.ts\n";

fn whole(text: &[&str]) -> WholeFile {
    WholeFile {
        text: text.iter().map(|s| s.to_string()).collect(),
        tokens: text.iter().map(|_| vec![]).collect(),
    }
}

fn numbered(lines: &[DiffLine]) -> Vec<String> {
    lines
        .iter()
        .map(|l| format!("{}:{}:{}", l.old.unwrap(), l.new.unwrap(), l.text))
        .collect()
}

#[test]
fn t_whole_1_fills_the_gaps() {
    let files = parse_diff(&format!("{HEADER}@@ -3 +3 @@\n-c\n+C\n@@ -8,0 +9 @@\n+i\n"));
    let gaps = gaps_of(&files[0].hunks, &whole(&["a", "b", "C", "d", "e", "f", "g", "h", "i"])).unwrap();
    let before: Vec<_> = gaps.before.iter().map(|g| numbered(g)).collect();
    assert_eq!(
        before,
        vec![
            vec!["1:1:a", "2:2:b"],
            vec!["4:4:d", "5:5:e", "6:6:f", "7:7:g", "8:8:h"]
        ]
    );
    assert_eq!(gaps.after, vec![]);
}

#[test]
fn t_whole_2_shifts_old_numbers() {
    let files = parse_diff(&format!("{HEADER}@@ -0,0 +1,2 @@\n+x\n+y\n"));
    let gaps = gaps_of(&files[0].hunks, &whole(&["x", "y", "a", "b"])).unwrap();
    assert_eq!(numbered(&gaps.after), vec!["1:3:a", "2:4:b"]);
}

#[test]
fn t_whole_3_gives_up_on_a_changed_file() {
    let files = parse_diff(&format!("{HEADER}@@ -3 +3 @@\n-c\n+C\n@@ -8,0 +9 @@\n+i\n"));
    assert_eq!(gaps_of(&files[0].hunks, &whole(&["a", "b", "c"])), None);
}

#[test]
fn gaps_carry_the_whole_file_tokens() {
    let files = parse_diff(&format!("{HEADER}@@ -2 +2 @@\n-b\n+B\n"));
    let mut file = whole(&["a", "B", "c"]);
    file.tokens[0] = vec![tok(0, 1, TokenType::Identifier)];
    let gaps = gaps_of(&files[0].hunks, &file).unwrap();
    assert_eq!(gaps.before[0][0].tokens, vec![tok(0, 1, TokenType::Identifier)]);
    assert_eq!(numbered(&gaps.after), vec!["3:3:c"]);
}

#[tokio::test]
async fn t_whole_4_get_whole_file() {
    let repo = TestRepo::new("wp7-whole");
    repo.git(&["init", "-q"]);
    let root = repo.root();
    for (name, text) in [("a.ts", "a\nb\n"), ("b.ts", "a\nb"), ("c.ts", "")] {
        std::fs::write(format!("{root}/{name}"), text).unwrap();
    }
    let a = get_whole_file(root, "", "a.ts").await.unwrap();
    assert_eq!(a.text, vec!["a", "b"]);
    assert_eq!(
        a.tokens,
        vec![
            vec![tok(0, 1, TokenType::Identifier)],
            vec![tok(0, 1, TokenType::Identifier)]
        ]
    );
    assert_eq!(get_whole_file(root, "", "b.ts").await.unwrap().text, vec!["a", "b"]);
    let c = get_whole_file(root, "", "c.ts").await.unwrap();
    assert_eq!(c.text, vec![""]);
    assert_eq!(c.tokens, vec![vec![]]);

    match get_whole_file(root, "", "x.ts").await {
        Err(Error::NotFound(m)) => assert_eq!(m, "x.ts isn't there anymore"),
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        get_whole_file(root, "", "../x.ts").await,
        Err(Error::BadRequest(_))
    ));
    assert!(matches!(
        get_whole_file(root, "-x", "a.ts").await,
        Err(Error::BadRequest(_))
    ));

    repo.git(&["add", "a.ts"]);
    repo.commit("one");
    assert_eq!(get_whole_file(root, "HEAD", "a.ts").await.unwrap().text, vec!["a", "b"]);
}

/// D3a-R66: html/svelte files read both sides, so a hunk inside `<style>` is read as style, not markup.
#[tokio::test]
async fn highlight_files_reads_sources_for_embedding_languages() {
    let repo = TestRepo::new("wp7-files");
    repo.git(&["init", "-q"]);
    let root = repo.root();
    let page = |last: &str| format!("<style>\na {{}}\nb {{}}\nc {{}}\nd {{}}\ne {{}}\n{last} {{}}\n</style>\n");
    std::fs::write(format!("{root}/p.html"), page("f")).unwrap();
    std::fs::write(format!("{root}/a.ts"), "let a = 1;\n").unwrap();
    repo.git(&["add", "."]);
    repo.commit("one");
    std::fs::write(format!("{root}/p.html"), page("g")).unwrap();
    std::fs::write(format!("{root}/a.ts"), "let a = 2;\n").unwrap();

    let mut files = parse_diff(&sloppy_git::read_diff(root, "", "").await.unwrap());
    sloppy_diff::highlight_files(root, "", "", &mut files).await;
    let html = files.iter().find(|f| f.new_path == "p.html").unwrap();
    assert_eq!(html.hunks[0].old_start, 4);
    assert!(
        html.hunks[0].lines.iter().all(|l| !l.tokens.is_empty()),
        "{:?}",
        html.hunks[0].lines
    );
    let ts = files.iter().find(|f| f.new_path == "a.ts").unwrap();
    assert_eq!(ts.language.as_deref(), Some("typescript"));
    assert!(ts.hunks[0].lines.iter().all(|l| !l.tokens.is_empty()));

    // without the sources the same hunk reads as markup text, which has no tokens
    let mut bare = html.clone();
    highlight_file(&mut bare, None);
    let text_lines = bare.hunks[0].lines.iter().filter(|l| l.text != "</style>");
    assert!(
        text_lines.clone().all(|l| l.tokens.is_empty()),
        "{:?}",
        bare.hunks[0].lines
    );
}
