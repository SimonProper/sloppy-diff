//! owner: refs-svg — upstream 35eaee8 `src/lib/server/skills.ts`
//! What the app teaches the agents it runs, each a markdown file in `assets/skills` with a name, a line on
//! when it's for, and whether it's always in force. One that's always in force goes in the system prompt
//! whole, it shapes every answer; the others are only named there, with where to read them, so they cost
//! nothing until they're wanted and can be as long as they need to be.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use sloppy_core::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub always: bool,
    pub body: String,
}

const FILES: &[&str] = &[
    include_str!("../assets/skills/refs.md"),
    include_str!("../assets/skills/diagrams.md"),
];

/// A skill's file: its `---` header of `key: value` lines, then what it says.
pub fn parse_skill(text: &str) -> Result<Skill> {
    let rest = text
        .strip_prefix("---\n")
        .ok_or_else(|| Error::msg("A skill starts with a --- header"))?;
    let (head, body) = rest
        .split_once("\n---\n")
        .ok_or_else(|| Error::msg("A skill starts with a --- header"))?;
    let value = |key: &str| {
        head.lines()
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.trim() == key)
            .map(|(_, v)| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let (Some(name), Some(description)) = (value("name"), value("description")) else {
        return Err(Error::msg("A skill has a name and a description"));
    };
    Ok(Skill {
        name,
        description,
        always: value("always").as_deref() == Some("true"),
        body: body.trim().into(),
    })
}

pub static SKILLS: LazyLock<Vec<Skill>> = LazyLock::new(|| {
    FILES
        .iter()
        .map(|f| parse_skill(f).expect("an app skill parses"))
        .collect()
});

/// where a skill read when it's wanted is written, in `dir`
fn path_of(dir: &Path, skill: &Skill) -> PathBuf {
    dir.join(format!("{}.md", skill.name))
}

/// The skills as the system prompt tells them: the ones always in force whole, the others by name and when
/// they're for, read from `dir` when they're wanted. Without `dir`, for an agent that can't be relied on to
/// read one, every one of them whole.
pub fn skills_prompt(dir: Option<&Path>, skills: &[Skill]) -> String {
    let mut parts: Vec<String> = (skills.iter())
        .filter(|s| s.always || dir.is_none())
        .map(|s| s.body.clone())
        .collect();
    if let Some(dir) = dir {
        let named: Vec<String> = (skills.iter())
            .filter(|s| !s.always)
            .map(|s| format!("- {}, {}: {}", s.name, path_of(dir, s).display(), s.description))
            .collect();
        if !named.is_empty() {
            parts.push(format!(
                "Skills, each a file to read in full before you do what it's for:\n{}",
                named.join("\n")
            ));
        }
    }
    parts.join("\n\n")
}

/// The skills read when they're wanted, written to `dir` for the agent to read them there.
pub async fn write_skills(dir: &Path, skills: &[Skill]) -> Result<()> {
    tokio::fs::create_dir_all(dir).await?;
    for s in skills.iter().filter(|s| !s.always) {
        tokio::fs::write(path_of(dir, s), format!("{}\n", s.body)).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn always() -> Skill {
        parse_skill("---\nname: refs\ndescription: how to point at code\nalways: true\n---\n\nWrite path:line.\n")
            .unwrap()
    }
    fn named() -> Skill {
        parse_skill("---\nname: diagrams\ndescription: drawing: when it helps\n---\n# Drawing\n").unwrap()
    }

    #[test]
    fn reads_a_header_a_value_with_a_colon_in_it_too_and_what_it_says() {
        assert_eq!(
            always(),
            Skill {
                name: "refs".into(),
                description: "how to point at code".into(),
                always: true,
                body: "Write path:line.".into()
            }
        );
        assert_eq!(named().description, "drawing: when it helps");
        assert!(!named().always);
        assert!(parse_skill("# no header").is_err());
    }

    #[test]
    fn tells_one_always_in_force_whole_and_names_the_others_with_where_to_read_them() {
        let prompt = skills_prompt(Some(Path::new("/s")), &[always(), named()]);
        assert!(prompt.contains("Write path:line."));
        assert!(prompt.contains("- diagrams, /s/diagrams.md: drawing: when it helps"));
        assert!(!prompt.contains("# Drawing"));
    }

    #[test]
    fn tells_every_one_whole_without_a_folder_to_read_them_from() {
        let prompt = skills_prompt(None, &[always(), named()]);
        assert!(prompt.contains("# Drawing"));
        assert!(!prompt.contains("/diagrams.md"));
    }

    #[test]
    fn has_the_apps_own() {
        let mut names: Vec<_> = SKILLS.iter().map(|s| s.name.as_str()).collect();
        names.sort();
        assert_eq!(names, ["diagrams", "refs"]);
    }
}
