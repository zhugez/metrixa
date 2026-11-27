use metrixa::{
    domain::*,
    evaluation::{self, Evidence},
    runner::{Cancellation, Runner},
};
use std::{collections::BTreeMap, fs};
fn project(path: &std::path::Path) -> Project {
    Project {
        schema_version: 1,
        name: "grading".into(),
        repository: path.into(),
        reference: "HEAD".into(),
        data_dir: path.join("data"),
        execution: ExecutionPolicy::Host { trusted: true },
        timeout_secs: 3,
        output_limit_bytes: 4096,
        retain_workspaces: false,
    }
}
fn evaluator(id: &str, kind: EvaluatorKind, args: &[&str]) -> Evaluator {
    Evaluator {
        id: id.into(),
        kind,
        command: CommandSpec {
            program: "python3".into(),
            args: args.iter().map(|s| s.to_string()).collect(),
        },
        timeout_secs: 2,
        success_codes: vec![0],
        failure_codes: vec![1],
    }
}
fn task() -> Task {
    Task {
        id: "addition".into(),
        prompt: "Fix addition".into(),
        evaluators: vec![
            evaluator(
                "tests",
                EvaluatorKind::Test,
                &["-c", "import answer; assert answer.add(2,3)==5"],
            ),
            evaluator(
                "build",
                EvaluatorKind::Build,
                &["-m", "py_compile", "answer.py"],
            ),
            evaluator(
                "analysis",
                EvaluatorKind::Analysis,
                &[
                    "-c",
                    "import ast; tree=ast.parse(open('answer.py').read()); assert len(tree.body)==1",
                ],
            ),
            evaluator(
                "assertion",
                EvaluatorKind::Assertion,
                &[
                    "-c",
                    "from pathlib import Path; assert Path('answer.py').is_file()",
                ],
            ),
        ],
        protected_paths: vec![],
        origin: None,
    }
}
#[tokio::test]
async fn four_evaluator_kinds_and_operational_failures_stay_distinct() {
    let temp = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let project = project(temp.path());
    let runner = Runner::new(2).unwrap();
    let cancel = Cancellation::default();
    fs::write(temp.path().join("answer.py"), "def add(a,b): return a+b\n").unwrap();
    let evidence = Evidence::new(root.path(), TrialId::new(), vec![]).unwrap();
    let grade = evaluation::grade(&runner, &project, &task(), temp.path(), &evidence, &cancel)
        .await
        .unwrap();
    assert_eq!(grade.outcome, TrialOutcome::Passed);
    assert_eq!(grade.evaluations.len(), 4);
    assert_eq!(grade.artifacts.len(), 8);
    for artifact in &grade.artifacts {
        Evidence::read(root.path(), artifact).unwrap();
    }
    fs::write(temp.path().join("answer.py"), "def add(a,b): return a-b\n").unwrap();
    fs::remove_dir_all(temp.path().join("__pycache__")).unwrap();
    let grade = evaluation::grade(
        &runner,
        &project,
        &task(),
        temp.path(),
        &Evidence::new(root.path(), TrialId::new(), vec![]).unwrap(),
        &cancel,
    )
    .await
    .unwrap();
    assert_eq!(grade.outcome, TrialOutcome::Failed);
    let mut bad = task();
    bad.evaluators = vec![evaluator(
        "crash",
        EvaluatorKind::Test,
        &["-c", "raise SystemExit(2)"],
    )];
    let grade = evaluation::grade(
        &runner,
        &project,
        &bad,
        temp.path(),
        &Evidence::new(root.path(), TrialId::new(), vec![]).unwrap(),
        &cancel,
    )
    .await
    .unwrap();
    assert_eq!(grade.outcome, TrialOutcome::EvaluatorError);
    bad.evaluators[0].command.program = "/no/such/evaluator".into();
    assert_eq!(
        evaluation::grade(
            &runner,
            &project,
            &bad,
            temp.path(),
            &Evidence::new(root.path(), TrialId::new(), vec![]).unwrap(),
            &cancel
        )
        .await
        .unwrap()
        .outcome,
        TrialOutcome::EvaluatorError
    );
    bad.evaluators[0].command = CommandSpec {
        program: "/bin/sleep".into(),
        args: vec!["3".into()],
    };
    bad.evaluators[0].timeout_secs = 1;
    assert_eq!(
        evaluation::grade(
            &runner,
            &project,
            &bad,
            temp.path(),
            &Evidence::new(root.path(), TrialId::new(), vec![]).unwrap(),
            &cancel
        )
        .await
        .unwrap()
        .outcome,
        TrialOutcome::TimedOut
    );
}
#[test]
fn protected_file_changes_and_artifact_tampering_are_detected() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir(temp.path().join("tests")).unwrap();
    fs::write(temp.path().join("tests/check.py"), "assert True\n").unwrap();
    let paths = vec!["tests".into()];
    let before = evaluation::protect(temp.path(), &paths).unwrap();
    fs::write(temp.path().join("tests/check.py"), "pass\n").unwrap();
    assert_ne!(before, evaluation::protect(temp.path(), &paths).unwrap());
    fs::remove_file(temp.path().join("tests/check.py")).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", temp.path().join("tests/check.py")).unwrap();
    assert!(evaluation::protect(temp.path(), &paths).is_err());
    let data = tempfile::tempdir().unwrap();
    let evidence = Evidence::new(
        data.path(),
        TrialId::new(),
        vec!["credential-should-not-persist".into()],
    )
    .unwrap();
    let mut metadata = BTreeMap::new();
    metadata.insert("value", "credential-should-not-persist");
    let artifact = evidence.json("metadata.json", &metadata).unwrap();
    assert!(artifact.redacted);
    let content = Evidence::read(data.path(), &artifact).unwrap();
    assert!(!content.contains("credential-should-not-persist"));
    assert!(content.contains("[REDACTED]"));
    assert!(evidence.json("metadata.json", &metadata).is_err());
    fs::write(data.path().join(&artifact.relative_path), "changed").unwrap();
    assert!(Evidence::read(data.path(), &artifact).is_err());
    assert!(evidence.write("../outside", "bad").is_err());
}
