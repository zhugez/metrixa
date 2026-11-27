use crate::{
    Error, Result,
    domain::*,
    runner::{Cancellation, ProcessOutput, ProcessRequest, Runner},
    security::{forwarded_environment, write_workspace_file},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Discovery {
    pub version: Option<String>,
    pub capabilities: Vec<AgentCapability>,
    pub executable: Option<PathBuf>,
    pub limitations: Vec<String>,
}
pub struct AgentRun {
    pub execution: ExecutionRecord,
    pub stdout: String,
    pub stderr: String,
    pub metrics: Vec<Metric>,
    pub failure: Option<TrialOutcome>,
}
fn pi_command(executable: &str, mut args: Vec<String>) -> CommandSpec {
    args.splice(
        ..0,
        [
            "-u".into(),
            "PI_CODING_AGENT_DIR".into(),
            "-u".into(),
            "PI_CODING_AGENT_SESSION_DIR".into(),
            "-u".into(),
            "PI_PACKAGE_DIR".into(),
            "--".into(),
            "PI_TELEMETRY=0".into(),
            executable.into(),
        ],
    );
    CommandSpec {
        program: "/usr/bin/env".into(),
        args,
    }
}
fn request(
    project: &Project,
    cwd: &Path,
    command: CommandSpec,
    environment: BTreeMap<String, String>,
) -> ProcessRequest {
    ProcessRequest {
        command,
        cwd: cwd.into(),
        environment,
        stdin: None,
        timeout: Duration::from_secs(project.timeout_secs),
        output_limit_bytes: project.output_limit_bytes,
        policy: project.execution.clone(),
    }
}
fn executable(program: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let check = |path: PathBuf| {
        path.is_file()
            && std::fs::metadata(&path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    };
    if program.contains('/') {
        let path = PathBuf::from(program);
        return check(path.clone()).then_some(path);
    }
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|p| p.join(program))
        .find(|p| check(p.clone()))
}
pub fn prepare(profile: &AgentProfile, cwd: &Path) -> Result<()> {
    profile.validate()?;
    for (path, content) in &profile.context_files {
        write_workspace_file(cwd, path, content.as_bytes())?;
    }
    Ok(())
}
fn retained_logs(profile: &AgentProfile, stdout: String, stderr: String) -> (String, String) {
    if matches!(profile.agent, AgentConfig::Pi { .. }) && !profile.environment.is_empty() {
        let notice = "Pi output payloads omitted because this profile forwards environment values. Execution status remains in the execution record.\n".to_string();
        (notice.clone(), notice)
    } else {
        (stdout, stderr)
    }
}
pub async fn discover(
    runner: &Runner,
    project: &Project,
    profile: &AgentProfile,
    cwd: &Path,
    cancel: &Cancellation,
) -> Result<Discovery> {
    profile.validate()?;
    let environment = forwarded_environment(&profile.environment)?;
    let (program, version_command) = match &profile.agent {
        AgentConfig::Mock { .. } => {
            return Ok(Discovery {
                version: Some(format!("metrixa-mock/{}", env!("CARGO_PKG_VERSION"))),
                capabilities: profile.capabilities(),
                executable: None,
                limitations: vec!["deterministic mock; no model or independent sampling".into()],
            });
        }
        AgentConfig::Pi { executable, .. } => (
            executable,
            Some(pi_command(executable, vec!["--version".into()])),
        ),
        AgentConfig::Executable {
            command,
            version_command,
            ..
        } => (&command.program, version_command.clone()),
    };
    let path = match project.execution {
        ExecutionPolicy::Host { .. } => Some(executable(program).ok_or_else(|| {
            Error::Configuration(format!("agent executable is unavailable: {program}"))
        })?),
        ExecutionPolicy::Container { .. } => None,
    };
    let mut limitations = vec![];
    let version = if let Some(command) = version_command {
        let mut value = request(project, cwd, command, environment);
        value.timeout = Duration::from_secs(10);
        value.output_limit_bytes = 65_536;
        let output = runner.run(value, cancel).await?;
        let failure = execution_failure(&output.record);
        if failure.is_some() || output.stdout.trim().is_empty() {
            let diagnostic = output.record.diagnostic.clone().unwrap_or_else(|| {
                if failure.is_some() {
                    "agent version discovery failed".into()
                } else {
                    "agent version command returned no version".into()
                }
            });
            let (stdout, stderr) = retained_logs(profile, output.stdout, output.stderr);
            return Err(Error::Discovery {
                outcome: failure.unwrap_or(TrialOutcome::ConfigurationError),
                execution: Box::new(output.record),
                stdout,
                stderr,
                diagnostic,
            });
        }
        Some(output.stdout.trim().into())
    } else {
        limitations.push("agent version is unavailable; no version_command was configured".into());
        None
    };
    if path.is_none() {
        limitations.push("container executable discovery relies on the configured version command or task execution".into());
    }
    Ok(Discovery {
        version,
        capabilities: profile.capabilities(),
        executable: path,
        limitations,
    })
}

pub fn metric(
    name: &str,
    unit: &str,
    value: Option<f64>,
    source: &str,
    definition: &str,
    missing: &str,
) -> Metric {
    Metric {
        name: name.into(),
        unit: unit.into(),
        value,
        unavailable_reason: value.is_none().then(|| missing.into()),
        source: source.into(),
        definition: definition.into(),
    }
}
pub fn execution_failure(record: &ExecutionRecord) -> Option<TrialOutcome> {
    match record.status {
        ExecutionStatus::TimedOut => Some(TrialOutcome::TimedOut),
        ExecutionStatus::Cancelled => Some(TrialOutcome::Cancelled),
        ExecutionStatus::SpawnFailed | ExecutionStatus::CleanupFailed => {
            Some(TrialOutcome::InfrastructureError)
        }
        ExecutionStatus::OutputLimit => Some(TrialOutcome::AgentError),
        ExecutionStatus::Exited if record.exit_code != Some(0) => Some(TrialOutcome::AgentError),
        ExecutionStatus::Exited => None,
    }
}

pub fn parse_pi(stdout: &str) -> Result<Vec<Metric>> {
    if !stdout.ends_with('\n') {
        return Err(Error::Execution(
            "Pi output has an incomplete JSONL frame".into(),
        ));
    }
    let mut session = false;
    let mut settled = false;
    let mut final_reason = None;
    let mut totals = [Some(0u64); 5];
    let mut count = 0u64;
    let mut tools = 0u64;
    let mut fatal = false;
    let keys = ["input", "output", "cacheRead", "cacheWrite", "totalTokens"];
    for line in stdout.split_terminator('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let event: serde_json::Value = serde_json::from_str(line)
            .map_err(|_| Error::Execution("Pi emitted invalid JSONL".into()))?;
        let kind = event["type"]
            .as_str()
            .ok_or_else(|| Error::Execution("Pi event has no type".into()))?;
        match kind {
            "session" => {
                if session || event["version"] != 3 {
                    return Err(Error::Execution(
                        "unsupported or duplicate Pi session header".into(),
                    ));
                }
                session = true;
            }
            "agent_start" => settled = false,
            "tool_execution_start" => tools += 1,
            "error" => fatal = true,
            "message_end" if event["message"]["role"] == "assistant" => {
                let message = &event["message"];
                count += 1;
                final_reason = message["stopReason"].as_str().map(String::from);
                let no_reported_usage = keys
                    .iter()
                    .all(|key| message["usage"][key].as_u64() == Some(0));
                for (index, key) in keys.iter().enumerate() {
                    let reported = if no_reported_usage {
                        None
                    } else {
                        message["usage"][key].as_u64()
                    };
                    totals[index] = totals[index]
                        .zip(reported)
                        .and_then(|(a, b)| a.checked_add(b));
                }
            }
            "agent_settled" => {
                if event["aborted"] != false {
                    return Err(Error::Execution("Pi settled with an aborted run".into()));
                }
                settled = true;
            }
            _ => {}
        }
    }
    if !session
        || !settled
        || count == 0
        || fatal
        || !matches!(final_reason.as_deref(), Some("stop" | "length"))
    {
        return Err(Error::Execution(
            "Pi did not produce a successful final assistant message and terminal settlement"
                .into(),
        ));
    }
    let names = [
        "input_tokens",
        "output_tokens",
        "cache_read_tokens",
        "cache_write_tokens",
        "total_tokens",
    ];
    let mut metrics: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            metric(
                name,
                "tokens",
                totals[i].map(|n| n as f64),
                "pi.message_end.usage",
                "sum of authoritative final assistant message usage, counted once per message",
                "one or more final assistant messages lack valid provider usage",
            )
        })
        .collect();
    metrics.push(metric(
        "tool_calls",
        "calls",
        Some(tools as f64),
        "pi.tool_execution_start",
        "number of observed tool execution start events",
        "tool events unavailable",
    ));
    metrics.push(metric("cost","USD",None,"pi.pricing","verified monetary cost; Pi catalog estimates alone do not establish billing or price provenance","price provenance is not verified; zero catalog prices are not free execution"));
    Ok(metrics)
}

pub async fn run(
    runner: &Runner,
    project: &Project,
    profile: &AgentProfile,
    prompt: &str,
    cwd: &Path,
    cancel: &Cancellation,
) -> Result<AgentRun> {
    prepare(profile, cwd)?;
    let environment = forwarded_environment(&profile.environment)?;
    let started = Instant::now();
    let output = match &profile.agent {
        AgentConfig::Mock {
            edits,
            delay_ms,
            exit_code,
        } => {
            let status = tokio::select! {biased;_=cancel.cancelled()=>ExecutionStatus::Cancelled,_=tokio::time::sleep(Duration::from_secs(project.timeout_secs))=>ExecutionStatus::TimedOut,_=tokio::time::sleep(Duration::from_millis(*delay_ms))=>ExecutionStatus::Exited};
            if status == ExecutionStatus::Exited {
                for (path, content) in edits {
                    write_workspace_file(cwd, path, content.as_bytes())?;
                }
            }
            ProcessOutput {
                protocol_stdout: vec![],
                record: ExecutionRecord {
                    command: vec!["metrixa:mock".into()],
                    started_unix_ms: unix_ms(),
                    duration_ms: started.elapsed().as_millis() as u64,
                    status,
                    exit_code: (status == ExecutionStatus::Exited).then_some(*exit_code),
                    signal: None,
                    diagnostic: None,
                },
                stdout: String::new(),
                stderr: String::new(),
            }
        }
        AgentConfig::Executable {
            command,
            prompt_transport,
            ..
        } => {
            let mut command = command.clone();
            let mut stdin = None;
            match prompt_transport {
                PromptTransport::Stdin => stdin = Some(prompt.as_bytes().to_vec()),
                PromptTransport::Argument => command.args.push(prompt.into()),
            }
            let mut value = request(project, cwd, command, environment);
            value.stdin = stdin;
            runner.run(value, cancel).await?
        }
        AgentConfig::Pi {
            executable,
            provider,
            model,
            thinking,
            tools,
            endpoint,
        } => {
            let mut args: Vec<String> = [
                "--mode",
                "json",
                "--print",
                "--no-session",
                "--offline",
                "--no-extensions",
                "--no-mcp",
                "--no-skills",
                "--no-prompt-templates",
                "--no-themes",
                "--no-context-files",
                "--no-approve",
                "--provider",
                provider,
                "--model",
                model,
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            if let Some(thinking) = thinking {
                args.extend(["--thinking".into(), thinking.clone()]);
            }
            if !tools.is_empty() {
                args.extend(["--tools".into(), tools.join(",")]);
            }
            if let Some(system) = &profile.system_prompt {
                args.extend(["--system-prompt".into(), system.clone()]);
            }
            for skill in &profile.skills {
                args.extend(["--skill".into(), skill.clone()]);
            }
            args.extend(["--".into(), prompt.into()]);
            let mut state = BTreeMap::from([(
                ".pi/agent/settings.json".into(),
                r#"{"enableInstallTelemetry":false}"#.into(),
            )]);
            if let Some(endpoint) = endpoint {
                let config = serde_json::json!({"providers":{provider:{"baseUrl":endpoint.base_url,"api":endpoint.api,"apiKey":format!("${{{}}}",endpoint.api_key_env),"models":[{"id":model,"contextWindow":endpoint.context_window,"maxTokens":endpoint.max_output_tokens}]}}});
                state.insert(
                    ".pi/agent/models.json".into(),
                    serde_json::to_string(&config)?,
                );
            }
            runner
                .run_with_state(
                    request(project, cwd, pi_command(executable, args), environment),
                    cancel,
                    &state,
                )
                .await?
        }
    };
    let mut failure = execution_failure(&output.record);
    let mut execution = output.record;
    let mut metrics = if matches!(profile.agent, AgentConfig::Pi { .. }) && failure.is_none() {
        match std::str::from_utf8(&output.protocol_stdout)
            .map_err(|_| Error::Execution("Pi output is not UTF-8".into()))
            .and_then(parse_pi)
        {
            Ok(metrics) => metrics,
            Err(error) => {
                failure = Some(TrialOutcome::AgentError);
                execution.diagnostic = Some(error.to_string());
                vec![]
            }
        }
    } else {
        vec![]
    };
    if metrics.is_empty() {
        for name in [
            "input_tokens",
            "output_tokens",
            "cache_read_tokens",
            "cache_write_tokens",
            "total_tokens",
            "cost",
            "tool_calls",
        ] {
            metrics.push(metric(
                name,
                if name == "cost" {
                    "USD"
                } else if name == "tool_calls" {
                    "calls"
                } else {
                    "tokens"
                },
                None,
                "adapter",
                "no portable structured measurement is assumed",
                "adapter or failed execution did not provide a verified measurement",
            ));
        }
    }
    metrics.push(metric("agent_duration","ms",Some(execution.duration_ms as f64),"metrixa.monotonic","wall time of supervised agent execution including termination/drain cleanup; excludes workspace and container preparation","duration unavailable"));
    let (stdout, stderr) = retained_logs(profile, output.stdout, output.stderr);
    Ok(AgentRun {
        execution,
        stdout,
        stderr,
        metrics,
        failure,
    })
}
