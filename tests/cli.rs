use metrixa::{domain::*, evaluation::Evidence, storage::Store};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    process::{Command, Output},
};
fn write(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
}
fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
fn profile(id: &str, edits: BTreeMap<String, String>) -> AgentProfile {
    AgentProfile {
        schema_version: 1,
        id: id.into(),
        agent: AgentConfig::Mock {
            edits,
            delay_ms: 0,
            exit_code: 0,
        },
        system_prompt: None,
        skills: vec![],
        context_files: BTreeMap::from([(
            "context.txt".into(),
            "explicit profile context\n".into(),
        )]),
        environment: vec![],
        external_state: None,
        sampling: SamplingProtocol::Unspecified,
        required_capabilities: vec![],
    }
}
fn fixture() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("repo")).unwrap();
    write(
        &root.join("repo/answer.py"),
        "def add(a,b): return a-b\ndef sub(a,b): return a+b\n",
    );
    write(
        &root.join("repo/verify.py"),
        "import answer,sys\nif sys.argv[1]=='add': assert answer.add(2,3)==5\nelse: assert answer.sub(7,2)==5\n",
    );
    git(&root.join("repo"), &["init", "--quiet"]);
    git(&root.join("repo"), &["add", "."]);
    git(
        &root.join("repo"),
        &[
            "-c",
            "user.name=Metrixa fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "fixture",
        ],
    );
    let project = Project {
        schema_version: 1,
        name: "fixture".into(),
        repository: root.join("repo"),
        reference: "HEAD".into(),
        data_dir: root.join("data"),
        execution: ExecutionPolicy::Host { trusted: true },
        timeout_secs: 2,
        output_limit_bytes: 65_536,
        retain_workspaces: false,
    };
    write(
        &root.join("metrixa.toml"),
        &toml::to_string_pretty(&project).unwrap(),
    );
    write(
        &root.join("baseline.toml"),
        &toml::to_string_pretty(&profile("before", BTreeMap::new())).unwrap(),
    );
    write(
        &root.join("candidate.toml"),
        &toml::to_string_pretty(&profile(
            "after",
            BTreeMap::from([(
                "answer.py".into(),
                "def add(a,b): return a+b\ndef sub(a,b): return a-b\n".into(),
            )]),
        ))
        .unwrap(),
    );
    let suite = TaskSuite {
        schema_version: 1,
        id: "arithmetic".into(),
        tasks: ["add", "sub"]
            .iter()
            .map(|id| Task {
                id: (*id).into(),
                prompt: format!("Fix {id} in answer.py"),
                evaluators: vec![Evaluator {
                    id: "verify".into(),
                    kind: EvaluatorKind::Test,
                    command: CommandSpec {
                        program: "python3".into(),
                        args: vec!["verify.py".into(), (*id).into()],
                    },
                    timeout_secs: 2,
                    success_codes: vec![0],
                    failure_codes: vec![1],
                }],
                protected_paths: vec!["verify.py".into()],
                origin: Some("local deterministic fixture".into()),
            })
            .collect(),
    };
    write(
        &root.join("suite.yaml"),
        &serde_json::to_string_pretty(&suite).unwrap(),
    );
    let definition = ExperimentDefinition {
        schema_version: 1,
        name: "improvement".into(),
        suite: "suite.yaml".into(),
        baseline: "baseline.toml".into(),
        candidate: "candidate.toml".into(),
        repeats: 2,
        concurrency: 2,
        seed: 42,
    };
    write(
        &root.join("experiment.yaml"),
        &serde_json::to_string_pretty(&definition).unwrap(),
    );
    temp
}
fn cli(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_metrixa"))
        .current_dir(root)
        .arg("--data-dir")
        .arg(root.join("data"))
        .args(args)
        .output()
        .unwrap()
}
fn run(root: &Path) -> Output {
    cli(root, &["--json", "run", "--experiment", "experiment.yaml"])
}
fn report(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!(
            "stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}
fn check(value: &serde_json::Value, secret: &str) {
    match value {
        serde_json::Value::String(text) => assert!(!text.contains(secret)),
        serde_json::Value::Array(values) => values.iter().for_each(|value| check(value, secret)),
        serde_json::Value::Object(values) => {
            for (key, value) in values {
                assert!(!key.contains(secret));
                check(value, secret);
            }
        }
        _ => {}
    }
}
#[test]
fn escaped_definition_secrets_never_reach_storage_or_exports() {
    let temp = fixture();
    let root = temp.path();
    let initial = run(root);
    assert!(initial.status.success());
    let id = report(&initial)["experiment"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let original = fs::read_to_string(root.join("candidate.toml")).unwrap();
    for (secret, in_key) in [
        ("quoted-\"-credential", false),
        ("backslash-\\-credential", false),
        ("newline-\n-credential", false),
        ("tab-\t-credential", false),
        ("[REDACTED]", false),
        ("key-\"-credential", true),
    ] {
        let mut profile: AgentProfile = toml::from_str(&original).unwrap();
        profile.environment = vec!["METRIXA_DEFINITION_SECRET".into()];
        profile.context_files.insert(
            if in_key {
                format!("{secret}.txt")
            } else {
                "credential.txt".into()
            },
            if in_key {
                "context".into()
            } else {
                format!("credential={secret}")
            },
        );
        write(
            &root.join("candidate.toml"),
            &toml::to_string(&profile).unwrap(),
        );
        let rejected = Command::new(env!("CARGO_BIN_EXE_metrixa"))
            .current_dir(root)
            .env("METRIXA_DEFINITION_SECRET", secret)
            .args(["--json", "run", "--experiment", "experiment.yaml"])
            .output()
            .unwrap();
        assert_eq!(rejected.status.code(), Some(2));
        let stderr = String::from_utf8(rejected.stderr).unwrap();
        assert!(
            stderr.contains("definition contains a forwarded secret"),
            "{stderr}"
        );
        assert!(!stderr.contains(secret));
        let store = Store::open(&root.join("data")).unwrap();
        let experiments = store.experiments().unwrap();
        assert_eq!(experiments.len(), 1);
        for experiment in experiments {
            check(&serde_json::to_value(&experiment).unwrap(), secret);
            check(
                &serde_json::to_value(store.trials(experiment.id).unwrap()).unwrap(),
                secret,
            );
        }
        let exported = cli(root, &["export", &id]);
        assert!(exported.status.success());
        check(&report(&exported), secret);
    }
}

#[test]
fn public_discovery_failures_preserve_outcomes_and_redacted_evidence() {
    let temp = fixture();
    let root = temp.path();
    let marker = root.join("discovery-started");
    let secret = "discovery-\"-credential";
    let python = |body: &str| CommandSpec {
        program: "python3".into(),
        args: vec![
            "-u".into(),
            "-c".into(),
            format!(
                "import os,sys,time,signal; print(os.environ['METRIXA_DISCOVERY_SECRET'], file=sys.stderr, flush=True); {body}"
            ),
        ],
    };
    for (command, outcome, status, exit, code) in [
        (
            python("sys.exit(27)"),
            TrialOutcome::AgentError,
            ExecutionStatus::Exited,
            Some(27),
            5,
        ),
        (
            python("os.kill(os.getpid(), signal.SIGKILL)"),
            TrialOutcome::AgentError,
            ExecutionStatus::Exited,
            None,
            5,
        ),
        (
            CommandSpec {
                program: root
                    .join("missing-version-probe")
                    .to_string_lossy()
                    .into_owned(),
                args: vec![],
            },
            TrialOutcome::InfrastructureError,
            ExecutionStatus::SpawnFailed,
            None,
            3,
        ),
        (
            python("sys.stdout.write('x' * 70000); sys.stdout.flush()"),
            TrialOutcome::AgentError,
            ExecutionStatus::OutputLimit,
            None,
            5,
        ),
        (
            python("pass"),
            TrialOutcome::ConfigurationError,
            ExecutionStatus::Exited,
            Some(0),
            2,
        ),
        (
            python("time.sleep(30)"),
            TrialOutcome::TimedOut,
            ExecutionStatus::TimedOut,
            None,
            4,
        ),
        (
            python(&format!(
                "open({}, 'w').close(); time.sleep(30)",
                serde_json::to_string(&marker).unwrap()
            )),
            TrialOutcome::Cancelled,
            ExecutionStatus::Cancelled,
            None,
            130,
        ),
    ] {
        let mut candidate = profile("after", BTreeMap::new());
        candidate.environment = vec!["METRIXA_DISCOVERY_SECRET".into()];
        candidate.agent = AgentConfig::Executable {
            command: CommandSpec {
                program: "python3".into(),
                args: vec![
                    "-c".into(),
                    "raise AssertionError('task must not start after failed discovery')".into(),
                ],
            },
            version_command: Some(command.clone()),
            prompt_transport: PromptTransport::Stdin,
        };
        write(
            &root.join("candidate.toml"),
            &toml::to_string(&candidate).unwrap(),
        );
        let mut process = Command::new(env!("CARGO_BIN_EXE_metrixa"));
        process
            .current_dir(root)
            .env("METRIXA_DISCOVERY_SECRET", secret)
            .args(["--json", "run", "--experiment", "experiment.yaml"]);
        let output = if outcome == TrialOutcome::Cancelled {
            let mut child = process
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            for _ in 0..500 {
                if marker.exists() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            if !marker.exists() {
                let _ = child.kill();
                let output = child.wait_with_output().unwrap();
                panic!(
                    "discovery did not start: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            nix::sys::signal::kill(
                nix::unistd::Pid::from_raw(child.id() as i32),
                nix::sys::signal::Signal::SIGINT,
            )
            .unwrap();
            child.wait_with_output().unwrap()
        } else {
            process.output().unwrap()
        };
        assert_eq!(
            output.status.code(),
            Some(code),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let report = report(&output);
        check(&report, secret);
        let id: ExperimentId = serde_json::from_value(report["experiment"]["id"].clone()).unwrap();
        let identifier = id.to_string();
        let store = Store::open(&root.join("data")).unwrap();
        check(
            &serde_json::to_value(store.experiment(id).unwrap()).unwrap(),
            secret,
        );
        let trials = store.trials(id).unwrap();
        check(&serde_json::to_value(&trials).unwrap(), secret);
        let candidates: Vec<_> = trials
            .iter()
            .filter(|trial| trial.variant_id == "candidate")
            .collect();
        assert_eq!(candidates.len(), 4);
        for trial in candidates {
            assert_eq!(trial.outcome, Some(outcome));
            assert_eq!(trial.state, TrialState::Completed);
            let record = trial.execution.as_ref().unwrap();
            assert_eq!(record.status, status);
            assert_eq!(record.command[0], command.program);
            if status == ExecutionStatus::Exited || status == ExecutionStatus::SpawnFailed {
                assert_eq!(record.exit_code, exit);
            }
            assert!(trial.evaluations.is_empty());
            assert!(trial.metrics.iter().all(|metric| metric.value.is_none()));
            let discovery = trial
                .artifacts
                .iter()
                .find(|artifact| artifact.kind == "discovery")
                .unwrap();
            let evidence: serde_json::Value =
                serde_json::from_str(&Evidence::read(store.root(), discovery).unwrap()).unwrap();
            assert_eq!(evidence["phase"], "agent_discovery");
            assert_eq!(evidence["outcome"], serde_json::to_value(outcome).unwrap());
            check(&evidence, secret);
            for artifact in &trial.artifacts {
                let text = Evidence::read(store.root(), artifact).unwrap();
                assert!(!text.contains(secret));
                if artifact.kind == "discovery-stderr" && status != ExecutionStatus::SpawnFailed {
                    assert!(text.contains("[REDACTED]"));
                }
            }
        }
        assert!(
            cli(root, &["inspect", &identifier, "--verify"])
                .status
                .success()
        );
        let exported = cli(root, &["export", &identifier]);
        assert!(exported.status.success());
        check(&serde_json::from_slice(&exported.stdout).unwrap(), secret);
        let comparison = cli(root, &["--json", "compare", &identifier]);
        assert!(comparison.status.success());
        let comparison: serde_json::Value = serde_json::from_slice(&comparison.stdout).unwrap();
        assert_eq!(comparison["comparison"]["valid_pairs"], 0);
        assert!(
            comparison["comparison"]
                .get("correctness_delta")
                .unwrap()
                .is_null()
        );
        assert_eq!(cli(root, &["gate", &identifier]).status.code(), Some(1));
    }
}

#[test]
fn public_cli_repeated_pairs_inspection_and_evidence_integrity() {
    let temp = fixture();
    let root = temp.path();
    assert!(
        cli(root, &["validate", "--experiment", "experiment.yaml"])
            .status
            .success()
    );
    let output = run(root);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = report(&output);
    let trials = report["trials"].as_array().unwrap();
    assert_eq!(trials.len(), 8);
    for trial in trials {
        assert_eq!(trial["state"], "completed");
        assert_eq!(
            trial["outcome"],
            if trial["variant_id"] == "baseline" {
                "failed"
            } else {
                "passed"
            }
        );
        assert!(trial["workspace"].is_null());
    }
    let id = report["experiment"]["id"].as_str().unwrap();
    assert!(cli(root, &["inspect", id, "--verify"]).status.success());
    assert!(cli(root, &["list"]).status.success());
    assert_eq!(
        fs::read_to_string(root.join("repo/answer.py")).unwrap(),
        "def add(a,b): return a-b\ndef sub(a,b): return a+b\n"
    );
    for path in ["data/workspaces", "data/controls"] {
        assert_eq!(fs::read_dir(root.join(path)).unwrap().count(), 0);
    }
    let store = Store::open(&root.join("data")).unwrap();
    let experiment = store.experiments().unwrap().pop().unwrap();
    let trials = store.trials(experiment.id).unwrap();
    for trial in &trials {
        for artifact in &trial.artifacts {
            Evidence::read(store.root(), artifact).unwrap();
        }
    }
    let candidate = trials.iter().find(|t| t.variant_id == "candidate").unwrap();
    let patch = candidate
        .artifacts
        .iter()
        .find(|a| a.kind == "patch")
        .unwrap();
    let text = Evidence::read(store.root(), patch).unwrap();
    assert!(text.contains("+def add(a,b): return a+b"));
    assert!(!text.contains("context.txt"));
    assert!(
        cli(root, &["artifact", &candidate.id.to_string(), "patch"])
            .status
            .success()
    );
    assert!(
        cli(root, &["trial", &candidate.id.to_string()])
            .status
            .success()
    );
    fs::write(store.root().join(&patch.relative_path), "tampered").unwrap();
    assert_eq!(
        cli(root, &["inspect", id, "--verify"]).status.code(),
        Some(3)
    );
}
#[test]
fn public_cli_configuration_agent_and_evaluator_errors_are_actionable() {
    let temp = fixture();
    let root = temp.path();
    let mut candidate = profile("after", BTreeMap::new());
    candidate.agent = AgentConfig::Executable {
        command: CommandSpec {
            program: "/missing/metrixa-fixture-agent".into(),
            args: vec![],
        },
        version_command: None,
        prompt_transport: PromptTransport::Stdin,
    };
    write(
        &root.join("candidate.toml"),
        &toml::to_string_pretty(&candidate).unwrap(),
    );
    let output = run(root);
    assert_eq!(output.status.code(), Some(2));
    let value = report(&output);
    assert!(
        value["trials"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["variant_id"] == "candidate")
            .all(|t| t["outcome"] == "configuration_error")
    );
    candidate.agent = AgentConfig::Mock {
        edits: BTreeMap::new(),
        delay_ms: 0,
        exit_code: 9,
    };
    write(
        &root.join("candidate.toml"),
        &toml::to_string_pretty(&candidate).unwrap(),
    );
    assert_eq!(run(root).status.code(), Some(5));
    candidate.agent = AgentConfig::Mock {
        edits: BTreeMap::from([("verify.py".into(), "pass\n".into())]),
        delay_ms: 0,
        exit_code: 0,
    };
    write(
        &root.join("candidate.toml"),
        &toml::to_string_pretty(&candidate).unwrap(),
    );
    let output = run(root);
    assert_eq!(output.status.code(), Some(5));
    assert!(
        report(&output)["trials"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["variant_id"] == "candidate")
            .all(|t| t["evaluations"].as_array().unwrap().is_empty())
    );
    candidate.agent = AgentConfig::Mock {
        edits: BTreeMap::new(),
        delay_ms: 0,
        exit_code: 0,
    };
    write(
        &root.join("candidate.toml"),
        &toml::to_string_pretty(&candidate).unwrap(),
    );
    let mut suite: TaskSuite = config_suite(root);
    suite.tasks[0].evaluators[0].command.args = vec!["-c".into(), "raise SystemExit(2)".into()];
    write(
        &root.join("suite.yaml"),
        &serde_json::to_string_pretty(&suite).unwrap(),
    );
    assert_eq!(run(root).status.code(), Some(6));
    let mut project: Project =
        toml::from_str(&fs::read_to_string(root.join("metrixa.toml")).unwrap()).unwrap();
    project.execution = ExecutionPolicy::Host { trusted: false };
    write(
        &root.join("metrixa.toml"),
        &toml::to_string_pretty(&project).unwrap(),
    );
    assert_eq!(run(root).status.code(), Some(2));
}
#[test]
fn public_comparisons_exports_and_regression_gate_exit_codes() {
    let temp = fixture();
    let root = temp.path();
    let output = run(root);
    assert!(output.status.success());
    let value = report(&output);
    let id = value["experiment"]["id"].as_str().unwrap();
    let compared = cli(root, &["--json", "compare", id, "--pass-at-k", "2"]);
    assert!(compared.status.success());
    let comparison = report(&compared);
    assert_eq!(comparison["comparison"]["correctness_delta"]["value"], 1.0);
    assert_eq!(comparison["comparison"]["valid_pairs"], 4);
    assert!(comparison["metrics"]["cost"]["estimate"].is_null());
    assert!(comparison["pass_at_k"]["candidate"]["value"].is_null());
    assert!(
        cli(
            root,
            &["gate", id, "--minimum-delta", "0.5", "--require-interval"]
        )
        .status
        .success()
    );
    assert_eq!(
        cli(root, &["gate", id, "--minimum-pairs", "5"])
            .status
            .code(),
        Some(1)
    );
    let exported = cli(root, &["export", id, "--format", "csv"]);
    assert!(exported.status.success());
    assert_eq!(
        String::from_utf8(exported.stdout).unwrap().lines().count(),
        9
    );
    let exported = cli(root, &["export", id, "--output", "result.json"]);
    assert!(exported.status.success());
    assert_eq!(
        cli(root, &["export", id, "--output", "result.json"])
            .status
            .code(),
        Some(3)
    );
    let store = Store::open(&root.join("data")).unwrap();
    let experiment = store.experiments().unwrap().pop().unwrap();
    let mut trials = store.trials(experiment.id).unwrap();
    trials.pop();
    let partial = metrixa::comparison::compare(&experiment, &trials, None).unwrap();
    assert_eq!(partial.comparison.missing_trials, 1);
    assert!(
        !metrixa::comparison::gate(
            &partial,
            RegressionGate {
                minimum_delta: 0.0,
                require_interval: false,
                minimum_pairs: 1,
                allow_invalid: false
            }
        )
        .unwrap()
        .passed
    );
    let mut definition = metrixa::config::load_experiment(&root.join("experiment.yaml")).unwrap();
    std::mem::swap(&mut definition.baseline, &mut definition.candidate);
    write(
        &root.join("experiment.yaml"),
        &serde_json::to_string_pretty(&definition).unwrap(),
    );
    let output = run(root);
    assert!(output.status.success());
    let value = report(&output);
    let id = value["experiment"]["id"].as_str().unwrap();
    assert_eq!(cli(root, &["gate", id]).status.code(), Some(1));
    let compared = report(&cli(root, &["--json", "compare", id]));
    assert_eq!(compared["comparison"]["correctness_delta"]["value"], -1.0);
    for (file, id, code) in [
        ("baseline.toml", "before", "import sys; sys.stdin.read()"),
        (
            "candidate.toml",
            "after",
            "from pathlib import Path; Path('answer.py').write_text('def add(a,b): return a+b\\ndef sub(a,b): return a-b\\n')",
        ),
    ] {
        let mut p = profile(id, BTreeMap::new());
        p.agent = AgentConfig::Executable {
            command: CommandSpec {
                program: "python3".into(),
                args: vec!["-c".into(), code.into()],
            },
            version_command: None,
            prompt_transport: PromptTransport::Stdin,
        };
        p.sampling = SamplingProtocol::Independent;
        write(&root.join(file), &toml::to_string_pretty(&p).unwrap());
    }
    std::mem::swap(&mut definition.baseline, &mut definition.candidate);
    write(
        &root.join("experiment.yaml"),
        &serde_json::to_string_pretty(&definition).unwrap(),
    );
    let output = run(root);
    assert!(output.status.success());
    let value = report(&output);
    let id = value["experiment"]["id"].as_str().unwrap();
    let compared = report(&cli(root, &["--json", "compare", id, "--pass-at-k", "2"]));
    assert_eq!(compared["pass_at_k"]["baseline"]["value"], 0.0);
    assert_eq!(compared["pass_at_k"]["candidate"]["value"], 1.0);
}
#[test]
fn public_timeout_cancellation_secret_redaction_and_cleanup() {
    let temp = fixture();
    let root = temp.path();
    let mut p = profile("after", BTreeMap::new());
    p.agent = AgentConfig::Mock {
        edits: BTreeMap::new(),
        delay_ms: 3000,
        exit_code: 0,
    };
    write(
        &root.join("candidate.toml"),
        &toml::to_string_pretty(&p).unwrap(),
    );
    let mut project: Project =
        toml::from_str(&fs::read_to_string(root.join("metrixa.toml")).unwrap()).unwrap();
    project.timeout_secs = 1;
    write(
        &root.join("metrixa.toml"),
        &toml::to_string_pretty(&project).unwrap(),
    );
    assert_eq!(run(root).status.code(), Some(4));
    project.timeout_secs = 30;
    write(
        &root.join("metrixa.toml"),
        &toml::to_string_pretty(&project).unwrap(),
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_metrixa"))
        .current_dir(root)
        .args(["run", "--experiment", "experiment.yaml"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut active = None;
    while std::time::Instant::now() < deadline {
        if let Ok(store) = Store::open(&root.join("data")) {
            for e in store.experiments().unwrap() {
                if e.state == ExperimentState::Running
                    && store
                        .trials(e.id)
                        .unwrap()
                        .iter()
                        .any(|t| t.state == TrialState::Running)
                {
                    active = Some(e.id);
                    break;
                }
            }
        }
        if active.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if active.is_none() {
        let _ = child.kill();
        let _ = child.wait();
        panic!("CLI did not reach a running trial");
    }
    nix::sys::signal::kill(
        nix::unistd::Pid::from_raw(child.id() as i32),
        nix::sys::signal::Signal::SIGINT,
    )
    .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let code = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status.code();
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("cancellation did not finish cleanup");
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert_eq!(code, Some(130));
    let store = Store::open(&root.join("data")).unwrap();
    assert_eq!(
        store.experiment(active.unwrap()).unwrap().state,
        ExperimentState::Interrupted
    );
    assert!(
        store
            .trials(active.unwrap())
            .unwrap()
            .iter()
            .all(|t| t.state == TrialState::Completed)
    );
    for path in ["data/workspaces", "data/controls"] {
        assert_eq!(fs::read_dir(root.join(path)).unwrap().count(), 0);
    }
    let secret = "opaque-fixture-\\\"-secret";
    p.environment = vec!["METRIXA_FIXTURE_SECRET".into()];
    p.agent = AgentConfig::Executable {
        command: CommandSpec {
            program: "python3".into(),
            args: vec![
                "-c".into(),
                "import os; print(os.environ['METRIXA_FIXTURE_SECRET'])".into(),
            ],
        },
        version_command: None,
        prompt_transport: PromptTransport::Stdin,
    };
    write(
        &root.join("candidate.toml"),
        &toml::to_string_pretty(&p).unwrap(),
    );
    let output = Command::new(env!("CARGO_BIN_EXE_metrixa"))
        .current_dir(root)
        .args(["--json", "run", "--experiment", "experiment.yaml"])
        .env("METRIXA_FIXTURE_SECRET", secret)
        .output()
        .unwrap();
    assert!(output.status.success());
    let value = report(&output);
    let id = metrixa::domain::ExperimentId(
        uuid::Uuid::parse_str(value["experiment"]["id"].as_str().unwrap()).unwrap(),
    );
    for trial in store.trials(id).unwrap() {
        for artifact in trial.artifacts {
            let text = Evidence::read(store.root(), &artifact).unwrap();
            assert!(!text.contains(secret));
            if trial.variant_id == "candidate" && artifact.kind == "agent-stdout" {
                assert!(text.contains("[REDACTED]"));
            }
        }
    }
    assert!(!String::from_utf8(output.stdout).unwrap().contains(secret));
    p.agent=AgentConfig::Executable {command:CommandSpec {program:"python3".into(),args:vec!["-c".into(),"import os; from pathlib import Path; Path('leak.txt').write_text(os.environ['METRIXA_FIXTURE_SECRET'])".into()]},version_command:None,prompt_transport:PromptTransport::Stdin};
    write(
        &root.join("candidate.toml"),
        &toml::to_string_pretty(&p).unwrap(),
    );
    let output = Command::new(env!("CARGO_BIN_EXE_metrixa"))
        .current_dir(root)
        .args(["--json", "run", "--experiment", "experiment.yaml"])
        .env("METRIXA_FIXTURE_SECRET", secret)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(5));
    let value = report(&output);
    assert!(
        value["trials"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["variant_id"] == "candidate")
            .all(|t| t["outcome"] == "agent_error"
                && t["evaluations"].as_array().unwrap().is_empty())
    );
    project.execution = ExecutionPolicy::Container {
        image: "alpine:latest".into(),
        cpus: 0.5,
        memory_mb: 64,
        pids: 32,
        network: NetworkPolicy::None,
    };
    write(
        &root.join("metrixa.toml"),
        &toml::to_string_pretty(&project).unwrap(),
    );
    let output = Command::new(env!("CARGO_BIN_EXE_metrixa"))
        .current_dir(root)
        .args(["run", "--experiment", "experiment.yaml"])
        .env("DOCKER_HOST", "tcp://127.0.0.1:2375")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}
#[test]
fn public_binary_patch_secrets_never_reach_retained_evidence() {
    fn inspect_files(root: &Path, secret: &[u8], binary_allowed: bool) {
        for entry in fs::read_dir(root).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                inspect_files(&path, secret, binary_allowed);
            } else {
                let data = fs::read(&path).unwrap();
                assert!(!data.windows(secret.len()).any(|bytes| bytes == secret));
                if !binary_allowed {
                    assert!(
                        !data
                            .windows(b"GIT binary patch".len())
                            .any(|bytes| bytes == b"GIT binary patch")
                    );
                }
            }
        }
    }
    let secret = "binary-☃-\"-credential\nsecond-line";
    for case in ["add", "replace", "delete", "filename", "multiline", "safe"] {
        let temp = fixture();
        let root = temp.path();
        if matches!(case, "replace" | "delete") {
            let mut data = b"\0\xffbefore:".to_vec();
            data.extend_from_slice(secret.as_bytes());
            data.push(0);
            fs::write(root.join("repo/artifact.bin"), data).unwrap();
            git(&root.join("repo"), &["add", "."]);
            git(
                &root.join("repo"),
                &[
                    "-c",
                    "user.name=Metrixa fixture",
                    "-c",
                    "user.email=fixture@example.invalid",
                    "commit",
                    "--quiet",
                    "-m",
                    "binary baseline",
                ],
            );
        }
        let body = match case {
            "add" => "Path('artifact.bin').write_bytes(b'\\x00\\xff' + secret.encode() + b'\\x00')",
            "replace" => "Path('artifact.bin').write_bytes(b'\\x00\\xffsafe replacement')",
            "delete" => "Path('artifact.bin').unlink()",
            "filename" => "Path(secret + '.bin').write_bytes(b'\\x00safe')",
            "multiline" => "Path('leak.txt').write_text(secret)",
            "safe" => {
                "Path('artifact.bin').write_bytes(b'\\x00\\xffsafe\\x00'); Path('empty.txt').touch(); Path('answer.py').write_text('def add(a,b): return a+b\\ndef sub(a,b): return a-b\\n')"
            }
            _ => unreachable!(),
        };
        let mut candidate = metrixa::config::load_profile(&root.join("candidate.toml")).unwrap();
        candidate.environment = vec!["METRIXA_BINARY_SECRET".into()];
        candidate.agent = AgentConfig::Executable {
            command: CommandSpec {
                program: "python3".into(),
                args: vec![
                    "-c".into(),
                    format!(
                        "import os; from pathlib import Path; secret = os.environ['METRIXA_BINARY_SECRET']; {body}"
                    ),
                ],
            },
            version_command: None,
            prompt_transport: PromptTransport::Stdin,
        };
        write(
            &root.join("candidate.toml"),
            &toml::to_string_pretty(&candidate).unwrap(),
        );
        let output = Command::new(env!("CARGO_BIN_EXE_metrixa"))
            .current_dir(root)
            .args(["--json", "run", "--experiment", "experiment.yaml"])
            .env("METRIXA_BINARY_SECRET", secret)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(if case == "safe" { 0 } else { 5 }),
            "case {case}: stderr={} stdout={}",
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        );
        let value = report(&output);
        check(&value, secret);
        let identifier = value["experiment"]["id"].as_str().unwrap();
        let store = Store::open(&root.join("data")).unwrap();
        let id = ExperimentId(uuid::Uuid::parse_str(identifier).unwrap());
        check(
            &serde_json::to_value(store.experiment(id).unwrap()).unwrap(),
            secret,
        );
        let trials = store.trials(id).unwrap();
        assert_eq!(
            trials
                .iter()
                .filter(|trial| trial.variant_id == "candidate")
                .count(),
            4
        );
        for trial in &trials {
            check(&serde_json::to_value(trial).unwrap(), secret);
            if trial.variant_id == "candidate" {
                assert_eq!(
                    trial.outcome,
                    Some(if case == "safe" {
                        TrialOutcome::Passed
                    } else {
                        TrialOutcome::AgentError
                    })
                );
                if case == "safe" {
                    let artifact = trial
                        .artifacts
                        .iter()
                        .find(|artifact| artifact.kind == "patch")
                        .unwrap();
                    let patch = Evidence::read(store.root(), artifact).unwrap();
                    assert!(patch.contains("GIT binary patch"));
                    let recovery = tempfile::tempdir().unwrap();
                    git(
                        root,
                        &[
                            "clone",
                            "--quiet",
                            "--no-hardlinks",
                            "repo",
                            recovery.path().to_str().unwrap(),
                        ],
                    );
                    let patch_path = recovery.path().join("candidate.diff");
                    fs::write(&patch_path, patch).unwrap();
                    git(
                        recovery.path(),
                        &["apply", "--binary", patch_path.to_str().unwrap()],
                    );
                    assert_eq!(
                        fs::read(recovery.path().join("artifact.bin")).unwrap(),
                        b"\0\xffsafe\0"
                    );
                } else {
                    assert!(trial.evaluations.is_empty());
                    assert!(
                        trial
                            .artifacts
                            .iter()
                            .all(|artifact| artifact.kind != "patch")
                    );
                }
            }
            for artifact in &trial.artifacts {
                let content = Evidence::read(store.root(), artifact).unwrap();
                assert!(!content.contains(secret));
            }
        }
        assert!(
            cli(root, &["inspect", identifier, "--verify"])
                .status
                .success()
        );
        let exported = cli(root, &["export", identifier]);
        assert!(exported.status.success());
        check(&serde_json::from_slice(&exported.stdout).unwrap(), secret);
        for directory in ["data/workspaces", "data/controls"] {
            assert_eq!(fs::read_dir(root.join(directory)).unwrap().count(), 0);
        }
        inspect_files(&root.join("data"), secret.as_bytes(), case == "safe");
    }
}
#[test]
fn public_pi_stream_fragments_never_reach_retained_evidence() {
    use std::os::unix::fs::PermissionsExt;
    let secret = "pi-stream-☃-\"-credential\nsecond-line";
    for case in ["passed", "nonzero", "truncated", "output_limit", "timeout"] {
        let temp = fixture();
        let root = temp.path();
        let executable = root.join("fixture-pi.py");
        let script = r#"#!/usr/bin/env python3
import json, os, pathlib, sys, time
if '--version' in sys.argv:
    print('1.6.1')
    sys.exit(0)
case = CASE
secret = os.environ['METRIXA_PI_FRAGMENT_SECRET']
def emit(value, stream=sys.stdout):
    print(json.dumps(value, ensure_ascii=False), file=stream, flush=True)
emit({'type':'session','version':3})
emit({'type':'agent_start'})
emit({'type':'tool_execution_start'})
for index, character in enumerate(secret):
    event = {'type':'message_update','assistantMessageEvent':{'type':'text_delta','contentIndex':0,'delta':character},'message':{'role':'assistant','content':[{'type':'text','text':secret[:index+1]}]}}
    emit(event)
    emit(event, sys.stderr)
pathlib.Path('answer.py').write_text('def add(a,b): return a+b\ndef sub(a,b): return a-b\n')
if case == 'truncated':
    sys.stdout.write('{"type":"message_update","assistantMessageEvent":{"type":"text_delta","delta":')
    sys.stdout.flush()
    sys.exit(0)
if case == 'output_limit':
    print('x'*70000, flush=True)
    time.sleep(30)
if case == 'timeout':
    time.sleep(30)
emit({'type':'message_end','message':{'role':'assistant','stopReason':'stop','content':[{'type':'text','text':secret}],'usage':{'input':4,'output':5,'cacheRead':0,'cacheWrite':0,'totalTokens':9}}})
emit({'type':'agent_settled','aborted':False})
sys.exit(27 if case == 'nonzero' else 0)
"#;
        write(
            &executable,
            &script.replace("CASE", &serde_json::to_string(case).unwrap()),
        );
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        let mut candidate = profile("after", BTreeMap::new());
        candidate.agent = AgentConfig::Pi {
            executable: executable.to_str().unwrap().into(),
            provider: "fixture".into(),
            model: "fixture".into(),
            thinking: None,
            tools: vec![],
            endpoint: None,
        };
        candidate.environment = vec!["METRIXA_PI_FRAGMENT_SECRET".into()];
        write(
            &root.join("candidate.toml"),
            &toml::to_string_pretty(&candidate).unwrap(),
        );
        let output = Command::new(env!("CARGO_BIN_EXE_metrixa"))
            .current_dir(root)
            .args(["--json", "run", "--experiment", "experiment.yaml"])
            .env("METRIXA_PI_FRAGMENT_SECRET", secret)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(match case {
                "passed" => 0,
                "timeout" => 4,
                _ => 5,
            }),
            "case {case}: stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        let value = report(&output);
        check(&value, secret);
        let identifier = value["experiment"]["id"].as_str().unwrap();
        let store = Store::open(&root.join("data")).unwrap();
        let id = ExperimentId(uuid::Uuid::parse_str(identifier).unwrap());
        check(
            &serde_json::to_value(store.experiment(id).unwrap()).unwrap(),
            secret,
        );
        let trials = store.trials(id).unwrap();
        assert_eq!(trials.len(), 8);
        for trial in &trials {
            check(&serde_json::to_value(trial).unwrap(), secret);
            if trial.variant_id == "candidate" {
                assert_eq!(
                    trial.outcome,
                    Some(match case {
                        "passed" => TrialOutcome::Passed,
                        "timeout" => TrialOutcome::TimedOut,
                        _ => TrialOutcome::AgentError,
                    })
                );
                let tokens = trial
                    .metrics
                    .iter()
                    .find(|metric| metric.name == "total_tokens")
                    .unwrap();
                assert_eq!(tokens.value, (case == "passed").then_some(9.0));
                if case != "passed" {
                    assert!(trial.evaluations.is_empty());
                }
            }
            for artifact in &trial.artifacts {
                let content = Evidence::read(store.root(), artifact).unwrap();
                assert!(!content.contains(secret));
                let recovered: String = content
                    .lines()
                    .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
                    .filter_map(|event| {
                        event["assistantMessageEvent"]["delta"]
                            .as_str()
                            .map(str::to_owned)
                    })
                    .collect();
                assert!(
                    !recovered.contains(secret),
                    "credential recovered from retained deltas: case {case}, artifact {}",
                    artifact.kind
                );
                if trial.variant_id == "candidate"
                    && matches!(artifact.kind.as_str(), "agent-stdout" | "agent-stderr")
                {
                    assert!(content.contains("payloads omitted"));
                }
            }
        }
        assert!(
            cli(root, &["inspect", identifier, "--verify"])
                .status
                .success()
        );
        let exported = cli(root, &["export", identifier]);
        assert!(exported.status.success());
        check(&serde_json::from_slice(&exported.stdout).unwrap(), secret);
        for directory in ["data/workspaces", "data/controls"] {
            assert_eq!(fs::read_dir(root.join(directory)).unwrap().count(), 0);
        }
    }
}
fn config_suite(root: &Path) -> TaskSuite {
    metrixa::config::load_suite(&root.join("suite.yaml")).unwrap()
}
