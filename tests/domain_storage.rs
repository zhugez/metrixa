use metrixa::{config, domain::*, storage::Store};
use serde_json::json;
use std::{collections::BTreeMap, fs};
use tempfile::TempDir;

fn profile(id: &str) -> AgentProfile {
    serde_json::from_value(json!({"schema_version":1,"id":id,"agent":{"kind":"mock","edits":{}}}))
        .unwrap()
}
fn experiment(root: &std::path::Path) -> Experiment {
    let baseline = profile("before");
    let candidate = profile("after");
    Experiment {
        schema_version: 1,
        id: ExperimentId::new(),
        created_unix_ms: unix_ms(),
        state: ExperimentState::Planned,
        project: Project {
            schema_version: 1,
            name: "fixture".into(),
            repository: root.into(),
            reference: "HEAD".into(),
            data_dir: root.join("data"),
            execution: ExecutionPolicy::Host { trusted: true },
            timeout_secs: 10,
            output_limit_bytes: 1024,
            retain_workspaces: false,
        },
        repository: RepositorySnapshot {
            source: root.into(),
            commit: "a".repeat(40),
            tree: "b".repeat(40),
            dirty: false,
        },
        definition: ExperimentDefinition {
            schema_version: 1,
            name: "compare".into(),
            suite: "suite.yaml".into(),
            baseline: "before.toml".into(),
            candidate: "after.toml".into(),
            repeats: 8,
            concurrency: 1,
            seed: 42,
        },
        suite: TaskSuite {
            schema_version: 1,
            id: "suite".into(),
            tasks: vec![Task {
                id: "fix".into(),
                prompt: "Fix the fixture".into(),
                evaluators: vec![Evaluator {
                    id: "test".into(),
                    kind: EvaluatorKind::Test,
                    command: CommandSpec {
                        program: "true".into(),
                        args: vec![],
                    },
                    timeout_secs: 10,
                    success_codes: vec![0],
                    failure_codes: vec![1],
                }],
                protected_paths: vec!["test.py".into()],
                origin: None,
            }],
        },
        variants: vec![
            ExperimentVariant {
                id: "baseline".into(),
                profile_sha256: config::definition_hash(&baseline).unwrap(),
                profile: baseline,
                agent_version: Some("mock-1".into()),
                capabilities: vec![AgentCapability::FileEdits],
            },
            ExperimentVariant {
                id: "candidate".into(),
                profile_sha256: config::definition_hash(&candidate).unwrap(),
                profile: candidate,
                agent_version: Some("mock-1".into()),
                capabilities: vec![AgentCapability::FileEdits],
            },
        ],
        environment: EnvironmentSnapshot {
            os: "linux".into(),
            architecture: "x86_64".into(),
            metrixa_version: env!("CARGO_PKG_VERSION").into(),
            git_version: "fixture".into(),
            docker_version: None,
            container_image_id: None,
            environment_names: vec![],
            limitations: vec![],
        },
        diagnostic: None,
    }
}
fn trial(experiment: &Experiment) -> Trial {
    Trial {
        schema_version: 1,
        id: TrialId::new(),
        experiment_id: experiment.id,
        task_id: "fix".into(),
        variant_id: "baseline".into(),
        repetition: 0,
        state: TrialState::Planned,
        outcome: None,
        execution: None,
        evaluations: vec![],
        metrics: vec![],
        artifacts: vec![],
        workspace: None,
        diagnostic: None,
    }
}

#[test]
fn typed_definitions_round_trip_and_reject_invalid_values() {
    let root = TempDir::new().unwrap();
    let value = experiment(root.path());
    let encoded = serde_json::to_vec(&value).unwrap();
    assert_eq!(
        serde_json::from_slice::<Experiment>(&encoded).unwrap(),
        value
    );
    value.project.validate().unwrap();
    value.suite.validate().unwrap();
    let mut project = value.project.clone();
    project.execution = ExecutionPolicy::Host { trusted: false };
    assert!(project.validate().is_err());
    project.execution = ExecutionPolicy::Container {
        image: "alpine:3.22".into(),
        cpus: f64::NAN,
        memory_mb: 64,
        pids: 32,
        network: NetworkPolicy::None,
    };
    assert!(project.validate().is_err());
    let mut suite = value.suite.clone();
    suite.tasks.push(suite.tasks[0].clone());
    assert!(suite.validate().is_err());
    let mut suite = value.suite.clone();
    suite.tasks[0].evaluators[0].failure_codes = vec![0];
    assert!(suite.validate().is_err());
    for path in [
        "../escape",
        "/absolute",
        ".git/config",
        "a/../../b",
        "C:\\escape",
        "",
    ] {
        assert!(config::validate_relative(path).is_err(), "{path}");
    }
    config::validate_relative(".pi/skills/review/SKILL.md").unwrap();
    let mut value = profile("profile");
    value.required_capabilities = vec![AgentCapability::Tokens];
    assert!(value.validate().is_err());
    value.required_capabilities.clear();
    value.environment = vec!["LD_PRELOAD".into()];
    assert!(value.validate().is_err());
    value.environment = vec!["MODEL_API_KEY".into()];
    value.validate().unwrap();
    value.agent = AgentConfig::Mock {
        edits: BTreeMap::from([("../escape".into(), "bad".into())]),
        delay_ms: 0,
        exit_code: 0,
    };
    assert!(value.validate().is_err());
}

#[test]
fn bounded_strict_file_loading_and_relative_resolution() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    fs::write(root.join("project.toml"),"schema_version=1\nname='fixture'\nrepository='.'\n[execution]\nkind='host'\ntrusted=true\n").unwrap();
    let project = config::load_project(&root.join("project.toml")).unwrap();
    assert_eq!(project.repository, root.canonicalize().unwrap());
    fs::write(
        root.join("profile.toml"),
        "schema_version=1\nid='profile'\n[agent]\nkind='mock'\nunknown='do-not-echo-this-secret'\n",
    )
    .unwrap();
    let error = config::load_profile(&root.join("profile.toml"))
        .unwrap_err()
        .to_string();
    assert!(!error.contains("do-not-echo-this-secret"));
    fs::write(root.join("suite.yaml"),"schema_version: 1\nid: suite\ntasks:\n  - id: fix\n    prompt: Fix it\n    evaluators:\n      - id: test\n        kind: test\n        command:\n          program: 'true'\n          forbidden: true\n").unwrap();
    assert!(config::load_suite(&root.join("suite.yaml")).is_err());
    fs::write(root.join("suite.yaml"),"schema_version: 1\nid: suite\ntasks:\n  - id: fix\n    prompt: Fix it\n    evaluators:\n      - id: test\n        kind: test\n        command:\n          program: 'true'\n").unwrap();
    config::load_suite(&root.join("suite.yaml")).unwrap();
    fs::write(root.join("experiment.yaml"),"schema_version: 1\nname: compare\nsuite: suite.yaml\nbaseline: before.toml\ncandidate: after.toml\n").unwrap();
    let value = config::load_experiment(&root.join("experiment.yaml")).unwrap();
    assert_eq!(value.suite, root.join("suite.yaml"));
    fs::write(
        root.join("large.toml"),
        vec![b'x'; config::MAX_CONFIG_BYTES as usize + 1],
    )
    .unwrap();
    assert!(config::load_profile(&root.join("large.toml")).is_err());
}

#[test]
fn durable_records_terminal_immutability_and_artifact_transaction() {
    let temp = TempDir::new().unwrap();
    let mut store = Store::open(temp.path()).unwrap();
    let experiment = experiment(temp.path());
    store.insert_experiment(&experiment).unwrap();
    assert!(store.insert_experiment(&experiment).is_err());
    store
        .transition_experiment(experiment.id, ExperimentState::Running, None)
        .unwrap();
    let mut value = trial(&experiment);
    store.insert_trial(&value).unwrap();
    let mut duplicate = value.clone();
    duplicate.id = TrialId::new();
    assert!(store.insert_trial(&duplicate).is_err());
    value.state = TrialState::Preparing;
    store.save_trial(&value).unwrap();
    value.state = TrialState::Running;
    store.save_trial(&value).unwrap();
    value.state = TrialState::Evaluating;
    store.save_trial(&value).unwrap();
    let artifact = Artifact {
        kind: "stdout".into(),
        relative_path: format!("artifacts/{}/stdout.txt", value.id).into(),
        sha256: config::sha256(b"evidence"),
        bytes: 8,
        redacted: true,
    };
    value.artifacts = vec![artifact.clone(), artifact.clone()];
    assert!(store.save_trial(&value).is_err());
    assert!(store.trial(value.id).unwrap().artifacts.is_empty());
    value.artifacts = vec![artifact];
    value.state = TrialState::Completed;
    value.outcome = Some(TrialOutcome::Failed);
    value.metrics.push(Metric {
        name: "cost".into(),
        unit: "USD".into(),
        value: None,
        unavailable_reason: Some("not reported".into()),
        source: "mock".into(),
        definition: "provider billing cost".into(),
    });
    store.save_trial(&value).unwrap();
    let mut tampered = value.clone();
    tampered.outcome = Some(TrialOutcome::Passed);
    assert!(store.save_trial(&tampered).is_err());
    store
        .transition_experiment(experiment.id, ExperimentState::Completed, None)
        .unwrap();
    assert!(
        store
            .transition_experiment(experiment.id, ExperimentState::Running, None)
            .is_err()
    );
    drop(store);
    let store = Store::open(temp.path()).unwrap();
    assert_eq!(store.trial(value.id).unwrap(), value);
    assert_eq!(store.trials(experiment.id).unwrap(), vec![value]);
    assert_eq!(store.experiments().unwrap().len(), 1);
}

#[test]
fn all_failure_classes_and_missing_metrics_remain_distinct() {
    let temp = TempDir::new().unwrap();
    let mut store = Store::open(temp.path()).unwrap();
    let experiment = experiment(temp.path());
    store.insert_experiment(&experiment).unwrap();
    let outcomes = [
        TrialOutcome::Passed,
        TrialOutcome::Failed,
        TrialOutcome::ConfigurationError,
        TrialOutcome::InfrastructureError,
        TrialOutcome::AgentError,
        TrialOutcome::EvaluatorError,
        TrialOutcome::TimedOut,
        TrialOutcome::Cancelled,
    ];
    for (repetition, outcome) in outcomes.into_iter().enumerate() {
        let mut value = trial(&experiment);
        value.repetition = repetition as u32;
        store.insert_trial(&value).unwrap();
        value.state = TrialState::Completed;
        assert!(store.save_trial(&value).is_err());
        value.outcome = Some(outcome);
        store.save_trial(&value).unwrap();
        assert_eq!(store.trial(value.id).unwrap().outcome, Some(outcome));
    }
    assert_eq!(
        store
            .trials(experiment.id)
            .unwrap()
            .iter()
            .filter(|t| t.outcome.unwrap().is_valid())
            .count(),
        2
    );
    let mut metric = Metric {
        name: "duration".into(),
        unit: "ms".into(),
        value: Some(1.0),
        unavailable_reason: None,
        source: "runner".into(),
        definition: "monotonic agent elapsed time".into(),
    };
    metric.validate().unwrap();
    metric.value = Some(f64::INFINITY);
    assert!(metric.validate().is_err());
    metric.value = None;
    assert!(metric.validate().is_err());
    metric.unavailable_reason = Some("unsupported".into());
    metric.validate().unwrap();
}

#[test]
fn newer_schema_rejected_and_foreign_keys_exist() {
    let temp = TempDir::new().unwrap();
    drop(Store::open(temp.path()).unwrap());
    let connection = rusqlite::Connection::open(temp.path().join("metrixa.sqlite3")).unwrap();
    connection
        .pragma_update(None, "foreign_keys", "ON")
        .unwrap();
    assert!(connection.execute("INSERT INTO trials(id,experiment_id,task_id,variant_id,repetition,state,payload) VALUES ('x','missing','task','baseline',0,'planned','{}')",[]).is_err());
    connection.pragma_update(None, "user_version", 999).unwrap();
    drop(connection);
    assert!(matches!(
        Store::open(temp.path()),
        Err(metrixa::Error::Schema { found: 999, .. })
    ));
}
