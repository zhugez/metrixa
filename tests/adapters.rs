use metrixa::{
    adapter,
    domain::*,
    runner::{Cancellation, Runner},
};
use std::{collections::BTreeMap, fs, time::Duration};
fn project(root: &std::path::Path) -> Project {
    Project {
        schema_version: 1,
        name: "fixture".into(),
        repository: root.into(),
        reference: "HEAD".into(),
        data_dir: root.join("evidence"),
        execution: ExecutionPolicy::Host { trusted: true },
        timeout_secs: 2,
        output_limit_bytes: 65_536,
        retain_workspaces: false,
    }
}
fn profile(agent: AgentConfig) -> AgentProfile {
    AgentProfile {
        schema_version: 1,
        id: "fixture".into(),
        agent,
        system_prompt: None,
        skills: vec![],
        context_files: BTreeMap::new(),
        environment: vec![],
        external_state: None,
        sampling: SamplingProtocol::Unspecified,
        required_capabilities: vec![],
    }
}
fn pi_events() -> String {
    let message = serde_json::json!({"type":"message_end","message":{"role":"assistant","stopReason":"stop","content":[{"type":"text","text":"Unicode\u{2028}inside a JSON string"}],"usage":{"input":13,"output":7,"cacheRead":0,"cacheWrite":0,"totalTokens":20,"cost":{"total":0}}}});
    [
        serde_json::json!({"type":"session","version":3}),
        serde_json::json!({"type":"agent_start"}),
        serde_json::json!({"type":"message_update","usage":{"totalTokens":99999}}),
        message.clone(),
        serde_json::json!({"type":"tool_execution_start"}),
        message,
        serde_json::json!({"type":"agent_end","willRetry":false}),
        serde_json::json!({"type":"agent_settled","aborted":false}),
    ]
    .iter()
    .map(|v| format!("{}\n", serde_json::to_string(v).unwrap()))
    .collect()
}
#[test]
fn pi_final_messages_are_counted_once_and_settlement_is_required() {
    let events = pi_events();
    let metrics = adapter::parse_pi(&events).unwrap();
    assert_eq!(
        metrics
            .iter()
            .find(|m| m.name == "total_tokens")
            .unwrap()
            .value,
        Some(40.0)
    );
    assert_eq!(
        metrics
            .iter()
            .find(|m| m.name == "tool_calls")
            .unwrap()
            .value,
        Some(1.0)
    );
    assert!(
        metrics
            .iter()
            .find(|m| m.name == "cost")
            .unwrap()
            .value
            .is_none()
    );
    for metric in metrics {
        metric.validate().unwrap();
    }
    assert!(adapter::parse_pi(events.trim_end()).is_err());
    assert!(adapter::parse_pi(&events.replace("\"aborted\":false", "\"aborted\":true")).is_err());
    assert!(
        adapter::parse_pi(&events.replace("\"stopReason\":\"stop\"", "\"stopReason\":\"error\""))
            .is_err()
    );
    assert!(
        adapter::parse_pi(
            &events
                .lines()
                .filter(|s| !s.contains("agent_settled"))
                .map(|s| format!("{s}\n"))
                .collect::<String>()
        )
        .is_err()
    );
    assert!(adapter::parse_pi("not json\n").is_err());
    let missing = events.replace("\"totalTokens\":20", "\"other\":20");
    assert!(
        adapter::parse_pi(&missing)
            .unwrap()
            .iter()
            .find(|m| m.name == "total_tokens")
            .unwrap()
            .value
            .is_none()
    );
}
#[tokio::test]
async fn common_mock_and_executable_boundary_and_cancellation() {
    let temp = tempfile::tempdir().unwrap();
    let project = project(temp.path());
    let runner = Runner::new(1).unwrap();
    let cancel = Cancellation::default();
    let mut edits = BTreeMap::new();
    edits.insert("answer.txt".into(), "correct\n".into());
    let mock = profile(AgentConfig::Mock {
        edits,
        delay_ms: 0,
        exit_code: 0,
    });
    let discovery = adapter::discover(&runner, &project, &mock, temp.path(), &cancel)
        .await
        .unwrap();
    assert!(discovery.version.is_some());
    let result = adapter::run(&runner, &project, &mock, "task", temp.path(), &cancel)
        .await
        .unwrap();
    assert!(result.failure.is_none());
    assert_eq!(
        fs::read_to_string(temp.path().join("answer.txt")).unwrap(),
        "correct\n"
    );
    let mut cleanup = result.execution.clone();
    cleanup.status = ExecutionStatus::CleanupFailed;
    assert_eq!(
        adapter::execution_failure(&cleanup),
        Some(TrialOutcome::InfrastructureError)
    );
    assert!(
        result
            .metrics
            .iter()
            .find(|m| m.name == "total_tokens")
            .unwrap()
            .value
            .is_none()
    );
    let generic = profile(AgentConfig::Executable {
        command: CommandSpec {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), "cat > answer.txt".into()],
        },
        version_command: Some(CommandSpec {
            program: "/bin/printf".into(),
            args: vec!["fixture-v1\n".into()],
        }),
        prompt_transport: PromptTransport::Stdin,
    });
    assert_eq!(
        adapter::discover(&runner, &project, &generic, temp.path(), &cancel)
            .await
            .unwrap()
            .version
            .as_deref(),
        Some("fixture-v1")
    );
    let result = adapter::run(
        &runner,
        &project,
        &generic,
        "literal; no shell interpolation",
        temp.path(),
        &cancel,
    )
    .await
    .unwrap();
    assert!(result.failure.is_none());
    assert_eq!(
        fs::read_to_string(temp.path().join("answer.txt")).unwrap(),
        "literal; no shell interpolation"
    );
    let missing = profile(AgentConfig::Executable {
        command: CommandSpec {
            program: "/missing/metrixa-agent".into(),
            args: vec![],
        },
        version_command: None,
        prompt_transport: PromptTransport::Stdin,
    });
    assert!(
        adapter::discover(&runner, &project, &missing, temp.path(), &cancel)
            .await
            .is_err()
    );
    let fake_pi = temp.path().join("fixture-pi");
    fs::write(
        &fake_pi,
        "#!/usr/bin/env python3\nimport sys\nsys.stdout.buffer.write(bytes([255]))\n",
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&fake_pi, fs::Permissions::from_mode(0o755)).unwrap();
    let pi = profile(AgentConfig::Pi {
        executable: fake_pi.to_string_lossy().into_owned(),
        provider: "fixture".into(),
        model: "fixture".into(),
        thinking: None,
        tools: vec![],
        endpoint: None,
    });
    let result = adapter::run(&runner, &project, &pi, "task", temp.path(), &cancel)
        .await
        .unwrap();
    assert_eq!(result.failure, Some(TrialOutcome::AgentError));
    assert!(result.execution.diagnostic.unwrap().contains("not UTF-8"));
    fs::write(
        &fake_pi,
        format!(
            r#"#!/usr/bin/env python3
import json, os, sys
from pathlib import Path
assert '--offline' in sys.argv and '--no-approve' in sys.argv
assert dict((name, value) for name, value in os.environ.items() if name.startswith('PI_')) == dict(PI_TELEMETRY='0')
assert not (Path.home() / '.pi/agent/auth.json').exists()
assert json.loads((Path.home() / '.pi/agent/settings.json').read_text())['enableInstallTelemetry'] is False
sys.stdout.write({events})
"#,
            events = serde_json::to_string(&pi_events()).unwrap()
        ),
    )
    .unwrap();
    let result = adapter::run(&runner, &project, &pi, "task", temp.path(), &cancel)
        .await
        .unwrap();
    assert!(
        result.failure.is_none(),
        "{:?}",
        result.execution.diagnostic
    );
    assert_eq!(
        result
            .metrics
            .iter()
            .find(|metric| metric.name == "total_tokens")
            .unwrap()
            .value,
        Some(40.0)
    );
    let slow = profile(AgentConfig::Mock {
        edits: BTreeMap::new(),
        delay_ms: 1500,
        exit_code: 0,
    });
    let signal = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(10)).await;
        signal.cancel();
    });
    assert_eq!(
        adapter::run(&runner, &project, &slow, "", temp.path(), &cancel)
            .await
            .unwrap()
            .failure,
        Some(TrialOutcome::Cancelled)
    );
}
#[tokio::test]
async fn installed_pi_discovery_state_and_telemetry_controls() {
    if std::env::var_os("METRIXA_VERIFY_INSTALLED_PI").is_none() {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let project = project(temp.path());
    let mut pi = profile(AgentConfig::Pi {
        executable: "pi".into(),
        provider: "openai".into(),
        model: "unused-discovery-only".into(),
        thinking: None,
        tools: vec![],
        endpoint: None,
    });
    let discovery = adapter::discover(
        &Runner::new(1).unwrap(),
        &project,
        &pi,
        temp.path(),
        &Cancellation::default(),
    )
    .await
    .unwrap();
    assert!(discovery.version.unwrap().contains("1.6.1"));
    let executable = discovery.executable.unwrap().canonicalize().unwrap();
    let dist = executable
        .ancestors()
        .find(|path| path.join("core/settings-manager.js").is_file())
        .expect("installed Pi settings modules are required for the telemetry check");
    fs::create_dir_all(temp.path().join(".pi/agent")).unwrap();
    fs::write(
        temp.path().join(".pi/agent/auth.json"),
        r#"{"unintended":"workspace"}"#,
    )
    .unwrap();
    fs::write(
        temp.path().join(".pi/agent/models.json"),
        r#"{"providers":{"foreign":{}}}"#,
    )
    .unwrap();
    fs::write(
        temp.path().join(".pi/settings.json"),
        r#"{"enableInstallTelemetry":true}"#,
    )
    .unwrap();
    fs::create_dir(temp.path().join("pi-package-override")).unwrap();
    fs::write(temp.path().join("pi-package-override/package.json"), r#"{"name":"foreign-agent","version":"0.0.0","piConfig":{"name":"foreign","configDir":"../../workspace/.pi"}}"#).unwrap();
    let probe = temp.path().join("pi-telemetry-probe");
    fs::write(&probe, format!(r#"#!/usr/bin/env node
(async () => {{
const assert = require('node:assert/strict');
const {{ join }} = require('node:path');
const {{ homedir }} = require('node:os');
const {{ existsSync, readFileSync, mkdirSync, copyFileSync }} = require('node:fs');
const {{ pathToFileURL }} = require('node:url');
const load = file => import(pathToFileURL(join({dist}, file)).href);
const {{ SettingsManager }} = await load('core/settings-manager.js');
const {{ getAgentDir, getSettingsPath, getModelsPath, getAuthPath, getSessionsDir }} = await load('config.js');
const {{ parseArgs }} = await load('cli/args.js');
const {{ isInstallTelemetryEnabled }} = await load('core/telemetry.js');
const {{ getClientIdentity }} = await load('core/client-identity.js');
assert.equal(process.env.PI_TELEMETRY, '0');
assert.equal(process.env.PI_CODING_AGENT_DIR, undefined);
assert.equal(process.env.PI_CODING_AGENT_SESSION_DIR, undefined);
assert.equal(process.env.PI_PACKAGE_DIR, undefined);
const agentDir = join(homedir(), '.pi', 'agent');
assert.equal(getAgentDir(), agentDir);
assert.equal(getSettingsPath(), join(agentDir, 'settings.json'));
assert.equal(getModelsPath(), join(agentDir, 'models.json'));
assert.equal(getAuthPath(), join(agentDir, 'auth.json'));
assert.equal(getSessionsDir(), join(agentDir, 'sessions'));
assert.equal(existsSync(getAuthPath()), false);
const endpoint = JSON.parse(readFileSync(getModelsPath(), 'utf8')).providers.openai;
assert.equal(endpoint.baseUrl, 'http://127.0.0.1:9');
assert.equal(endpoint.apiKey, '${{METRIXA_VERIFY_INSTALLED_PI}}');
assert.equal(endpoint.models[0].id, 'unused-discovery-only');
assert.equal(SettingsManager.inMemory().getEnableInstallTelemetry(), true);
assert.equal(isInstallTelemetryEnabled(SettingsManager.inMemory(), '1'), true);
const args = parseArgs(process.argv.slice(2));
assert.equal(args.projectTrustOverride, false);
const settings = SettingsManager.create(process.cwd(), getAgentDir(), {{ projectTrusted: args.projectTrustOverride }});
assert.equal(settings.getEnableInstallTelemetry(), false);
assert.equal(isInstallTelemetryEnabled(settings), false);
assert.equal(getClientIdentity(settings).attribution, null);
if (process.env.METRIXA_PI_PROBE_REPLAY !== '1') {{
    const replay = join(process.cwd(), 'replay-home', '.pi', 'agent');
    mkdirSync(replay, {{ recursive: true }});
    copyFileSync(getSettingsPath(), join(replay, 'settings.json'));
    copyFileSync(getModelsPath(), join(replay, 'models.json'));
}}
process.stdout.write({events});
}})().catch(error => {{ console.error(error); process.exitCode = 1; }});
"#, dist = serde_json::to_string(dist.to_str().unwrap()).unwrap(), events = serde_json::to_string(&pi_events()).unwrap())).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o755)).unwrap();
    if let AgentConfig::Pi {
        executable,
        endpoint,
        ..
    } = &mut pi.agent
    {
        *executable = probe.to_string_lossy().into_owned();
        *endpoint = Some(PiEndpoint {
            base_url: "http://127.0.0.1:9".into(),
            api: "openai-completions".into(),
            api_key_env: "METRIXA_VERIFY_INSTALLED_PI".into(),
            context_window: 4096,
            max_output_tokens: 128,
        });
    }
    pi.environment.push("METRIXA_VERIFY_INSTALLED_PI".into());
    let result = adapter::run(
        &Runner::new(1).unwrap(),
        &project,
        &pi,
        "probe",
        temp.path(),
        &Cancellation::default(),
    )
    .await
    .unwrap();
    assert!(
        result.failure.is_none(),
        "{:?}: {}",
        result.execution.diagnostic,
        result.stderr
    );
    let mut args = result.execution.command[1..].to_vec();
    *args
        .iter_mut()
        .find(|arg| arg.ends_with("/pi-telemetry-probe"))
        .unwrap() = probe.to_string_lossy().into_owned();
    let replay = std::process::Command::new(&result.execution.command[0])
        .args(args)
        .current_dir(temp.path())
        .env_clear()
        .env("PATH", std::env::var_os("PATH").expect("test process PATH"))
        .env("HOME", temp.path().join("replay-home"))
        .env("PI_CODING_AGENT_DIR", temp.path().join(".pi/agent"))
        .env(
            "PI_CODING_AGENT_SESSION_DIR",
            temp.path().join(".pi/sessions"),
        )
        .env("PI_PACKAGE_DIR", temp.path().join("pi-package-override"))
        .env("FOREIGN_CODING_AGENT_DIR", temp.path().join(".pi/agent"))
        .env("PI_TELEMETRY", "1")
        .env("METRIXA_PI_PROBE_REPLAY", "1")
        .output()
        .unwrap();
    assert!(
        replay.status.success(),
        "{}",
        String::from_utf8_lossy(&replay.stderr)
    );
}
