//! owner: D5-WP1 — 50 §6.5: Mentionable, Mention, people_on, mentions_for

use sloppy_core::types::PullRequest;

/// What `@` can mention in a field; the page sets it (D1-R89).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mentionable {
    pub files: Vec<String>,
    pub people: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MentionKind {
    File,
    Person,
    /// a `/` command of the agent's: `text` is `/name`, put in as typed text and not as a pill
    Command,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mention {
    pub kind: MentionKind,
    pub label: String,
    pub detail: Option<String>,
    pub text: String,
}

/// D5-R45.
pub fn people_on(pr: &PullRequest) -> Vec<String> {
    let comments = pr.comments.iter().chain(pr.threads.iter().flat_map(|t| &t.comments));
    let names = std::iter::once(&pr.author)
        .chain(pr.reviewers.iter().map(|r| &r.name))
        .chain(comments.map(|c| &c.author));
    let mut people: Vec<String> = Vec::new();
    for name in names {
        if !name.is_empty() && !people.contains(name) {
            people.push(name.clone());
        }
    }
    people
}

/// D5-R45; the old default `limit` is 8.
pub fn mentions_for(q: &str, m: &Mentionable, limit: usize) -> Vec<Mention> {
    let q = q.to_lowercase();
    let people = m.people.iter().map(|login| Mention {
        kind: MentionKind::Person,
        label: login.clone(),
        detail: None,
        text: format!("@{login}"),
    });
    let files = m.files.iter().map(|path| {
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        Mention {
            kind: MentionKind::File,
            label: name.into(),
            detail: Some(dir.into()),
            text: path.clone(),
        }
    });
    let rank = |m: &Mention| {
        let name = m.label.to_lowercase();
        if name.starts_with(&q) {
            Some(0)
        } else if name.contains(&q) {
            Some(1)
        } else {
            m.text.to_lowercase().contains(&q).then_some(2)
        }
    };
    let mut ranked: Vec<(u8, Mention)> = people.chain(files).filter_map(|m| Some((rank(&m)?, m))).collect();
    ranked.sort_by_key(|(r, _)| *r);
    ranked.into_iter().take(limit).map(|(_, m)| m).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_starting_with_the_query_first() {
        let m = Mentionable {
            files: vec!["src/lib/alpha.ts".into(), "README".into(), "al/x.ts".into()],
            people: vec!["bob".into(), "Alice".into()],
        };
        let got: Vec<(MentionKind, String, Option<String>, String)> = mentions_for("Al", &m, 8)
            .into_iter()
            .map(|m| (m.kind, m.label, m.detail, m.text))
            .collect();
        let file =
            |label: &str, dir: &str, path: &str| (MentionKind::File, label.into(), Some(dir.into()), path.into());
        assert_eq!(
            got,
            vec![
                (MentionKind::Person, "Alice".into(), None, "@Alice".into()),
                file("alpha.ts", "src/lib", "src/lib/alpha.ts"),
                file("x.ts", "al", "al/x.ts"),
            ]
        );
        assert_eq!(mentions_for("", &m, 2).len(), 2);
        assert_eq!(mentions_for("readme", &m, 8)[0].detail.as_deref(), Some(""));
    }
}
