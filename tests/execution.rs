use metrixa::{
    domain::*,
    runner::{Cancellation, ProcessRequest, Runner},
    security::{Redactor, write_workspace_file},
    workspace::{self, Workspace},
};
use std::{collections::BTreeMap, fs, path::Path, time::Duration};
use tempfile::TempDir;

fn request(cwd: &Path, program: &str, args: &[&str]) -> ProcessRequest {
    ProcessRequest {
        command: CommandSpec {
            program: program.into(),
            args: args.iter().map(|s| s.to_string()).collect(),
        },
        cwd: cwd.into(),
        environment: BTreeMap::new(),
        stdin: None,
        timeout: Duration::from_secs(5),
        output_limit_bytes: 4096,
        policy: ExecutionPolicy::Host { trusted: true },
    }
}

#[tokio::test]
async fn arguments_stdin_environment_and_secret_boundaries() {
    let temp = TempDir::new().unwrap();
    let runner = Runner::new(2).unwrap();
    let cancel = Cancellation::default();
    let mut value = request(temp.path(), "/bin/cat", &[]);
    value.stdin = Some(b"literal; touch must-not-exist".to_vec());
    let output = runner.run(value, &cancel).await.unwrap();
    assert_eq!(output.record.status, ExecutionStatus::Exited);
    assert_eq!(output.record.exit_code, Some(0));
    assert_eq!(output.stdout, "literal; touch must-not-exist");
    assert!(!temp.path().join("must-not-exist").exists());
    let secret = "metrixa-private-value";
    let mut value = request(
        temp.path(),
        "/bin/sh",
        &[
            "-c",
            "set -eu; printf '%s' \"$METRIXA_SECRET\"; printf '%s' \"$METRIXA_SECRET\" >&2; test \"$HOME\" != /root; test -z \"${PI_CODING_AGENT_DIR+x}\"; test -z \"${PI_OFFLINE+x}\"; test -z \"${PI_TELEMETRY+x}\"",
        ],
    );
    value
        .environment
        .insert("METRIXA_SECRET".into(), secret.into());
    let output = runner.run(value, &cancel).await.unwrap();
    assert_eq!(output.record.exit_code, Some(0));
    assert_eq!(output.stdout, "[REDACTED]");
    assert_eq!(output.stderr, "[REDACTED]");
    assert!(
        !serde_json::to_string(&output.record)
            .unwrap()
            .contains(secret)
    );
    let redactor = Redactor::new([secret.into()]);
    assert!(
        !redactor
            .output(b"before-metrixa-pri", true, 4096)
            .contains("metrixa-pri")
    );
    for name in ["HOME", "PI_CODING_AGENT_DIR", "PI_OFFLINE", "PI_TELEMETRY"] {
        let mut value = request(temp.path(), "/bin/true", &[]);
        value.environment.insert(name.into(), "forbidden".into());
        assert!(runner.run(value, &cancel).await.is_err());
    }
    let mut value = request(temp.path(), "/bin/true", &[]);
    value.policy = ExecutionPolicy::Host { trusted: false };
    assert!(runner.run(value, &cancel).await.is_err());
}

#[tokio::test]
async fn output_bounds_spawn_errors_and_closed_pipes() {
    let temp = TempDir::new().unwrap();
    let runner = Runner::new(1).unwrap();
    let cancel = Cancellation::default();
    let output = runner
        .run(
            request(temp.path(), "/metrixa/no-such-executable", &[]),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(output.record.status, ExecutionStatus::SpawnFailed);
    let mut value = request(
        temp.path(),
        "/bin/sh",
        &[
            "-c",
            "while :; do printf xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; done",
        ],
    );
    value.output_limit_bytes = 1024;
    let output = runner.run(value, &cancel).await.unwrap();
    assert_eq!(output.record.status, ExecutionStatus::OutputLimit);
    assert!(output.stdout.len() <= 1024);
    let output = runner
        .run(
            request(
                temp.path(),
                "/bin/sh",
                &["-c", "exec 1>&- 2>&-; sleep 0.05"],
            ),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(output.record.status, ExecutionStatus::Exited);
    assert_eq!(output.record.exit_code, Some(0));
}

fn not_running(pid: &str) -> bool {
    match fs::read_to_string(format!("/proc/{}/status", pid.trim())) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Ok(status) => status.lines().any(|s| {
            s.starts_with("State:") && (s.contains("Z (zombie)") || s.contains("X (dead)"))
        }),
        _ => false,
    }
}

async fn assert_not_running(pid: &str) {
    assert!(pid.trim().parse::<u32>().expect("descendant PID") > 0);
    let stopped = tokio::time::timeout(Duration::from_secs(2), async {
        while !not_running(pid) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    assert!(stopped.is_ok(), "descendant remains active: {pid}");
}

#[tokio::test]
async fn timeout_and_cancellation_stop_descendants_and_queued_work() {
    let temp = TempDir::new().unwrap();
    let runner = Runner::new(1).unwrap();
    let mut value = request(temp.path(), "/bin/sh", &["-c", "sleep 30 & echo $!; wait"]);
    value.timeout = Duration::from_millis(100);
    let output = runner.run(value, &Cancellation::default()).await.unwrap();
    assert_eq!(output.record.status, ExecutionStatus::TimedOut);
    assert_not_running(output.stdout.trim()).await;
    let cancellation = Cancellation::default();
    let child_cancel = cancellation.clone();
    let child_runner = runner.clone();
    let cwd = temp.path().to_path_buf();
    let task = tokio::spawn(async move {
        child_runner
            .run(
                request(&cwd, "/bin/sh", &["-c", "sleep 30 & echo $!; wait"]),
                &child_cancel,
            )
            .await
            .unwrap()
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    cancellation.cancel();
    let output = task.await.unwrap();
    assert_eq!(output.record.status, ExecutionStatus::Cancelled);
    assert_not_running(output.stdout.trim()).await;
    let output = runner
        .run(
            request(temp.path(), "/bin/sh", &["-c", "touch must-not-run"]),
            &cancellation,
        )
        .await
        .unwrap();
    assert_eq!(output.record.status, ExecutionStatus::Cancelled);
    assert!(!temp.path().join("must-not-run").exists());
}

#[tokio::test]
async fn concurrency_is_bounded_at_process_launch() {
    let temp = TempDir::new().unwrap();
    let runner = Runner::new(2).unwrap();
    let mut tasks = tokio::task::JoinSet::new();
    let script = "import pathlib,sys,time; p=pathlib.Path(sys.argv[1]); f=p/(sys.argv[2]+'.active'); f.write_text(''); print(len(list(p.glob('*.active'))),flush=True); time.sleep(.12); f.unlink()";
    for index in 0..6 {
        let runner = runner.clone();
        let cwd = temp.path().to_path_buf();
        let script = script.to_string();
        tasks.spawn(async move {
            let index = index.to_string();
            let value = request(
                &cwd,
                "python3",
                &["-c", &script, cwd.to_str().unwrap(), &index],
            );
            runner.run(value, &Cancellation::default()).await.unwrap()
        });
    }
    let mut count = 0;
    while let Some(output) = tasks.join_next().await {
        let output = output.unwrap();
        assert_eq!(output.record.exit_code, Some(0), "{}", output.stderr);
        let active: usize = output.stdout.trim().parse().unwrap();
        assert!((1..=2).contains(&active));
        count += 1;
    }
    assert_eq!(count, 6);
}

fn git(path: &Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=Metrixa fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-C",
        ])
        .arg(path)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "Git fixture setup failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
async fn independent_baselines_engine_owned_git_and_cleanup() {
    let source = TempDir::new().unwrap();
    git(source.path(), &["init", "--quiet"]);
    fs::write(source.path().join("value.txt"), "before\n").unwrap();
    git(source.path(), &["add", "."]);
    git(source.path(), &["commit", "--quiet", "-m", "fixture"]);
    let data = TempDir::new().unwrap();
    let runner = Runner::new(2).unwrap();
    let cancel = Cancellation::default();
    let project = Project {
        schema_version: 1,
        name: "fixture".into(),
        repository: source.path().into(),
        reference: "HEAD".into(),
        data_dir: data.path().into(),
        execution: ExecutionPolicy::Host { trusted: true },
        timeout_secs: 5,
        output_limit_bytes: 4096,
        retain_workspaces: false,
    };
    let snapshot = workspace::snapshot(&runner, &project, &cancel)
        .await
        .unwrap();
    assert!(!snapshot.dirty);
    let first = Workspace::create(&runner, data.path(), &snapshot, &cancel)
        .await
        .unwrap();
    let second = Workspace::create(&runner, data.path(), &snapshot, &cancel)
        .await
        .unwrap();
    write_workspace_file(first.path(), "value.txt", b"after\n").unwrap();
    write_workspace_file(first.path(), "new.txt", b"new\n").unwrap();
    assert_eq!(
        fs::read_to_string(source.path().join("value.txt")).unwrap(),
        "before\n"
    );
    assert_eq!(
        fs::read_to_string(second.path().join("value.txt")).unwrap(),
        "before\n"
    );
    fs::write(
        first.path().join(".git/config"),
        "[core]\n repositoryformatversion=0\n bare=false\n[diff]\n external=/bin/false\n",
    )
    .unwrap();
    let patch = first
        .patch(&runner, &snapshot.commit, &Redactor::default(), &cancel)
        .await
        .unwrap();
    assert!(patch.contains("+after"));
    assert!(patch.contains("new.txt"));
    second.apply_patch(&runner, &patch, &cancel).await.unwrap();
    assert_eq!(
        fs::read_to_string(second.path().join("value.txt")).unwrap(),
        "after\n"
    );
    let escape = TempDir::new().unwrap();
    std::os::unix::fs::symlink(escape.path(), first.path().join("escape")).unwrap();
    assert!(write_workspace_file(first.path(), "escape/out", b"bad").is_err());
    let barrier = &std::sync::Barrier::new(8);
    let root = first.path();
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..8)
            .map(|worker| {
                scope.spawn(move || {
                    (0..64)
                        .map(|round| {
                            barrier.wait();
                            write_workspace_file(
                                root,
                                &format!("parallel/{round}/{worker}"),
                                b"parallel\n",
                            )
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for worker in workers {
            for result in worker.join().unwrap() {
                result.unwrap();
            }
        }
    });
    assert_eq!(
        fs::read(first.path().join("parallel/63/7")).unwrap(),
        b"parallel\n"
    );
    let first_path = first.path().to_owned();
    first.finish(false).unwrap();
    assert!(!first_path.exists());
    let kept = second.finish(true).unwrap().unwrap();
    assert!(kept.exists());
    fs::remove_dir_all(kept).unwrap();
    assert_eq!(
        fs::read_dir(data.path().join("controls")).unwrap().count(),
        0
    );
}
