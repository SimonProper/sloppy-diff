//! owner: D7-WP2 — 70 §6.6 D7-R50: what bodyHTML tells us

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use sloppy_core::js::js_trim;

fn re(p: &str) -> Regex {
    // These patterns are ported from JS, where word boundaries are ASCII-only.
    Regex::new(&p.replace(r"\b", r"(?-u:\b)")).unwrap()
}

static ATTR: LazyLock<Regex> = LazyLock::new(|| re(r#"([A-Za-z0-9_-]+)="([^"]*)""#));
static TAG: LazyLock<Regex> = LazyLock::new(|| re(r"<[^>]*>"));
static UPLOAD: LazyLock<Regex> = LazyLock::new(|| re(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}"));
static BLOB: LazyLock<Regex> = LazyLock::new(|| re(r#"class="[^"]*\bjs-suggested-changes-blob\b"#));
static DELETION: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)<td\b[^>]*\bblob-code-deletion\b[^>]*>(.*?)</td>"));
static MEDIA: LazyLock<Regex> = LazyLock::new(|| re(r"<(img|video)\b([^>]*)>"));
static ANCHOR: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)<a\b([^>]*)>(.*?)</a>"));
static EMOJI: LazyLock<Regex> = LazyLock::new(|| re(r"<g-emoji\b([^>]*)>([^<]*)</g-emoji>"));
static COMMIT_CLASS: LazyLock<Regex> = LazyLock::new(|| re(r"\bcommit-link\b"));
static REF_CLASS: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:user-mention|team-mention|issue-link)\b"));

pub(super) struct Upload {
    pub src: String,
    pub video: bool,
}

/// What only GitHub knows about a comment, read off its own rendering of it.
#[derive(Default)]
pub(super) struct Known {
    /// an upload's id → the signed URL it loads from
    pub uploads: HashMap<String, Upload>,
    /// an image from elsewhere → GitHub's proxy of it
    pub proxied: HashMap<String, String>,
    /// `@user`, `#12`, `owner/repo#12`, `CVE-…` as typed → where GitHub linked them
    pub refs: HashMap<String, String>,
    pub commits: Vec<String>,
    /// `tada` → 🎉
    pub emoji: HashMap<String, String>,
    /// the lines each ```suggestion replaces, in order
    pub replaced: Vec<Option<String>>,
}

pub(super) fn decode(html: &str) -> String {
    html.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn code_text(html: &str) -> String {
    decode(&TAG.replace_all(html, ""))
}

fn attributes(tag: &str) -> HashMap<&str, String> {
    ATTR.captures_iter(tag)
        .map(|c| (c.get(1).unwrap().as_str(), decode(&c[2])))
        .collect()
}

pub(super) fn upload_id(s: &str) -> Option<&str> {
    UPLOAD.find(s).map(|m| m.as_str())
}

pub(super) fn known(html: &str) -> Known {
    let mut k = Known {
        replaced: BLOB
            .split(html)
            .skip(1)
            .map(|blob| {
                let rows: Vec<String> = DELETION.captures_iter(blob).map(|c| code_text(&c[1])).collect();
                (!rows.is_empty()).then(|| rows.join("\n"))
            })
            .collect(),
        ..Known::default()
    };
    for c in MEDIA.captures_iter(html) {
        let mut a = attributes(&c[2]);
        let Some(src) = a.remove("src") else { continue };
        if let Some(id) = upload_id(&src) {
            k.uploads.insert(
                id.to_string(),
                Upload {
                    src: src.clone(),
                    video: &c[1] == "video",
                },
            );
        }
        if let Some(original) = a.remove("data-canonical-src") {
            k.proxied.insert(original, src);
        }
    }
    for c in ANCHOR.captures_iter(html) {
        let mut a = attributes(&c[1]);
        let Some(href) = a.remove("href") else { continue };
        let class = a.remove("class").unwrap_or_default();
        if COMMIT_CLASS.is_match(&class) {
            k.commits.push(href);
        } else if REF_CLASS.is_match(&class) || a.get("data-hovercard-type").is_some_and(|c| c == "advisory") {
            k.refs.insert(js_trim(&code_text(&c[2])).to_string(), href);
        }
    }
    for c in EMOJI.captures_iter(html) {
        if let Some(alias) = attributes(&c[1]).remove("alias") {
            k.emoji.insert(alias, c[2].to_string());
        }
    }
    k
}

impl Known {
    /// `uploads[UPLOAD(src)].src ?? proxied[src] ?? src`
    pub fn resolve(&self, src: &str) -> String {
        upload_id(src)
            .and_then(|id| self.uploads.get(id))
            .map(|u| u.src.clone())
            .or_else(|| self.proxied.get(src).cloned())
            .unwrap_or_else(|| src.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_bodyhtml() {
        let k = known(concat!(
            r#"<img src="https://x.githubusercontent.com/83990db3-511c-48e1-824f-ba7f12181d6b?a=1&amp;b=2">"#,
            r#"<a class="team-mention" href="https://github.com/orgs/o/teams/t"> <b>@o/t</b> </a>"#,
            r#"<a href="https://nowhere">plain</a>"#,
            r#"<div class="js-suggested-changes-blob"><table></table></div>"#,
        ));
        assert_eq!(
            k.resolve("https://github.com/user-attachments/assets/83990db3-511c-48e1-824f-ba7f12181d6b"),
            "https://x.githubusercontent.com/83990db3-511c-48e1-824f-ba7f12181d6b?a=1&b=2"
        );
        assert_eq!(k.refs.len(), 1);
        assert_eq!(k.refs["@o/t"], "https://github.com/orgs/o/teams/t");
        assert_eq!(k.replaced, [None]);
        assert_eq!(k.resolve("x"), "x");
    }
}
