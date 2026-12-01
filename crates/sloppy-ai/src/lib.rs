//! owner: P0 (frozen wiring; D4-WP0 adds the API switch in W1, INT after) — 40 §2
//! Claude/Codex CLI runner (`AgentEvent`), job queue, guides.
//! Types and pure fns are always exported; the API calls `fake` while fixtures are on (04 §2.5, gaps/INT-fixtures.md).

mod agent;
mod claude;
mod codex;
pub mod guide;
pub mod images;
mod jobs;
mod provider;

pub mod fake;

use std::sync::Arc;

use futures::Stream;
use sloppy_core::Result;
use sloppy_core::types::{AgentProvider, Guide, GuideEvent, GuideListing};
use tokio_util::sync::CancellationToken;

pub use crate::agent::{AgentEvent, AgentEvents, AgentOptions, AgentRun, BlockKind, Channel, ContentBlock};
pub use crate::guide::{BranchStatus, GuideProgress, GuideRange, KINDS, RangeInfo, order_sections};
pub use crate::jobs::{Job, JobEvent, JobQueue, watch_job};
pub use crate::provider::{AGENT_PROVIDERS, PROVIDER_PREF, Purpose, provider_label};

// pure (INT, 07 §6.2): real under fixtures too
pub use crate::{
    claude::describe_tool,
    guide::store::{prepare_guide, reconcile},
    provider::provider_from_pref,
};

sloppy_core::io_fns! { agent, fake;
    pub async fn run_agent(o: AgentOptions) -> Result<AgentRun>;
}

sloppy_core::io_fns! { guide::api, fake;
    pub fn cancel_guide(repo: &str, start: &str, stop: &str);
    pub async fn delete_saved_guide(repo: &str, start: &str, stop: &str) -> Result<()>;
    pub try_stream fn follow_guide(repo: &str, start: &str, stop: &str, cancel: CancellationToken)
        -> Result<impl Stream<Item = GuideProgress> + Send + 'static + use<>>;
    pub async fn generate_guide(repo: &str, start: &str, stop: &str, pr: Option<u64>, previous: Option<(String, String)>) -> Result<GuideRange>;
    pub async fn get_branch(repo: &str, branch: &str) -> Result<BranchStatus>;
    pub async fn get_range(repo: &str, start: &str, stop: &str) -> Result<RangeInfo>;
}

sloppy_core::io_fns! { guide, fake;
    pub fn cancel_job(root: &str, start: &str, stop: &str);
    pub fn get_job(root: &str, start: &str, stop: &str) -> Option<Arc<Job<GuideEvent>>>;
    pub fn start_guide(root: &str, start: &str, stop: &str, pr: Option<u64>, previous: Option<(String, String)>, provider: AgentProvider) -> Arc<Job<GuideEvent>>;
}

sloppy_core::io_fns! { guide::store, fake;
    pub async fn delete_guide(root: &str, start: &str, stop: &str) -> Result<()>;
    pub async fn guide_ending_at(root: &str, tips: &[String]) -> Option<Guide>;
    pub async fn guide_of_pr(root: &str, pr: u64) -> Option<Guide>;
    pub async fn list_guides() -> Vec<GuideListing>;
    pub async fn load_guide(root: &str, start: &str, stop: &str) -> Option<Guide>;
    pub async fn save_guide(g: &Guide) -> Result<()>;
}

sloppy_core::io_fns! { provider, fake;
    pub fn default_provider() -> Result<AgentProvider>;
    pub fn get_agent_provider() -> Result<AgentProvider>;
    pub fn model_for(p: AgentProvider, purpose: Purpose) -> Option<String>;
    pub fn set_agent_provider(p: AgentProvider) -> Result<AgentProvider>;
}
