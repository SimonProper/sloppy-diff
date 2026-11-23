//! owner: C-WP3 — 02 §3.4 (behaviour D4)

use serde::{Deserialize, Serialize};

use super::provider::AgentProvider;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SectionKind {
    Core,
    Supporting,
    Chore,
}

pub const KINDS: [(SectionKind, &str); 3] = [
    (SectionKind::Core, "Core"),
    (SectionKind::Supporting, "Supporting"),
    (SectionKind::Chore, "Chores"),
];

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideNote {
    pub hunk: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideSection {
    /// "s1".. or "other"
    pub id: String,
    pub title: String,
    pub kind: SectionKind,
    /// markdown
    pub rationale: String,
    #[serde(default)]
    pub commits: Vec<String>,
    /// hunk ids, reading order (persisted, C-R20)
    pub hunks: Vec<String>,
    #[serde(default)]
    pub notes: Vec<GuideNote>,
    /// derived
    #[serde(default, skip_serializing)]
    pub changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideDraftSection {
    pub title: String,
    pub kind: SectionKind,
    pub rationale: String,
    #[serde(default)]
    pub commits: Vec<String>,
    pub hunks: Vec<String>,
    #[serde(default)]
    pub notes: Vec<GuideNote>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideDraft {
    pub title: String,
    pub summary: String,
    pub sections: Vec<GuideDraftSection>,
}

/// <repoDir>/<start>..<stop>.json (tab JSON). Old files may carry summaryHtml/html: ignored.
/// `version` 2 is an update of an earlier guide: its sections keep the ids they are stored with, where a
/// version 1's are numbered by position when it's read (`prepare_guide`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Guide {
    pub version: u32,
    pub repo: String,
    pub start: String,
    pub stop: String,
    pub created_at: String,
    pub model: String,
    /// None = Claude
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<AgentProvider>,
    /// the pull request it was written for: its guide is found again after a push
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<u64>,
    /// the `marks_key` of the guide this one updates, so the reader's marks carry over
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_key: Option<String>,
    pub title: String,
    pub summary: String,
    pub sections: Vec<GuideSection>,
    /// derived
    #[serde(default, skip_serializing)]
    pub earlier: bool,
    /// derived
    #[serde(default, skip_serializing)]
    pub changed: u32,
}

impl Guide {
    /// What the reader's reviewed marks and open steps are kept under.
    pub fn marks_key(&self) -> String {
        self.review_key
            .clone()
            .unwrap_or_else(|| format!("{}:{}..{}:{}", self.repo, self.start, self.stop, self.created_at))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideListing {
    pub repo: String,
    pub title: String,
    pub start: String,
    pub stop: String,
    pub created_at: String,
    pub sections: u32,
}

/// Implements `sloppy_ai::JobEvent` (D4): is_final = Done|Error, failed(m) = Error{message: m}.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum GuideEvent {
    Status { text: String },
    Tool { text: String },
    Done { start: String, stop: String },
    Error { message: String },
}

/// StepChip props (D2's `step_chip`; D4 builds them): another step a file is read in.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepChip {
    pub n: u32,
    pub title: String,
    /// element key scrolled to on press: the file in that step, or the step once reviewed
    pub target: String,
    pub done: bool,
}

/// Core, then Supporting, then Chore; stable within each kind.
pub fn order_sections(sections: &[GuideSection]) -> Vec<GuideSection> {
    KINDS
        .iter()
        .flat_map(|(kind, _)| sections.iter().filter(move |s| s.kind == *kind).cloned())
        .collect()
}
