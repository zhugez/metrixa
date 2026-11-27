use crate::{
    Error, Result, adapter,
    config::{self, LoadedExperiment},
    domain::*,
    evaluation::{self, Evidence},
    runner::{Cancellation, Docker, ProcessRequest, Runner},
    security::{Redactor, forwarded_environment},
    storage::Store,
    workspace::{self, Workspace},
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

#[derive(Serialize)]
pub struct RunReport {
    pub experiment: Experiment,
    pub trials: Vec<Trial>,
}
struct Context {
    experiment: Experiment,
    project: Project,
    discovery_errors: BTreeMap<String, Error>,
    secrets: Vec<String>,
}
fn classify(error: &Error) -> TrialOutcome {
    match error {
        Error::Discovery { outcome, .. } => *outcome,
        Error::SecretPatch => TrialOutcome::AgentError,
        Error::Configuration(_) | Error::Parse { .. } => TrialOutcome::ConfigurationError,
        _ => TrialOutcome::InfrastructureError,
    }
}
fn diagnostic(trial: &mut Trial, text: String) {
    trial.diagnostic = Some(match trial.diagnostic.take() {
        Some(old) => format!("{old}; {text}"),
        None => text,
    });
}

fn definition_contains_secret(value: &serde_json::Value, redactor: &Redactor) -> bool {
    match value {
        serde_json::Value::String(text) => redactor.contains(text),
        serde_json::Value::Array(values) => values
            .iter()
            .any(|value| definition_contains_secret(value, redactor)),
        serde_json::Value::Object(values) => values.iter().any(|(key, value)| {
            redactor.contains(key) || definition_contains_secret(value, redactor)
        }),
        _ => false,
    }
}

pub async fn run(loaded: LoadedExperiment, cancel: &Cancellation) -> Result<RunReport> {
    let mut secrets = vec![];
    let mut names = BTreeSet::new();
    for profile in [&loaded.baseline, &loaded.candidate] {
        names.extend(profile.environment.iter().cloned());
        secrets.extend(forwarded_environment(&profile.environment)?.into_values());
    }
    let redactor = Redactor::new(secrets.clone());
    let definitions = serde_json::json!({"project":loaded.project,"definition":loaded.definition,"suite":loaded.suite,"baseline":loaded.baseline,"candidate":loaded.candidate});
    if definition_contains_secret(&definitions, &redactor) {
        return Err(Error::Configuration("a definition contains a forwarded secret value; reference credentials through allowlisted environment names".into()));
    }
    let runner = Runner::new(loaded.definition.concurrency)?;
    let repository = workspace::snapshot(&runner, &loaded.project, cancel).await?;
    let mut project = loaded.project.clone();
    let mut docker_version = None;
    let mut image_id = None;
    if let ExecutionPolicy::Container { image, .. } = &mut project.execution {
        let docker = Docker::check().await?;
        docker_version = Some(docker.version().await?);
        let id = docker.image_id(image).await?;
        *image = id.clone();
        image_id = Some(id);
    }
    let probe = tempfile::tempdir()?;
    let mut variants = vec![];
    let mut discovery_errors = BTreeMap::new();
    let mut limitations=vec!["external providers and mutable remote state are not deterministic".into(),"pair launch order alternates by task/repetition and seed parity; concurrent trials can contend for resources".into(),"engine forwards environment names only; values are never recorded and all forwarded values are treated as secrets".into()];
    if matches!(project.execution, ExecutionPolicy::Host { .. }) {
        limitations.push("trusted host execution is not a security sandbox and cannot enforce network, CPU, memory or filesystem isolation".into());
    }
    for (id, profile) in [
        ("baseline", loaded.baseline),
        ("candidate", loaded.candidate),
    ] {
        let version =
            match adapter::discover(&runner, &project, &profile, probe.path(), cancel).await {
                Ok(discovery) => {
                    limitations.extend(
                        discovery
                            .limitations
                            .into_iter()
                            .map(|v| format!("{id}: {v}")),
                    );
                    discovery.version
                }
                Err(error) => {
                    let message = redactor.text(&error.to_string());
                    limitations.push(format!("{id}: discovery failed: {message}"));
                    discovery_errors.insert(id.into(), error);
                    None
                }
            };
        variants.push(ExperimentVariant {
            id: id.into(),
            profile_sha256: config::definition_hash(&profile)?,
            capabilities: profile.capabilities(),
            profile,
            agent_version: version,
        });
    }
    let git = runner
        .run(
            ProcessRequest {
                command: CommandSpec {
                    program: "git".into(),
                    args: vec!["--version".into()],
                },
                cwd: probe.path().into(),
                environment: BTreeMap::new(),
                stdin: None,
                timeout: Duration::from_secs(10),
                output_limit_bytes: 4096,
                policy: ExecutionPolicy::Host { trusted: true },
            },
            cancel,
        )
        .await?;
    let experiment = Experiment {
        schema_version: SCHEMA_VERSION,
        id: ExperimentId::new(),
        created_unix_ms: unix_ms(),
        state: ExperimentState::Planned,
        project: loaded.project,
        repository,
        definition: loaded.definition,
        suite: loaded.suite,
        variants,
        environment: EnvironmentSnapshot {
            os: std::env::consts::OS.into(),
            architecture: std::env::consts::ARCH.into(),
            metrixa_version: env!("CARGO_PKG_VERSION").into(),
            git_version: git.stdout.trim().into(),
            docker_version,
            container_image_id: image_id,
            environment_names: names.into_iter().collect(),
            limitations,
        },
        diagnostic: None,
    };
    let mut store = Store::open(&project.data_dir)?;
    store.insert_experiment(&experiment)?;
    let mut jobs = VecDeque::new();
    for (task_index, task) in experiment.suite.tasks.iter().enumerate() {
        for repetition in 0..experiment.definition.repeats {
            let first = (task_index % 2)
                ^ (repetition as usize % 2)
                ^ ((experiment.definition.seed & 1) as usize);
            for variant_index in [first, 1 - first] {
                let trial = Trial {
                    schema_version: SCHEMA_VERSION,
                    id: TrialId::new(),
                    experiment_id: experiment.id,
                    task_id: task.id.clone(),
                    variant_id: experiment.variants[variant_index].id.clone(),
                    repetition,
                    state: TrialState::Planned,
                    outcome: None,
                    execution: None,
                    evaluations: vec![],
                    metrics: vec![],
                    artifacts: vec![],
                    workspace: None,
                    diagnostic: None,
                };
                store.insert_trial(&trial)?;
                jobs.push_back((trial, task_index, variant_index));
            }
        }
    }
    store.transition_experiment(experiment.id, ExperimentState::Running, None)?;
    let context = Arc::new(Context {
        experiment,
        project,
        discovery_errors,
        secrets,
    });
    let mut workers = tokio::task::JoinSet::new();
    let mut worker_error = None;
    while !jobs.is_empty() || !workers.is_empty() {
        while workers.len() < context.experiment.definition.concurrency {
            let Some((trial, task, variant)) = jobs.pop_front() else {
                break;
            };
            let context = context.clone();
            let runner = runner.clone();
            let cancel = cancel.clone();
            workers.spawn(async move {
                execute(&context, &runner, trial, task, variant, &cancel).await
            });
        }
        if let Some(result) = workers.join_next().await {
            match result {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    worker_error.get_or_insert(redactor.text(&error.to_string()));
                }
                Err(_) => {
                    worker_error.get_or_insert(
                        "trial worker panicked; inspect incomplete trial evidence".into(),
                    );
                }
            }
        }
    }
    let state = if cancel.is_cancelled() || worker_error.is_some() {
        ExperimentState::Interrupted
    } else {
        ExperimentState::Completed
    };
    store.transition_experiment(context.experiment.id, state, worker_error)?;
    Ok(RunReport {
        experiment: store.experiment(context.experiment.id)?,
        trials: store.trials(context.experiment.id)?,
    })
}

async fn execute(
    context: &Context,
    runner: &Runner,
    mut trial: Trial,
    task_index: usize,
    variant_index: usize,
    cancel: &Cancellation,
) -> Result<()> {
    let mut store = Store::open(&context.project.data_dir)?;
    let evidence = Evidence::new(store.root(), trial.id, context.secrets.clone())?;
    let redactor = Redactor::new(context.secrets.clone());
    let task = &context.experiment.suite.tasks[task_index];
    let variant = &context.experiment.variants[variant_index];
    let project = &context.project;
    trial.state = TrialState::Preparing;
    store.save_trial(&trial)?;
    let mut workspace = None;
    let mut grading = None;
    let outcome:Result<TrialOutcome>=async {
        if let Some(error)=context.discovery_errors.get(&variant.id) {
            if let Error::Discovery { execution, stdout, stderr, .. } = error {
                trial.execution = Some(execution.as_ref().clone());
                trial.artifacts.push(evidence.write("discovery-stdout.log", stdout)?);
                trial.artifacts.push(evidence.write("discovery-stderr.log", stderr)?);
            }
            let outcome = classify(error);
            let message = redactor.text(&error.to_string());
            trial.artifacts.push(evidence.json("discovery.json", &serde_json::json!({"phase":"agent_discovery","outcome":outcome,"diagnostic":message,"execution":trial.execution}))?);
            diagnostic(&mut trial, message);
            return Ok(if cancel.is_cancelled() { TrialOutcome::Cancelled } else { outcome });
        }
        if cancel.is_cancelled() {return Ok(TrialOutcome::Cancelled);}
        workspace=Some(Workspace::create(runner,store.root(),&context.experiment.repository,cancel).await?);
        let work=workspace.as_ref().ok_or_else(||Error::Invariant("workspace preparation failed".into()))?;
        let before=evaluation::protect(work.path(),&task.protected_paths)?;
        adapter::prepare(&variant.profile,work.path())?;
        if evaluation::protect(work.path(),&task.protected_paths)?!=before {return Err(Error::Configuration("profile context files modify protected evaluator inputs".into()));}
        let inputs=work.checkpoint(runner,&variant.profile.context_files.keys().cloned().collect::<Vec<_>>(),cancel).await?;
        trial.artifacts.push(evidence.json("inputs.json",&serde_json::json!({"repository":context.experiment.repository,"profile_sha256":variant.profile_sha256,"task_sha256":config::definition_hash(task)?,"input_tree":inputs,"execution_policy":project.execution,"environment_names":variant.profile.environment}))?);
        trial.artifacts.push(evidence.json("protected-before.json",&before)?);
        trial.state=TrialState::Running;store.save_trial(&trial)?;
        let result=adapter::run(runner,project,&variant.profile,&task.prompt,work.path(),cancel).await?;
        let failure=result.failure;trial.execution=Some(result.execution);trial.metrics=result.metrics;
        trial.artifacts.push(evidence.write("agent-stdout.log",&result.stdout)?);trial.artifacts.push(evidence.write("agent-stderr.log",&result.stderr)?);
        store.save_trial(&trial)?;
        let after=evaluation::protect(work.path(),&task.protected_paths);
        let intact=match &after {Ok(value)=>*value==before,Err(_)=>false};
        trial.artifacts.push(evidence.json("protected-after.json",&after.as_ref().map_err(|error|redactor.text(&error.to_string())))?);
        let collect=Cancellation::default();let patch=work.patch(runner,&inputs,&redactor,&collect).await?;trial.artifacts.push(evidence.write("patch.diff",&patch)?);store.save_trial(&trial)?;
        if !intact {diagnostic(&mut trial,"agent changed protected evaluator inputs; grading was rejected".into());return Ok(TrialOutcome::AgentError);}
        if let Some(failure)=failure {return Ok(failure);}
        if cancel.is_cancelled() {return Ok(TrialOutcome::Cancelled);}
        trial.state=TrialState::Evaluating;store.save_trial(&trial)?;
        grading=Some(Workspace::create(runner,store.root(),&context.experiment.repository,cancel).await?);
        let grade_work=grading.as_ref().ok_or_else(||Error::Invariant("grading workspace preparation failed".into()))?;
        adapter::prepare(&variant.profile,grade_work.path())?;
        if !patch.is_empty() {grade_work.apply_patch(runner,&patch,cancel).await?;}
        if evaluation::protect(grade_work.path(),&task.protected_paths)?!=before {diagnostic(&mut trial,"patch changed protected evaluator inputs".into());return Ok(TrialOutcome::AgentError);}
        let result=evaluation::grade(runner,project,task,grade_work.path(),&evidence,cancel).await?;
        trial.evaluations=result.evaluations;trial.artifacts.extend(result.artifacts);
        let graded_inputs=evaluation::protect(grade_work.path(),&task.protected_paths);
        trial.artifacts.push(evidence.json("protected-graded.json",&graded_inputs.as_ref().map_err(|error|redactor.text(&error.to_string())))?);
        if !matches!(graded_inputs,Ok(ref value) if *value==before) {diagnostic(&mut trial,"protected evaluator inputs changed during grading".into());return Ok(TrialOutcome::EvaluatorError);}
        Ok(result.outcome)
    }.await;
    let mut outcome = match outcome {
        Ok(outcome) => outcome,
        Err(error) => {
            let outcome = if cancel.is_cancelled() {
                TrialOutcome::Cancelled
            } else {
                classify(&error)
            };
            diagnostic(&mut trial, redactor.text(&error.to_string()));
            outcome
        }
    };
    if let Some(value) = grading
        && let Err(error) = value.finish(false)
    {
        outcome = TrialOutcome::InfrastructureError;
        diagnostic(
            &mut trial,
            format!(
                "grading workspace cleanup failed: {}",
                redactor.text(&error.to_string())
            ),
        );
    }
    if let Some(value) = workspace {
        match value.finish(project.retain_workspaces) {
            Ok(path) => trial.workspace = path,
            Err(error) => {
                outcome = TrialOutcome::InfrastructureError;
                diagnostic(
                    &mut trial,
                    format!(
                        "agent workspace cleanup failed: {}",
                        redactor.text(&error.to_string())
                    ),
                );
            }
        }
    }
    if trial.metrics.is_empty() {
        for name in ["agent_duration", "total_tokens", "cost"] {
            trial.metrics.push(adapter::metric(
                name,
                if name == "agent_duration" {
                    "ms"
                } else if name == "cost" {
                    "USD"
                } else {
                    "tokens"
                },
                None,
                "metrixa.preparation",
                "measurement requires a completed agent invocation",
                "trial did not reach a measurable agent invocation",
            ));
        }
    }
    trial.state = TrialState::Completed;
    trial.outcome = Some(outcome);
    match evidence.json("trial.json", &trial) {
        Ok(artifact) => trial.artifacts.push(artifact),
        Err(error) => {
            trial.outcome = Some(TrialOutcome::InfrastructureError);
            diagnostic(&mut trial, redactor.text(&error.to_string()));
        }
    }
    store.save_trial(&trial)
}

pub fn exit_code(report: &RunReport) -> u8 {
    if report
        .trials
        .iter()
        .any(|t| t.outcome == Some(TrialOutcome::Cancelled))
    {
        return 130;
    }
    for (outcome, code) in [
        (TrialOutcome::InfrastructureError, 3),
        (TrialOutcome::ConfigurationError, 2),
        (TrialOutcome::TimedOut, 4),
        (TrialOutcome::AgentError, 5),
        (TrialOutcome::EvaluatorError, 6),
    ] {
        if report.trials.iter().any(|t| t.outcome == Some(outcome)) {
            return code;
        }
    }
    if report.experiment.state != ExperimentState::Completed {
        3
    } else {
        0
    }
}
pub fn data_root(path: Option<PathBuf>) -> PathBuf {
    path.unwrap_or_else(|| PathBuf::from(".metrixa"))
}
