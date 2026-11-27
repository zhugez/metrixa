use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fmt,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

pub const SCHEMA_VERSION: u32 = 1;

macro_rules! unique_id {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub Uuid);
        impl $name {
            pub fn new() -> Self {
                Self(Uuid::new_v4())
            }
        }
        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}
unique_id!(ExperimentId);
unique_id!(TrialId);

pub fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u64::MAX as u128) as u64
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandSpec {
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentCapability {
    FileEdits,
    StructuredEvents,
    Tokens,
    ReportedCost,
    ToolEvents,
    Seed,
    Cancellation,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptTransport {
    #[default]
    Stdin,
    Argument,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentConfig {
    Pi {
        #[serde(default)]
        endpoint: Option<PiEndpoint>,
        executable: String,
        provider: String,
        model: String,
        #[serde(default)]
        thinking: Option<String>,
        #[serde(default)]
        tools: Vec<String>,
    },
    Executable {
        command: CommandSpec,
        #[serde(default)]
        version_command: Option<CommandSpec>,
        #[serde(default)]
        prompt_transport: PromptTransport,
    },
    Mock {
        #[serde(default)]
        edits: BTreeMap<String, String>,
        #[serde(default)]
        delay_ms: u64,
        #[serde(default)]
        exit_code: i32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PiEndpoint {
    pub base_url: String,
    pub api: String,
    pub api_key_env: String,
    pub context_window: u32,
    pub max_output_tokens: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SamplingProtocol {
    #[default]
    Unspecified,
    Independent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentProfile {
    pub schema_version: u32,
    pub id: String,
    pub agent: AgentConfig,
    #[serde(default)]
    pub system_prompt: Option<String>,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub context_files: BTreeMap<String, String>,
    #[serde(default)]
    pub environment: Vec<String>,
    #[serde(default)]
    pub external_state: Option<String>,
    #[serde(default)]
    pub sampling: SamplingProtocol,
    #[serde(default)]
    pub required_capabilities: Vec<AgentCapability>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkPolicy {
    #[default]
    None,
    Bridge,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ExecutionPolicy {
    Host {
        trusted: bool,
    },
    Container {
        image: String,
        cpus: f64,
        memory_mb: u64,
        pids: u32,
        #[serde(default)]
        network: NetworkPolicy,
    },
}

fn default_reference() -> String {
    "HEAD".into()
}
fn default_data_dir() -> PathBuf {
    ".metrixa".into()
}
fn default_timeout() -> u64 {
    300
}
fn default_output() -> usize {
    1_048_576
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub schema_version: u32,
    pub name: String,
    pub repository: PathBuf,
    #[serde(default = "default_reference")]
    pub reference: String,
    #[serde(default = "default_data_dir")]
    pub data_dir: PathBuf,
    pub execution: ExecutionPolicy,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
    #[serde(default = "default_output")]
    pub output_limit_bytes: usize,
    #[serde(default)]
    pub retain_workspaces: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvaluatorKind {
    Test,
    Build,
    Analysis,
    Assertion,
}
fn default_success_codes() -> Vec<i32> {
    vec![0]
}
fn default_failure_codes() -> Vec<i32> {
    vec![1]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evaluator {
    pub id: String,
    pub kind: EvaluatorKind,
    pub command: CommandSpec,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
    #[serde(default = "default_success_codes")]
    pub success_codes: Vec<i32>,
    #[serde(default = "default_failure_codes")]
    pub failure_codes: Vec<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub prompt: String,
    pub evaluators: Vec<Evaluator>,
    #[serde(default)]
    pub protected_paths: Vec<String>,
    #[serde(default)]
    pub origin: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskSuite {
    pub schema_version: u32,
    pub id: String,
    pub tasks: Vec<Task>,
}

fn default_repeats() -> u32 {
    1
}
fn default_concurrency() -> usize {
    1
}
fn default_seed() -> u64 {
    42
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperimentDefinition {
    pub schema_version: u32,
    pub name: String,
    pub suite: PathBuf,
    pub baseline: PathBuf,
    pub candidate: PathBuf,
    #[serde(default = "default_repeats")]
    pub repeats: u32,
    #[serde(default = "default_concurrency")]
    pub concurrency: usize,
    #[serde(default = "default_seed")]
    pub seed: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RepositorySnapshot {
    pub source: PathBuf,
    pub commit: String,
    pub tree: String,
    pub dirty: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvironmentSnapshot {
    pub os: String,
    pub architecture: String,
    pub metrixa_version: String,
    pub git_version: String,
    pub docker_version: Option<String>,
    pub container_image_id: Option<String>,
    pub environment_names: Vec<String>,
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExperimentVariant {
    pub id: String,
    pub profile: AgentProfile,
    pub profile_sha256: String,
    pub agent_version: Option<String>,
    pub capabilities: Vec<AgentCapability>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExperimentState {
    Planned,
    Running,
    Completed,
    Interrupted,
}
impl ExperimentState {
    pub fn permits(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Planned, Self::Running | Self::Interrupted)
                | (Self::Running, Self::Completed | Self::Interrupted)
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Experiment {
    pub schema_version: u32,
    pub id: ExperimentId,
    pub created_unix_ms: u64,
    pub state: ExperimentState,
    pub project: Project,
    pub repository: RepositorySnapshot,
    pub definition: ExperimentDefinition,
    pub suite: TaskSuite,
    pub variants: Vec<ExperimentVariant>,
    pub environment: EnvironmentSnapshot,
    pub diagnostic: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrialState {
    Planned,
    Preparing,
    Running,
    Evaluating,
    Completed,
}
impl TrialState {
    pub fn permits(self, next: Self) -> bool {
        self != Self::Completed
            && (next == Self::Completed
                || matches!(
                    (self, next),
                    (Self::Planned, Self::Preparing)
                        | (Self::Preparing, Self::Running)
                        | (Self::Running, Self::Evaluating)
                ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrialOutcome {
    Passed,
    Failed,
    ConfigurationError,
    InfrastructureError,
    AgentError,
    EvaluatorError,
    TimedOut,
    Cancelled,
}
impl TrialOutcome {
    pub fn is_valid(self) -> bool {
        matches!(self, Self::Passed | Self::Failed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionStatus {
    Exited,
    SpawnFailed,
    TimedOut,
    Cancelled,
    OutputLimit,
    CleanupFailed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExecutionRecord {
    pub command: Vec<String>,
    pub started_unix_ms: u64,
    pub duration_ms: u64,
    pub status: ExecutionStatus,
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
    pub diagnostic: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvaluationResult {
    pub evaluator_id: String,
    pub outcome: TrialOutcome,
    pub execution: ExecutionRecord,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metric {
    pub name: String,
    pub unit: String,
    pub value: Option<f64>,
    pub unavailable_reason: Option<String>,
    pub source: String,
    pub definition: String,
}
impl Metric {
    pub fn validate(&self) -> Result<()> {
        if self.name.is_empty()
            || self.unit.is_empty()
            || self.source.is_empty()
            || self.definition.is_empty()
            || self.value.is_some_and(|x| !x.is_finite())
            || self.value.is_some() == self.unavailable_reason.is_some()
            || self
                .unavailable_reason
                .as_ref()
                .is_some_and(|x| x.trim().is_empty())
        {
            return Err(Error::Invariant(
                "metric must have provenance and either a finite value or an unavailable reason"
                    .into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artifact {
    pub kind: String,
    pub relative_path: PathBuf,
    pub sha256: String,
    pub bytes: u64,
    pub redacted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trial {
    pub schema_version: u32,
    pub id: TrialId,
    pub experiment_id: ExperimentId,
    pub task_id: String,
    pub variant_id: String,
    pub repetition: u32,
    pub state: TrialState,
    pub outcome: Option<TrialOutcome>,
    pub execution: Option<ExecutionRecord>,
    pub evaluations: Vec<EvaluationResult>,
    pub metrics: Vec<Metric>,
    pub artifacts: Vec<Artifact>,
    pub workspace: Option<PathBuf>,
    pub diagnostic: Option<String>,
}
impl Trial {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != SCHEMA_VERSION
            || (self.state == TrialState::Completed) != self.outcome.is_some()
        {
            return Err(Error::Invariant(
                "trial schema or terminal outcome is inconsistent".into(),
            ));
        }
        for metric in &self.metrics {
            metric.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Estimate {
    pub value: f64,
    pub lower: Option<f64>,
    pub upper: Option<f64>,
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    pub experiment_id: ExperimentId,
    pub valid_pairs: usize,
    pub invalid_trials: usize,
    pub missing_trials: usize,
    pub task_count: usize,
    pub baseline_pass_rate: Option<f64>,
    pub candidate_pass_rate: Option<f64>,
    pub correctness_delta: Option<Estimate>,
    pub runtime_delta_ms: Option<Estimate>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegressionGate {
    pub minimum_delta: f64,
    pub require_interval: bool,
    pub minimum_pairs: usize,
    pub allow_invalid: bool,
}
