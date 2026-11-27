use crate::{
    Error, Result,
    config::sha256,
    domain::*,
    runner::{Cancellation, ProcessRequest, Runner},
    security::{Redactor, safe_path},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

#[derive(Clone)]
pub struct Evidence {
    root: PathBuf,
    prefix: PathBuf,
    redactor: Arc<Redactor>,
    limit: usize,
}
impl Evidence {
    pub fn new(root: &Path, trial: TrialId, secrets: Vec<String>) -> Result<Self> {
        fs::create_dir_all(root)?;
        Ok(Self {
            root: root.canonicalize()?,
            prefix: PathBuf::from("trials").join(trial.to_string()),
            redactor: Arc::new(Redactor::new(secrets)),
            limit: 16_777_216,
        })
    }
    pub fn write(&self, name: &str, text: &str) -> Result<Artifact> {
        crate::config::validate_relative(name)?;
        let kind = name
            .rsplit('/')
            .next()
            .unwrap_or(name)
            .split('.')
            .next()
            .unwrap_or(name);
        crate::config::validate_id(kind)?;
        let redacted = self.redactor.text(text);
        if redacted.len() > self.limit {
            return Err(Error::Execution(
                "artifact exceeds the 16 MiB evidence bound".into(),
            ));
        }
        let relative_path = self.prefix.join(name);
        let path = safe_path(
            &self.root,
            relative_path
                .to_str()
                .ok_or_else(|| Error::Configuration("artifact path must be UTF-8".into()))?,
            true,
        )?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        file.write_all(redacted.as_bytes())?;
        file.sync_all()?;
        if let Some(parent) = path.parent() {
            std::fs::File::open(parent)?.sync_all()?;
        }
        Ok(Artifact {
            kind: kind.into(),
            relative_path,
            sha256: sha256(redacted.as_bytes()),
            bytes: redacted.len() as u64,
            redacted: redacted != text,
        })
    }
    pub fn json<T: Serialize>(&self, name: &str, value: &T) -> Result<Artifact> {
        self.write(name, &serde_json::to_string_pretty(value)?)
    }
    pub fn read(root: &Path, artifact: &Artifact) -> Result<String> {
        if artifact.bytes > 16_777_216 {
            return Err(Error::Invariant(
                "stored artifact exceeds evidence limit".into(),
            ));
        }
        let path = safe_path(
            root,
            artifact
                .relative_path
                .to_str()
                .ok_or_else(|| Error::Invariant("invalid stored artifact path".into()))?,
            false,
        )?;
        let mut bytes = vec![];
        fs::File::open(path)?
            .take(artifact.bytes + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 != artifact.bytes || sha256(&bytes) != artifact.sha256 {
            return Err(Error::Invariant("artifact integrity check failed".into()));
        }
        String::from_utf8(bytes).map_err(|_| Error::Invariant("artifact is not UTF-8 text".into()))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Protection {
    pub entries: BTreeMap<String, String>,
}
pub fn protect(root: &Path, paths: &[String]) -> Result<Protection> {
    fn visit(
        root: &Path,
        path: &Path,
        entries: &mut BTreeMap<String, String>,
        bytes: &mut u64,
    ) -> Result<()> {
        if entries.len() >= 10_000 {
            return Err(Error::Configuration(
                "protected paths exceed 10,000 entries".into(),
            ));
        }
        let metadata = fs::symlink_metadata(path)?;
        if metadata.file_type().is_symlink() || (!metadata.is_dir() && !metadata.is_file()) {
            return Err(Error::Configuration(
                "protected paths must contain only directories and regular files".into(),
            ));
        }
        let key = path
            .strip_prefix(root)
            .map_err(|_| Error::Invariant("protected path escaped workspace".into()))?
            .to_str()
            .ok_or_else(|| Error::Configuration("protected paths must be UTF-8".into()))?
            .to_string();
        use std::os::unix::fs::PermissionsExt;
        let mode = metadata.permissions().mode() & 0o777;
        if metadata.is_dir() {
            entries.insert(key, format!("directory:{mode:o}"));
            for child in fs::read_dir(path)? {
                visit(root, &child?.path(), entries, bytes)?;
            }
        } else {
            *bytes = bytes
                .checked_add(metadata.len())
                .ok_or_else(|| Error::Configuration("protected input size overflow".into()))?;
            if *bytes > 67_108_864 || metadata.len() > 16_777_216 {
                return Err(Error::Configuration(
                    "protected input exceeds per-file or aggregate size limit".into(),
                ));
            }
            let mut data = vec![];
            fs::File::open(path)?
                .take(16_777_217)
                .read_to_end(&mut data)?;
            if data.len() > 16_777_216 {
                return Err(Error::Configuration(
                    "protected file exceeds size limit".into(),
                ));
            }
            entries.insert(key, format!("file:{mode:o}:{}", sha256(&data)));
        }
        Ok(())
    }
    let root = root.canonicalize()?;
    let mut entries = BTreeMap::new();
    let mut bytes = 0;
    for path in paths {
        let path = safe_path(&root, path, false)?;
        visit(&root, &path, &mut entries, &mut bytes)?;
    }
    Ok(Protection { entries })
}

pub struct Grade {
    pub outcome: TrialOutcome,
    pub evaluations: Vec<EvaluationResult>,
    pub artifacts: Vec<Artifact>,
}
pub async fn grade(
    runner: &Runner,
    project: &Project,
    task: &Task,
    cwd: &Path,
    evidence: &Evidence,
    cancel: &Cancellation,
) -> Result<Grade> {
    let mut result = Grade {
        outcome: TrialOutcome::Passed,
        evaluations: vec![],
        artifacts: vec![],
    };
    for evaluator in &task.evaluators {
        let output = runner
            .run(
                ProcessRequest {
                    command: evaluator.command.clone(),
                    cwd: cwd.into(),
                    environment: BTreeMap::new(),
                    stdin: None,
                    timeout: Duration::from_secs(evaluator.timeout_secs),
                    output_limit_bytes: project.output_limit_bytes,
                    policy: project.execution.clone(),
                },
                cancel,
            )
            .await?;
        result.artifacts.push(evidence.write(
            &format!("evaluators/{}/stdout.log", evaluator.id),
            &output.stdout,
        )?);
        result.artifacts.push(evidence.write(
            &format!("evaluators/{}/stderr.log", evaluator.id),
            &output.stderr,
        )?);
        let outcome = match output.record.status {
            ExecutionStatus::Exited => match output.record.exit_code {
                Some(code) if evaluator.success_codes.contains(&code) => TrialOutcome::Passed,
                Some(code) if evaluator.failure_codes.contains(&code) => TrialOutcome::Failed,
                _ => TrialOutcome::EvaluatorError,
            },
            ExecutionStatus::Cancelled => TrialOutcome::Cancelled,
            ExecutionStatus::TimedOut => TrialOutcome::TimedOut,
            _ => TrialOutcome::EvaluatorError,
        };
        if outcome != TrialOutcome::Passed
            && (result.outcome == TrialOutcome::Passed || outcome != TrialOutcome::Failed)
        {
            result.outcome = outcome;
        }
        result.evaluations.push(EvaluationResult {
            evaluator_id: evaluator.id.clone(),
            outcome,
            execution: output.record,
        });
        if matches!(outcome, TrialOutcome::Cancelled | TrialOutcome::TimedOut) {
            break;
        }
    }
    Ok(result)
}
