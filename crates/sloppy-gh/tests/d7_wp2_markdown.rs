//! owner: D7-WP2 — 70 §9.8 `github_markdown` goldens (github-markdown.test)
use sloppy_gh::github_markdown;

const ID: &str = "83990db3-511c-48e1-824f-ba7f12181d6b";

fn signed(amp: &str) -> String {
    format!("https://private-user-images.githubusercontent.com/1/2-{ID}.png?jwt=x{amp}y=1")
}

#[test]
fn raw_html_keeps_content_not_scripts() {
    let md = [
        r#"<p class="fixed inset-0" id="page" style="color:red" onclick="x()">Hi</p>"#,
        "<script>alert(1)</script>",
        r#"<a href="javascript:alert(1)">bad</a>"#,
        r#"<input type="text" value="x">"#,
        r#"<img src="https://evil.example/track.gif">"#,
        r#"<img src="http://private-user-images.githubusercontent.com/1.png">"#,
        r#"<img src="https://github.com.evil.example/x.png">"#,
        r#"<video src="https://evil.example/v.mp4"></video>"#,
        "<details><summary>Notes</summary><p>kept</p></details>",
    ]
    .join("\n");
    let out = github_markdown(&md, "");
    assert_eq!(out, "Hi\n\nbad\n\n**Notes**\n\nkept");
    assert!(!out.contains("alert") && !out.contains("![") && !out.contains("Video"));
}

#[test]
fn single_newline_is_a_break() {
    assert_eq!(github_markdown("one\ntwo\n\nthree", ""), "one\\\ntwo\n\nthree");
}

#[test]
fn uploads() {
    let id84 = ID.replacen("83", "84", 1);
    let video = format!("https://private-user-images.githubusercontent.com/1/3-{id84}.mp4?jwt=v");
    let md = [
        format!("![shot](https://github.com/user-attachments/assets/{ID})"),
        String::new(),
        format!(r#"<img width="300" alt="raw" src="https://github.com/user-attachments/assets/{ID}" />"#),
        String::new(),
        format!("https://github.com/user-attachments/assets/{id84}"),
        String::new(),
        "![badge](https://img.shields.io/x.svg?a=1&b=2)".into(),
        String::new(),
        "![gone](https://evil.example/x.png)".into(),
    ]
    .join("\n");
    let s = signed("&amp;");
    let html = [
        format!(r#"<p><a href="{s}"><img src="{s}" alt="shot"></a></p>"#),
        format!(r#"<img width="300" src="{s}">"#),
        format!(r#"<video src="{video}"></video>"#),
        r#"<img src="https://camo.githubusercontent.com/abc" data-canonical-src="https://img.shields.io/x.svg?a=1&amp;b=2">"#.into(),
    ]
    .concat();
    let out = github_markdown(&md, &html);
    let s = signed("&");
    assert_eq!(
        out,
        [
            format!("![shot](<{s}>)"),
            format!("![raw](<{s}>)"),
            format!("[▶ Video](<{video}>)"),
            "![badge](<https://camo.githubusercontent.com/abc>)".into(),
        ]
        .join("\n\n")
    );
    assert!(!out.contains("evil") && !out.contains("gone"));
}

#[test]
fn refs_and_emoji() {
    let md = "Thanks @dziemba :tada: see #12928, cli/cli#7 and 173c7ba0eda9, CVE-2026-2454. Not @nobody, #99, 1234567 or :nope:\n\n`@dziemba #12928`";
    let html = [
        r#"<a class="user-mention notranslate" href="https://github.com/dziemba">@dziemba</a>"#,
        r#"<a class="issue-link js-issue-link" href="https://github.com/cli/cli/issues/12928">#12928</a>"#,
        r#"<a class="issue-link" href="https://github.com/cli/cli/issues/7">cli/cli#7</a>"#,
        r#"<a class="commit-link" href="https://github.com/cli/cli/commit/173c7ba0eda984c9b26c150f5055efb180aeaf74"><tt>173c7ba</tt></a>"#,
        r#"<a title="CVE-2026-2454" data-hovercard-type="advisory" href="https://github.com/advisories/GHSA-3cx3-rw7f-7q37">CVE-2026-2454</a>"#,
        r#"<g-emoji class="g-emoji" alias="tada">🎉</g-emoji>"#,
    ]
    .concat();
    assert_eq!(
        github_markdown(md, &html),
        "Thanks [@dziemba](<https://github.com/dziemba>) 🎉 see [#12928](<https://github.com/cli/cli/issues/12928>), [cli/cli#7](<https://github.com/cli/cli/issues/7>) and [173c7ba0eda9](<https://github.com/cli/cli/commit/173c7ba0eda984c9b26c150f5055efb180aeaf74>), [CVE-2026-2454](<https://github.com/advisories/GHSA-3cx3-rw7f-7q37>). Not @nobody, #99, 1234567 or :nope:\n\n`@dziemba #12928`"
    );
}

#[test]
fn callouts() {
    assert_eq!(
        github_markdown("> [!WARNING]\n> Careful\n\n> [!note]\n>\n> Aside\n\n> plain", ""),
        "> **Warning**\n>\n> Careful\n\n> **Note**\n>\n> Aside\n\n> plain"
    );
}

#[test]
fn task_lists() {
    assert_eq!(
        github_markdown("- [x] done\n- [ ] todo\n- [link](https://a.example)", ""),
        "- [x] done\n- [ ] todo\n- [link](<https://a.example>)"
    );
}

#[test]
fn code() {
    assert_eq!(
        github_markdown("```ts\nconst a = \"<b> & 'c'\"\n```", ""),
        "```typescript\nconst a = \"<b> & 'c'\"\n```"
    );
    assert_eq!(github_markdown("```diff\n-a < b\n```", ""), "```\n-a < b\n```");
    assert_eq!(github_markdown("<pre lang=\"constructor\">x</pre>", ""), "```\nx\n```");
}

fn blob(removed: &[&str], added: &[&str]) -> String {
    let mut s =
        String::from(r#"<div class="my-2 border rounded-2 js-suggested-changes-blob diff-view" id=""><table><tbody>"#);
    for l in removed {
        s += &format!(
            r#"<tr><td class="blob-num blob-num-deletion" data-line-number="1"></td><td class="blob-code-inner blob-code-deletion js-blob-code-deletion">{l}</td></tr>"#
        );
    }
    for l in added {
        s += &format!(r#"<tr><td class="blob-code-inner blob-code-addition">{l}</td></tr>"#);
    }
    s + "</tbody></table></div>"
}

#[test]
fn suggestions() {
    let html = blob(
        &[
            r#"<span class="pl-s1">b</span> := <span class="x">2</span>"#,
            "c := &quot;4&quot;",
        ],
        &["b, c := 3, 4"],
    ) + &blob(&[""], &[]);
    assert_eq!(
        github_markdown(
            "Shorter:\n\n```suggestion\nb, c := 3, 4\n```\n\nAnd:\n\n```suggestion\n```",
            &html
        ),
        "Shorter:\n\n**Suggested change**\n\n```diff\n-b := 2\n-c := \"4\"\n+b, c := 3, 4\n```\n\nAnd:\n\n**Suggested change**\n\n```diff\n-\n```"
    );
    assert_eq!(
        github_markdown("```suggestion\n<b>\n```", ""),
        "**Suggested change**\n\n```diff\n+<b>\n```"
    );
}

#[test]
fn reference_boundaries_and_existing_links() {
    let html = concat!(
        r#"<a class="user-mention" href="https://github.com/a">@a</a>"#,
        r#"<a class="team-mention" href="https://github.com/orgs/a/teams/b">@a/b</a>"#,
        r#"<a class="issue-link" href="https://github.com/o/r/issues/7">#7</a>"#,
        r#"<g-emoji alias="tada">🎉</g-emoji>"#,
    );
    assert_eq!(
        github_markdown("x@a /@a .@a -@a #7x #7/ @a/b/c :tada:x é@a", html),
        "x@a /@a .@a -@a #7x #7/ @a/b/c :tada:x é[@a](<https://github.com/a>)"
    );
    assert_eq!(
        github_markdown(
            "[@a :tada:](https://example.com) `@a :tada:` <a href='https://example.com'>@a</a>",
            html
        ),
        "[@a :tada:](<https://example.com>) `@a :tada:` [@a](<https://example.com>)"
    );
    assert_eq!(
        github_markdown("@a/b #7 :tada:", html),
        "[@a/b](<https://github.com/orgs/a/teams/b>) [#7](<https://github.com/o/r/issues/7>) 🎉"
    );
}

#[test]
fn autolinks_use_shared_boundaries() {
    assert_eq!(
        github_markdown(
            "https://example.com/a(b). www.example.com! a@example.com bare.example",
            ""
        ),
        "[https://example.com/a(b)](<https://example.com/a(b)>). [www.example.com](<http://www.example.com>)! [a@example.com](<mailto:a@example.com>) bare.example"
    );
}

#[test]
fn nested_and_marker_only_alerts() {
    assert_eq!(github_markdown("> [!TIP]", ""), "> **Tip**");
    assert_eq!(github_markdown("> [!NOTE] extra", ""), "> \\[!NOTE\\] extra");
    assert_eq!(
        github_markdown("> [!IMPORTANT]\n> outer\n>\n> > [!caution]\n> > inner", ""),
        "> **Important**\n>\n> outer\n>\n> > **Caution**\n> >\n> > inner"
    );
}

#[test]
fn task_markers_only_at_item_start() {
    assert_eq!(
        github_markdown("- [X] done\n  - [ ] child\n- later [x] text\n\n[x] plain", ""),
        "- [x] done\n  - [ ] child\n- later \\[x\\] text\n\n\\[x\\] plain"
    );
}

#[test]
fn raw_and_markdown_suggestions_share_document_order() {
    let html = blob(&["first"], &[]) + &blob(&[], &[]) + &blob(&["third"], &[]);
    assert_eq!(
        github_markdown(
            "<pre lang='suggestion'>one\n</pre>\n\n```suggestion\ntwo\n```\n\n```suggestion\n```",
            &html
        ),
        "**Suggested change**\n\n```diff\n-first\n+one\n```\n\n**Suggested change**\n\n```diff\n+two\n```\n\n**Suggested change**\n\n```diff\n-third\n```"
    );
}

#[test]
fn table_alignment_padding_and_inline_cells() {
    assert_eq!(
        github_markdown(
            "<table><caption>Cap</caption><thead><tr><th align='left'>A</th><th align='center'>B</th><th align='right'>C</th></tr></thead><tbody><tr><td><b>x|y</b><br>z</td></tr></tbody></table>",
            ""
        ),
        "Cap\n\n| A | B | C |\n| :-- | :-: | --: |\n| **x\\|y** z |  |  |"
    );
}

#[test]
fn text_cannot_reintroduce_markdown_structure() {
    let md = "<p># heading</p><p>- item</p><p>12) item</p><p>&amp;amp; &lt;img src=x&gt; [x] *a* ~b~</p>";
    assert_eq!(
        github_markdown(md, ""),
        "\\# heading\n\n\\- item\n\n12\\) item\n\n\\&amp; \\<img src=x\\> \\[x\\] \\*a\\* \\~b\\~"
    );
}

#[test]
fn long_backtick_runs_cannot_close_fences() {
    assert_eq!(
        github_markdown("<pre lang='rust'>a ``` b\n</pre>", ""),
        "````rust\na ``` b\n````"
    );
    assert_eq!(github_markdown("<p><code>`x`</code></p>", ""), "`` `x` ``");
}

#[test]
fn adjacent_unwrapped_nodes_cannot_form_entities() {
    assert_eq!(github_markdown("<p>&amp;co<span>p</span>y;</p>", ""), "\\&copy;");
}

#[test]
fn github_metadata_uses_javascript_ascii_word_boundaries() {
    assert_eq!(
        github_markdown("@a", r#"<a class="éuser-mentioné" href="https://github.com/a">@a</a>"#),
        "[@a](<https://github.com/a>)"
    );
}

#[test]
fn host_allowlist_checks_parsed_host_and_scheme() {
    for src in [
        "https://github.com/x",
        "https://camo.githubusercontent.com/x",
        "https://GITHUB.COM/x",
    ] {
        assert!(github_markdown(&format!("<img src='{src}'>"), "").starts_with("![]("));
    }
    for src in [
        "http://github.com/x",
        "//github.com/x",
        "https://github.com@evil.example/x",
        "https://githubusercontent.com/x",
        "https://github.com.evil.example/x",
        "data:image/png,x",
        "/x",
    ] {
        assert_eq!(github_markdown(&format!("<img src='{src}'>"), ""), "", "{src}");
    }
}

#[test]
fn destinations_and_titles_keep_entity_text_literal() {
    // validated as a githubusercontent host; kit must not decode `&sol;` into `/` and load evil.example
    let src = "https://evil.example&sol;.githubusercontent.com/x.png";
    let out = github_markdown(
        &format!("<img src=\"{}\" title=\"a&amp;lt;b\">", src.replace('&', "&amp;")),
        "",
    );
    assert_eq!(
        out,
        "![](<https://evil.example\\&sol;.githubusercontent.com/x.png> \"a\\&lt;b\")"
    );
    let dest = pulldown_cmark::Parser::new(&out).find_map(|e| match e {
        pulldown_cmark::Event::Start(pulldown_cmark::Tag::Image { dest_url, .. }) => Some(dest_url.to_string()),
        _ => None,
    });
    assert_eq!(dest.as_deref(), Some(src));
}

#[test]
fn trailing_hash_cannot_close_a_heading() {
    assert_eq!(github_markdown("## a \\#\n\n## C#", ""), "## a \\#\n\n## C\\#");
}
