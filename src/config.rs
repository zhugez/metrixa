use crate::{Error, Result, domain::*};
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::File,
    io::Read,
    path::{Component, Path, PathBuf},
};

pub const MAX_CONFIG_BYTES: u64 = 1_048_576;
pub const MAX_TRIALS: u64 = 10_000;

fn invalid(message: impl Into<String>) -> Error {
    Error::Configuration(message.into())
}

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub fn definition_hash<T: serde::Serialize>(value: &T) -> Result<String> {
    Ok(sha256(&serde_json::to_vec(value)?))
}

pub fn validate_id(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 80
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(invalid(
            "identifiers must contain 1–80 ASCII letters, digits, underscores or hyphens",
        ));
    }
    Ok(())
}

pub fn validate_relative(value: &str) -> Result<()> {
    let path = Path::new(value);
    if value.is_empty()
        || value.len() > 512
        || value.contains(['\\', ':', '\0'])
        || !path.components().all(|c| matches!(c, Component::Normal(_)))
        || matches!(path.components().next(), Some(Component::Normal(s)) if s == ".git" || s == ".metrixa")
    {
        return Err(invalid(
            "workspace paths must be relative, without traversal or reserved control directories",
        ));
    }
    Ok(())
}

pub fn validate_environment_names(values: &[String]) -> Result<()> {
    let mut names = HashSet::new();
    for name in values {
        if name.is_empty()
            || !name
                .bytes()
                .enumerate()
                .all(|(i, b)| b.is_ascii_alphabetic() || b == b'_' || (i > 0 && b.is_ascii_digit()))
            || !names.insert(name)
            || matches!(
                name.as_str(),
                "PATH"
                    | "HOME"
                    | "TMPDIR"
                    | "BASH_ENV"
                    | "ENV"
                    | "NODE_OPTIONS"
                    | "PYTHONPATH"
                    | "PYTHONHOME"
            )
            || ["LD_", "DYLD_", "PI_", "GIT_"]
                .iter()
                .any(|p| name.starts_with(p))
        {
            return Err(invalid(
                "environment must contain unique safe variable names; engine control variables cannot be forwarded",
            ));
        }
    }
    Ok(())
}

pub fn validate_command(command: &CommandSpec) -> Result<()> {
    if command.program.trim().is_empty()
        || command.program.starts_with('-')
        || command.program.contains('\0')
        || command.program.len() > 4096
        || command.args.len() > 128
        || command
            .args
            .iter()
            .any(|a| a.contains('\0') || a.len() > 65_536)
    {
        return Err(invalid(
            "command requires a program and bounded NUL-free arguments",
        ));
    }
    Ok(())
}

fn version(value: u32) -> Result<()> {
    if value != SCHEMA_VERSION {
        return Err(invalid(format!(
            "unsupported configuration schema {value}; expected {SCHEMA_VERSION}"
        )));
    }
    Ok(())
}
fn timeout(value: u64) -> Result<()> {
    if !(1..=86_400).contains(&value) {
        return Err(invalid("timeout_secs must be between 1 and 86400"));
    }
    Ok(())
}

impl Project {
    pub fn validate(&self) -> Result<()> {
        version(self.schema_version)?;
        validate_id(&self.name)?;
        timeout(self.timeout_secs)?;
        if self.repository.as_os_str().is_empty()
            || self.data_dir.as_os_str().is_empty()
            || self.reference.is_empty()
            || self.reference.starts_with('-')
            || self.reference.contains(['\0', '\n', '\r'])
        {
            return Err(invalid(
                "repository, data directory and Git reference must be explicit valid values",
            ));
        }
        if !(1024..=16_777_216).contains(&self.output_limit_bytes) {
            return Err(invalid(
                "output_limit_bytes must be between 1024 and 16777216",
            ));
        }
        self.execution.validate()
    }
}
impl ExecutionPolicy {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Host { trusted: false } => Err(invalid(
                "host execution requires execution.trusted = true; repository programs can access the host",
            )),
            Self::Host { trusted: true } => Ok(()),
            Self::Container {
                image,
                cpus,
                memory_mb,
                pids,
                ..
            } => {
                if image.is_empty()
                    || image.starts_with('-')
                    || image.len() > 512
                    || image.chars().any(char::is_whitespace)
                    || image.contains('\0')
                    || !cpus.is_finite()
                    || *cpus <= 0.0
                    || *cpus > 256.0
                    || !(16..=1_048_576).contains(memory_mb)
                    || !(1..=65_536).contains(pids)
                {
                    return Err(invalid(
                        "container requires an image, positive bounded CPUs, memory_mb and pids",
                    ));
                }
                Ok(())
            }
        }
    }
}

impl AgentProfile {
    pub fn capabilities(&self) -> Vec<AgentCapability> {
        use AgentCapability::*;
        match self.agent {
            AgentConfig::Pi { .. } => vec![
                FileEdits,
                StructuredEvents,
                Tokens,
                ToolEvents,
                Cancellation,
            ],
            AgentConfig::Executable { .. } | AgentConfig::Mock { .. } => {
                vec![FileEdits, Cancellation]
            }
        }
    }
    pub fn validate(&self) -> Result<()> {
        version(self.schema_version)?;
        validate_id(&self.id)?;
        if self.environment.len() > 64 || self.context_files.len() > 128 || self.skills.len() > 32 {
            return Err(invalid(
                "profile has too many environment names, file inputs or skills",
            ));
        }
        validate_environment_names(&self.environment)?;
        for (path, content) in &self.context_files {
            validate_relative(path)?;
            if content.len() > MAX_CONFIG_BYTES as usize {
                return Err(invalid("profile file input exceeds size limit"));
            }
        }
        for path in &self.skills {
            validate_relative(path)?;
            if !self
                .context_files
                .keys()
                .any(|p| p == path || p.starts_with(&format!("{path}/")))
            {
                return Err(invalid(
                    "each skill must be supplied by a recorded context_files input",
                ));
            }
        }
        if self
            .system_prompt
            .as_ref()
            .is_some_and(|p| p.len() > 65_536 || p.contains('\0'))
        {
            return Err(invalid("system prompt exceeds size limit or contains NUL"));
        }
        let capabilities = self.capabilities();
        for capability in &self.required_capabilities {
            if !capabilities.contains(capability) {
                return Err(invalid(format!(
                    "unsupported required capability: {capability:?}"
                )));
            }
        }
        match &self.agent {
            AgentConfig::Pi {
                executable,
                provider,
                model,
                thinking,
                tools,
                endpoint,
            } => {
                if let Some(endpoint) = endpoint {
                    validate_environment_names(std::slice::from_ref(&endpoint.api_key_env))?;
                    if !self.environment.contains(&endpoint.api_key_env)
                        || ![
                            "openai-completions",
                            "openai-responses",
                            "anthropic-messages",
                            "google-generative-ai",
                        ]
                        .contains(&endpoint.api.as_str())
                        || !(endpoint.base_url.starts_with("https://")
                            || endpoint.base_url.starts_with("http://"))
                        || endpoint.base_url.len() > 2048
                        || endpoint.base_url.chars().any(|c| {
                            c.is_whitespace()
                                || c.is_control()
                                || ['@', '?', '#', '$', '!'].contains(&c)
                        })
                        || !(1..=8192).contains(&endpoint.max_output_tokens)
                        || endpoint.context_window < endpoint.max_output_tokens
                        || endpoint.context_window > 2_000_000
                    {
                        return Err(invalid(
                            "Pi endpoint requires a safe URL, supported API, allowlisted credential name and bounded model settings",
                        ));
                    }
                }
                validate_command(&CommandSpec {
                    program: executable.clone(),
                    args: vec![],
                })?;
                if [provider, model].iter().any(|v| {
                    v.is_empty()
                        || v.starts_with('-')
                        || v.len() > 256
                        || v.contains(['\0', '\n', '\r'])
                }) || thinking.as_ref().is_some_and(|t| {
                    !["off", "minimal", "low", "medium", "high", "xhigh"].contains(&t.as_str())
                }) || tools.iter().any(|t| {
                    !["read", "bash", "edit", "write", "grep", "find", "ls"].contains(&t.as_str())
                }) {
                    return Err(invalid(
                        "Pi profile requires provider/model and supported thinking/tools values",
                    ));
                }
            }
            AgentConfig::Executable {
                command,
                version_command,
                ..
            } => {
                validate_command(command)?;
                if let Some(command) = version_command {
                    validate_command(command)?;
                }
                if self.system_prompt.is_some() || !self.skills.is_empty() {
                    return Err(invalid(
                        "generic executable profiles use command arguments and context_files for prompts/skills",
                    ));
                }
            }
            AgentConfig::Mock {
                edits,
                delay_ms,
                exit_code,
            } => {
                if *delay_ms > 86_400_000
                    || !(0..=125).contains(exit_code)
                    || edits.len() > 128
                    || self.sampling == SamplingProtocol::Independent
                {
                    return Err(invalid(
                        "mock settings exceed bounds or incorrectly declare independent sampling",
                    ));
                }
                for (path, content) in edits {
                    validate_relative(path)?;
                    if content.len() > MAX_CONFIG_BYTES as usize {
                        return Err(invalid("mock edit exceeds size limit"));
                    }
                }
                if self.system_prompt.is_some() || !self.skills.is_empty() {
                    return Err(invalid("mock does not implement system prompts or skills"));
                }
            }
        }
        Ok(())
    }
}

impl TaskSuite {
    pub fn validate(&self) -> Result<()> {
        version(self.schema_version)?;
        validate_id(&self.id)?;
        if self.tasks.is_empty() || self.tasks.len() > 1000 {
            return Err(invalid("suite must contain 1–1000 tasks"));
        }
        let mut ids = HashSet::new();
        for task in &self.tasks {
            validate_id(&task.id)?;
            if !ids.insert(&task.id) {
                return Err(invalid("duplicate task identifier"));
            }
            if task.prompt.trim().is_empty()
                || task.prompt.len() > 65_536
                || task.prompt.contains('\0')
                || task.evaluators.is_empty()
                || task.evaluators.len() > 32
                || task.protected_paths.len() > 128
            {
                return Err(invalid(
                    "task requires a bounded prompt and 1–32 evaluators",
                ));
            }
            for path in &task.protected_paths {
                validate_relative(path)?;
            }
            let mut evaluator_ids = HashSet::new();
            for evaluator in &task.evaluators {
                validate_id(&evaluator.id)?;
                validate_command(&evaluator.command)?;
                timeout(evaluator.timeout_secs)?;
                if !evaluator_ids.insert(&evaluator.id)
                    || evaluator.success_codes.is_empty()
                    || evaluator.failure_codes.is_empty()
                    || evaluator
                        .success_codes
                        .iter()
                        .any(|c| evaluator.failure_codes.contains(c))
                    || evaluator
                        .success_codes
                        .iter()
                        .chain(&evaluator.failure_codes)
                        .any(|c| !(0..=255).contains(c))
                {
                    return Err(invalid(
                        "evaluator IDs must be unique and success/failure exit codes nonempty, disjoint and between 0 and 255",
                    ));
                }
            }
        }
        Ok(())
    }
}

impl ExperimentDefinition {
    pub fn validate(&self) -> Result<()> {
        version(self.schema_version)?;
        validate_id(&self.name)?;
        if !(1..=1000).contains(&self.repeats)
            || !(1..=64).contains(&self.concurrency)
            || [&self.suite, &self.baseline, &self.candidate]
                .iter()
                .any(|p| p.as_os_str().is_empty())
        {
            return Err(invalid(
                "experiment requires definition paths, 1–1000 repeats and concurrency between 1 and 64",
            ));
        }
        Ok(())
    }
}
impl RegressionGate {
    pub fn validate(&self) -> Result<()> {
        if !self.minimum_delta.is_finite()
            || !(-1.0..=1.0).contains(&self.minimum_delta)
            || self.minimum_pairs == 0
        {
            return Err(invalid(
                "gate requires a finite minimum_delta between -1 and 1 and positive minimum_pairs",
            ));
        }
        Ok(())
    }
}

fn read_bounded(path: &Path) -> Result<String> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_CONFIG_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_CONFIG_BYTES as usize {
        return Err(invalid("configuration file exceeds 1 MiB"));
    }
    String::from_utf8(bytes).map_err(|_| invalid("configuration must be UTF-8"))
}
fn read_toml<T: DeserializeOwned>(path: &Path) -> Result<T> {
    toml::from_str(&read_bounded(path)?).map_err(|_| Error::Parse {
        path: path.into(),
        reason: "invalid TOML, missing required fields or unsupported fields".into(),
    })
}
fn read_yaml<T: DeserializeOwned>(path: &Path) -> Result<T> {
    serde_saphyr::from_str(&read_bounded(path)?).map_err(|_| Error::Parse {
        path: path.into(),
        reason:
            "invalid YAML, missing required fields, unsupported fields or parser budget exceeded"
                .into(),
    })
}
fn resolve(base: &Path, value: &Path) -> Result<PathBuf> {
    let path = if value.is_absolute() {
        value.to_owned()
    } else {
        base.join(value)
    };
    if path.is_absolute() {
        Ok(path)
    } else {
        Ok(std::env::current_dir()?.join(path))
    }
}
pub fn load_project(path: &Path) -> Result<Project> {
    let mut value: Project = read_toml(path)?;
    value.validate()?;
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    value.repository = resolve(parent, &value.repository)?.canonicalize()?;
    value.data_dir = resolve(parent, &value.data_dir)?;
    Ok(value)
}
pub fn load_profile(path: &Path) -> Result<AgentProfile> {
    let value: AgentProfile = read_toml(path)?;
    value.validate()?;
    Ok(value)
}
pub fn load_suite(path: &Path) -> Result<TaskSuite> {
    let value: TaskSuite = read_yaml(path)?;
    value.validate()?;
    Ok(value)
}
pub fn load_experiment(path: &Path) -> Result<ExperimentDefinition> {
    let mut value: ExperimentDefinition = read_yaml(path)?;
    value.validate()?;
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    value.suite = resolve(parent, &value.suite)?;
    value.baseline = resolve(parent, &value.baseline)?;
    value.candidate = resolve(parent, &value.candidate)?;
    Ok(value)
}

#[derive(Debug)]
pub struct LoadedExperiment {
    pub project: Project,
    pub definition: ExperimentDefinition,
    pub suite: TaskSuite,
    pub baseline: AgentProfile,
    pub candidate: AgentProfile,
}
pub fn load(project: &Path, experiment: &Path) -> Result<LoadedExperiment> {
    let project = load_project(project)?;
    let definition = load_experiment(experiment)?;
    let suite = load_suite(&definition.suite)?;
    let baseline = load_profile(&definition.baseline)?;
    let candidate = load_profile(&definition.candidate)?;
    if baseline.id == candidate.id {
        return Err(invalid("baseline and candidate profile IDs must differ"));
    }
    if suite.tasks.len() as u64 * definition.repeats as u64 * 2 > MAX_TRIALS {
        return Err(invalid("experiment exceeds the 10000-trial safety bound"));
    }
    Ok(LoadedExperiment {
        project,
        definition,
        suite,
        baseline,
        candidate,
    })
}
