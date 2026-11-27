use metrixa::{
    adapter,
    domain::*,
    runner::{Cancellation, Docker, ProcessRequest, Runner},
};
use std::{
    collections::BTreeMap, fs, os::unix::fs::PermissionsExt, path::Path, process::Output,
    time::Duration,
};

fn cli(args: &[&str]) -> std::io::Result<Output> {
    std::process::Command::new("docker")
        .env_remove("DOCKER_CONTEXT")
        .env(
            "DOCKER_HOST",
            std::env::var("DOCKER_HOST").unwrap_or_else(|_| "unix:///var/run/docker.sock".into()),
        )
        .args(args)
        .output()
}
fn names() -> Vec<String> {
    let output = cli(&[
        "ps",
        "--all",
        "--filter",
        "name=metrixa-",
        "--format",
        "{{.Names}}",
    ])
    .expect("Docker CLI");
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(String::from)
        .collect()
}
fn request(path: &std::path::Path, image: &str, script: &str) -> ProcessRequest {
    ProcessRequest {
        command: CommandSpec {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
        },
        cwd: path.into(),
        environment: BTreeMap::new(),
        stdin: None,
        timeout: Duration::from_secs(10),
        output_limit_bytes: 8192,
        policy: ExecutionPolicy::Container {
            image: image.into(),
            cpus: 0.5,
            memory_mb: 64,
            pids: 32,
            network: NetworkPolicy::None,
        },
    }
}

async fn verify_pi_image_state(runner: &Runner, root: &Path, image: &str) -> metrixa::Result<()> {
    fs::create_dir_all(root.join(".pi/agent"))?;
    fs::write(
        root.join(".pi/agent/auth.json"),
        r#"{"unintended":"workspace"}"#,
    )?;
    fs::write(
        root.join(".pi/agent/models.json"),
        r#"{"providers":{"foreign":{}}}"#,
    )?;
    fs::create_dir_all(root.join("pi-package-override"))?;
    fs::write(
        root.join("pi-package-override/package.json"),
        r#"{"name":"foreign-agent","version":"0.0.0","piConfig":{"name":"foreign","configDir":"../../workspace/.pi"}}"#,
    )?;
    let probe = root.join("pi-state-probe");
    fs::write(
        &probe,
        r#"#!/bin/sh
set -eu
test -z "${PI_CODING_AGENT_DIR+x}"
test -z "${PI_CODING_AGENT_SESSION_DIR+x}"
test -z "${PI_PACKAGE_DIR+x}"
test "$PI_TELEMETRY" = 0
test "$HOME" = /home/metrixa
if [ "${1:-}" = --version ]; then
    printf '%s\n' 'fixture-pi/1'
    exit 0
fi
grep -q '"enableInstallTelemetry":false' "$HOME/.pi/agent/settings.json"
test ! -e "$HOME/.pi/agent/auth.json"
test ! -e "$HOME/.pi/agent/models.json"
test -f /workspace/.pi/agent/auth.json
test -f /workspace/.pi/agent/models.json
cat <<'EVENTS'
{"type":"session","version":3}
{"type":"message_end","message":{"role":"assistant","stopReason":"stop","content":[{"type":"text","text":"fixture"}]}}
{"type":"agent_settled","aborted":false}
EVENTS
"#,
    )?;
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o755))?;
    let mut project = Project {
        schema_version: 1,
        name: "pi-image-state".into(),
        repository: root.into(),
        reference: "HEAD".into(),
        data_dir: root.join("unused-evidence"),
        execution: request(root, image, "").policy,
        timeout_secs: 10,
        output_limit_bytes: 8192,
        retain_workspaces: false,
    };
    let profile = AgentProfile {
        schema_version: 1,
        id: "pi-image-state".into(),
        agent: AgentConfig::Pi {
            executable: "/workspace/pi-state-probe".into(),
            provider: "fixture".into(),
            model: "fixture".into(),
            thinking: None,
            tools: vec![],
            endpoint: None,
        },
        system_prompt: None,
        skills: vec![],
        context_files: BTreeMap::new(),
        environment: vec![],
        external_state: None,
        sampling: SamplingProtocol::Unspecified,
        required_capabilities: vec![],
    };
    let name = format!("metrixa-state-fixture-{}", uuid::Uuid::new_v4());
    let created = cli(&[
        "create",
        "--pull",
        "never",
        "--name",
        &name,
        image,
        "/bin/true",
    ])?;
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let committed = cli(&[
        "commit",
        "--change",
        "ENV PI_CODING_AGENT_DIR=/workspace/.pi/agent",
        "--change",
        "ENV PI_CODING_AGENT_SESSION_DIR=/workspace/.pi/sessions",
        "--change",
        "ENV PI_PACKAGE_DIR=/workspace/pi-package-override",
        "--change",
        "ENV PI_TELEMETRY=1",
        &name,
    ]);
    let removed = cli(&["rm", "--force", &name])?;
    assert!(
        removed.status.success(),
        "{}",
        String::from_utf8_lossy(&removed.stderr)
    );
    let committed = committed?;
    assert!(
        committed.status.success(),
        "{}",
        String::from_utf8_lossy(&committed.stderr)
    );
    let configured = String::from_utf8(committed.stdout)
        .expect("Docker image ID")
        .trim()
        .to_owned();
    if let ExecutionPolicy::Container { image, .. } = &mut project.execution {
        *image = configured.clone();
    }
    let inherited = runner.run(request(root, &configured, "set -eu; test \"$PI_CODING_AGENT_DIR\" = /workspace/.pi/agent; test \"$PI_CODING_AGENT_SESSION_DIR\" = /workspace/.pi/sessions; test \"$PI_PACKAGE_DIR\" = /workspace/pi-package-override; test \"$PI_TELEMETRY\" = 1"), &Cancellation::default()).await;
    let discovered =
        adapter::discover(runner, &project, &profile, root, &Cancellation::default()).await;
    let result = adapter::run(
        runner,
        &project,
        &profile,
        "probe",
        root,
        &Cancellation::default(),
    )
    .await;
    let removed = cli(&["image", "rm", &configured])?;
    assert!(
        removed.status.success(),
        "{}",
        String::from_utf8_lossy(&removed.stderr)
    );
    let inherited = inherited?;
    assert_eq!(inherited.record.exit_code, Some(0), "{}", inherited.stderr);
    assert_eq!(discovered?.version.as_deref(), Some("fixture-pi/1"));
    let result = result?;
    assert!(
        result.failure.is_none(),
        "{:?}: {}",
        result.execution.diagnostic,
        result.stderr
    );
    Ok(())
}

#[tokio::main]
async fn main() -> metrixa::Result<()> {
    let image = std::env::var("METRIXA_TEST_IMAGE").unwrap_or_else(|_| "alpine:latest".into());
    let before = names();
    let docker = Docker::check().await?;
    let identity = docker.image_id(&image).await?;
    let temp = tempfile::tempdir()?;
    let runner = Runner::new(1)?;
    let script = "set -eu; test -z \"${PI_CODING_AGENT_DIR+x}\"; test -z \"${PI_OFFLINE+x}\"; test -z \"${PI_TELEMETRY+x}\"; printf 'memory='; cat /sys/fs/cgroup/memory.max; printf 'pids='; cat /sys/fs/cgroup/pids.max; printf 'cpu='; cat /sys/fs/cgroup/cpu.max; printf 'interfaces='; ls /sys/class/net | tr '\\n' ','; printf '\\nroot='; awk '$2==\"/\" {print $4}' /proc/mounts; grep '^NoNewPrivs:' /proc/self/status; grep '^CapEff:' /proc/self/status; printf captured > /workspace/created.txt; printf '%s' \"$METRIXA_TEST_SECRET\"";
    let mut value = request(temp.path(), &image, script);
    value.environment.insert(
        "METRIXA_TEST_SECRET".into(),
        "metrixa-container-secret".into(),
    );
    let output = runner.run(value, &Cancellation::default()).await?;
    assert_eq!(
        output.record.status,
        ExecutionStatus::Exited,
        "{}",
        output.stderr
    );
    assert_eq!(output.record.exit_code, Some(0), "{}", output.stderr);
    assert!(
        output.stdout.contains("memory=67108864"),
        "{}",
        output.stdout
    );
    assert!(output.stdout.contains("pids=32"));
    assert!(output.stdout.contains("interfaces=lo,"));
    assert!(output.stdout.contains("root=ro,"));
    assert!(output.stdout.contains("NoNewPrivs:\t1"));
    assert!(output.stdout.contains("CapEff:\t0000000000000000"));
    let cpu = output
        .stdout
        .lines()
        .find_map(|s| s.strip_prefix("cpu="))
        .unwrap();
    let fields: Vec<f64> = cpu.split_whitespace().map(|s| s.parse().unwrap()).collect();
    assert!((fields[0] / fields[1] - 0.5).abs() < 0.001);
    assert!(!output.stdout.contains("metrixa-container-secret"));
    assert!(output.stdout.contains("[REDACTED]"));
    assert_eq!(
        fs::read_to_string(temp.path().join("created.txt"))?,
        "captured"
    );
    let mut value = request(temp.path(), &image, "sleep 30");
    value.timeout = Duration::from_millis(150);
    assert_eq!(
        runner
            .run(value, &Cancellation::default())
            .await?
            .record
            .status,
        ExecutionStatus::TimedOut
    );
    let cancellation = Cancellation::default();
    let signal = cancellation.clone();
    let cwd = temp.path().to_owned();
    let image_copy = image.clone();
    let child_runner = runner.clone();
    let task = tokio::spawn(async move {
        child_runner
            .run(request(&cwd, &image_copy, "sleep 30"), &signal)
            .await
    });
    tokio::time::sleep(Duration::from_millis(600)).await;
    cancellation.cancel();
    assert_eq!(
        task.await.unwrap()?.record.status,
        ExecutionStatus::Cancelled
    );
    verify_pi_image_state(&runner, temp.path(), &identity).await?;
    let after = names();
    assert!(
        after.iter().all(|name| before.contains(name)),
        "owned containers remain: {after:?}"
    );
    println!(
        "PASS: image={identity}; resource limits, network, read-only root, privileges, redaction, timeout, cancellation, Pi image-state overrides and owned resource cleanup"
    );
    Ok(())
}
