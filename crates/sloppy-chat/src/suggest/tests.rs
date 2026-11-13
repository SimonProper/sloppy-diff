use sloppy_core::types::Side;

use super::*;

fn review(path: &str, side: Side, line: Option<u32>, start_line: Option<u32>, body: &str) -> Suggestion {
    Suggestion::Review {
        path: path.into(),
        side,
        line,
        start_line,
        body: body.into(),
    }
}

// 50 §9.8 #1
#[test]
fn reads_review_and_reply_blocks() {
    let answer = [
        "Two things.",
        "```review path=src/a.ts line=12",
        "Name this `total`.",
        "```",
        "```review path=src/a.ts line=12-14",
        "Pull this out.",
        "```",
        "```review path=src/b.ts line=3 side=old",
        "Why was this removed?",
        "```",
        "```review path=\"docs/read me.md\"",
        "Mention the flag.",
        "```",
        "```reply thread=PRRT_kwDOabc",
        "Agreed, **fixed** below.",
        "```",
    ]
    .join("\n");
    assert_eq!(
        parse_suggestions(&answer),
        vec![
            review("src/a.ts", Side::New, Some(12), None, "Name this `total`."),
            review("src/a.ts", Side::New, Some(14), Some(12), "Pull this out."),
            review("src/b.ts", Side::Old, Some(3), None, "Why was this removed?"),
            review("docs/read me.md", Side::New, None, None, "Mention the flag."),
            Suggestion::Reply {
                thread: "PRRT_kwDOabc".into(),
                body: "Agreed, **fixed** below.".into()
            },
        ]
    );
}

// #2
#[test]
fn a_longer_fence_keeps_the_code_a_comment_quotes() {
    let answer = "````review path=a.ts line=1\nTry:\n```ts\nx()\n```\n````\nAfter.";
    let blocks = suggestion_blocks(answer);
    let Suggestion::Review { body, .. } = &blocks[0].suggestion else {
        panic!("{blocks:?}")
    };
    assert_eq!(body, "Try:\n```ts\nx()\n```");
    assert_eq!(
        format!("{}{}", &answer[..blocks[0].start], &answer[blocks[0].end..]),
        "After."
    );
}

// #3
#[test]
fn malformed_blocks_are_ignored() {
    let answer = [
        "```review line=3\nno path\n```",
        "```review path=a.ts line=x\nbad line\n```",
        "```review path=a.ts line=5-2\nbackwards\n```",
        "```review path=a.ts side=left\nbad side\n```",
        "```reply\nno thread\n```",
        "```review path=a.ts\n```",
        "```ts\nplain code\n```",
        "```review path=a.ts line=1\nnever closed",
    ]
    .join("\n");
    assert_eq!(parse_suggestions(&answer), vec![]);
}

// #4
#[test]
fn a_suggestion_quoted_inside_another_code_block_stays_in_it() {
    let answer = ["````md", "```review path=a.ts", "example", "```", "````"].join("\n");
    assert_eq!(parse_suggestions(&answer), vec![]);
}

// #5
#[test]
fn a_three_backtick_suggestion_quoting_code_ends_where_the_rendered_block_does() {
    let answer = ["```review path=a.ts", "Use", "```ts", "more", "```", "after"].join("\n");
    assert_eq!(
        suggestion_blocks(&answer),
        vec![SuggestionBlock {
            suggestion: review("a.ts", Side::New, None, None, "Use\n```ts\nmore"),
            start: 0,
            end: answer.find("after").unwrap(),
        }]
    );
}

// #6
#[test]
fn one_never_closed_does_not_swallow_the_next() {
    let answer = ["```review path=a.ts", "open", "", "```review path=b.ts", "b"].join("\n");
    assert_eq!(parse_suggestions(&answer), vec![]);
}

// #7
#[test]
fn a_malformed_attribute_turns_the_block_down_crlf_still_parses() {
    assert_eq!(parse_suggestions("```review path=a.ts line=12 - 14\nx\n```"), vec![]);
    assert_eq!(
        parse_suggestions("```review path=a.ts line=3\r\nx\r\n```\r\n"),
        vec![review("a.ts", Side::New, Some(3), None, "x")]
    );
}
