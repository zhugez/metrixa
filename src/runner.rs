use crate::{Error, Result, config::validate_command, domain::*, security::Redactor};
use nix::{
    errno::Errno,
    sys::signal::{Signal, killpg},
    unistd::{Pid, getgid, getuid},
};
use std::os::unix::process::CommandExt;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::{Semaphore, watch},
};

#[derive(Clone)]
pub struct Cancellation(watch::Sender<bool>);
impl Default for Cancellation {
    fn default() -> Self {
        Self(watch::channel(false).0)
    }
}
impl Cancellation {
    pub fn cancel(&self) {
        self.0.send_replace(true);
    }
    pub fn is_cancelled(&self) -> bool {
        *self.0.borrow()
    }
    pub async fn cancelled(&self) {
        let mut receiver = self.0.subscribe();
        loop {
            if *receiver.borrow_and_update() {
                return;
            }
            if receiver.changed().await.is_err() {
                return;
            }
        }
    }
}

pub struct ProcessRequest {
    pub command: CommandSpec,
    pub cwd: PathBuf,
    pub environment: BTreeMap<String, String>,
    pub stdin: Option<Vec<u8>>,
    pub timeout: Duration,
    pub output_limit_bytes: usize,
    pub policy: ExecutionPolicy,
}
pub struct ProcessOutput {
    pub(crate) protocol_stdout: Vec<u8>,
    pub record: ExecutionRecord,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Clone)]
pub struct Runner {
    slots: Arc<Semaphore>,
}
impl Runner {
    pub fn new(concurrency: usize) -> Result<Self> {
        if !(1..=64).contains(&concurrency) {
            return Err(Error::Configuration(
                "runner concurrency must be between 1 and 64".into(),
            ));
        }
        Ok(Self {
            slots: Arc::new(Semaphore::new(concurrency)),
        })
    }

    pub async fn run(
        &self,
        request: ProcessRequest,
        cancellation: &Cancellation,
    ) -> Result<ProcessOutput> {
        self.run_with_state(request, cancellation, &BTreeMap::new())
            .await
    }

    pub async fn run_with_state(
        &self,
        request: ProcessRequest,
        cancellation: &Cancellation,
        state_files: &BTreeMap<String, String>,
    ) -> Result<ProcessOutput> {
        validate_command(&request.command)?;
        crate::config::validate_environment_names(
            &request.environment.keys().cloned().collect::<Vec<_>>(),
        )?;
        request.policy.validate()?;
        if request.timeout.is_zero()
            || request.timeout > Duration::from_secs(86_400)
            || !(1..=16_777_216).contains(&request.output_limit_bytes)
        {
            return Err(Error::Configuration(
                "process timeout or output bound is invalid".into(),
            ));
        }
        if !cfg!(target_os = "linux") {
            return Err(Error::Configuration(
                "this release supports supervised execution on Linux only".into(),
            ));
        }
        let redactor = Redactor::new(request.environment.values().cloned());
        let mut record = ExecutionRecord {
            command: std::iter::once(&request.command.program)
                .chain(&request.command.args)
                .map(|s| redactor.text(s))
                .collect(),
            started_unix_ms: unix_ms(),
            duration_ms: 0,
            status: ExecutionStatus::Cancelled,
            exit_code: None,
            signal: None,
            diagnostic: None,
        };
        let _permit = tokio::select! { biased;
            _=cancellation.cancelled()=>return Ok(ProcessOutput {record,stdout:String::new(),stderr:String::new(),protocol_stdout:vec![]}),
            permit=self.slots.acquire()=>permit.map_err(|_|Error::Execution("runner closed".into()))?,
        };
        let state = tempfile::tempdir()?;
        std::fs::create_dir(state.path().join("tmp"))?;
        for (path, content) in state_files {
            crate::security::write_workspace_file(state.path(), path, content.as_bytes())?;
        }
        let mut container = None;
        let mut command = match &request.policy {
            ExecutionPolicy::Host { .. } => {
                let mut cmd = Command::new(&request.command.program);
                cmd.args(&request.command.args);
                cmd
            }
            ExecutionPolicy::Container {
                image,
                cpus,
                memory_mb,
                pids,
                network,
            } => {
                let docker = Docker::check().await?;
                let image_id = docker.image_id(image).await?;
                let cwd = request.cwd.canonicalize()?;
                if cwd.to_string_lossy().contains(',')
                    || state.path().to_string_lossy().contains(',')
                {
                    return Err(Error::Configuration(
                        "Docker bind source paths cannot contain commas".into(),
                    ));
                }
                let name = format!("metrixa-{}", uuid::Uuid::new_v4());
                let mut cmd = docker.command();
                cmd.args([
                    "create",
                    "--rm",
                    "--name",
                    &name,
                    "--init",
                    "--read-only",
                    "--cap-drop=ALL",
                    "--security-opt=no-new-privileges",
                ])
                .args([
                    "--user",
                    &format!("{}:{}", getuid().as_raw(), getgid().as_raw()),
                    "--cpus",
                    &cpus.to_string(),
                    "--memory",
                    &format!("{memory_mb}m"),
                    "--memory-swap",
                    &format!("{memory_mb}m"),
                    "--pids-limit",
                    &pids.to_string(),
                ])
                .args([
                    "--network",
                    if *network == NetworkPolicy::None {
                        "none"
                    } else {
                        "bridge"
                    },
                    "--tmpfs",
                    "/tmp:rw,nosuid,nodev,size=64m,mode=1777",
                ])
                .args([
                    "--mount",
                    &format!("type=bind,src={},dst=/workspace", cwd.display()),
                    "--mount",
                    &format!("type=bind,src={},dst=/home/metrixa", state.path().display()),
                    "--workdir",
                    "/workspace",
                    "--env",
                    "HOME=/home/metrixa",
                    "--env",
                    "TMPDIR=/tmp",
                    "--interactive",
                ]);
                for name in request.environment.keys() {
                    cmd.args(["--env", name]);
                }
                cmd.args(["--entrypoint", &request.command.program, &image_id])
                    .args(&request.command.args);
                cmd.env_clear()
                    .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                    .envs(&request.environment)
                    .stdin(Stdio::null())
                    .kill_on_drop(true);
                let created = tokio::time::timeout(Duration::from_secs(10), cmd.output()).await;
                let valid = matches!(created,Ok(Ok(ref output)) if output.status.success());
                if !valid {
                    docker.remove(&name).await?;
                    return Err(Error::Execution(
                        "Docker container creation failed or timed out".into(),
                    ));
                }
                if let Err(error) = docker.verify(&name, &request.policy).await {
                    docker.remove(&name).await?;
                    return Err(error);
                }
                let mut start = docker.command();
                start.args(["start", "--attach", "--interactive", &name]);
                container = Some((docker, name));
                start
            }
        };
        command
            .current_dir(&request.cwd)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", state.path())
            .env("TMPDIR", state.path().join("tmp"))
            .env("LANG", "C.UTF-8")
            .env("LC_ALL", "C.UTF-8")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("GIT_TERMINAL_PROMPT", "0")
            .envs(&request.environment)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command.as_std_mut().process_group(0);
        if cancellation.is_cancelled() {
            if let Some((docker, name)) = &container {
                docker.remove(name).await?;
            }
            return Ok(ProcessOutput {
                protocol_stdout: vec![],
                record,
                stdout: String::new(),
                stderr: String::new(),
            });
        }
        let started = Instant::now();
        record.started_unix_ms = unix_ms();
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                record.status = ExecutionStatus::SpawnFailed;
                record.diagnostic = Some(redactor.text(&error.to_string()));
                if let Some((docker, name)) = &container {
                    docker.remove(name).await?;
                }
                return Ok(ProcessOutput {
                    protocol_stdout: vec![],
                    record,
                    stdout: String::new(),
                    stderr: String::new(),
                });
            }
        };
        let pid = child
            .id()
            .ok_or_else(|| Error::Execution("spawned process has no PID".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| Error::Execution("stdout pipe is unavailable".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| Error::Execution("stderr pipe is unavailable".into()))?;
        let (overflow_tx, mut overflow_rx) = watch::channel(false);
        let mut out_task = tokio::spawn(drain(
            stdout,
            request.output_limit_bytes,
            overflow_tx.clone(),
        ));
        let mut err_task = tokio::spawn(drain(stderr, request.output_limit_bytes, overflow_tx));
        let input = request.stdin.unwrap_or_default();
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| Error::Execution("stdin pipe is unavailable".into()))?;
        let input_task = tokio::spawn(async move {
            let result = stdin.write_all(&input).await;
            drop(stdin);
            result
        });
        let mut waited = None;
        record.status = tokio::select! { biased;
            _=cancellation.cancelled()=>ExecutionStatus::Cancelled,
            _=tokio::time::sleep(request.timeout)=>ExecutionStatus::TimedOut,
            _=output_limit(&mut overflow_rx)=>ExecutionStatus::OutputLimit,
            status=child.wait()=>{waited=Some(status);ExecutionStatus::Exited},
        };
        match killpg(Pid::from_raw(pid as i32), Signal::SIGKILL) {
            Ok(()) | Err(Errno::ESRCH) => {}
            Err(error) => {
                record.status = ExecutionStatus::CleanupFailed;
                record.diagnostic = Some(format!("process-group cleanup failed: {error}"));
                let _ = child.start_kill();
            }
        }
        let status = if let Some(status) = waited {
            status
        } else {
            child.wait().await
        };
        if let Ok(status) = status {
            use std::os::unix::process::ExitStatusExt;
            record.exit_code = status.code();
            record.signal = status.signal();
        } else {
            record.status = ExecutionStatus::CleanupFailed;
            record.diagnostic = Some("failed to reap child process".into());
        }
        input_task.abort();
        let _ = input_task.await;
        if let Some((docker, name)) = container
            && let Err(error) = docker.remove(&name).await
        {
            record.status = ExecutionStatus::CleanupFailed;
            record.diagnostic = Some(redactor.text(&error.to_string()));
        }
        let stdout = finish_reader(&mut out_task).await;
        let stderr = finish_reader(&mut err_task).await;
        record.duration_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
        let (stdout, stderr) = match (stdout, stderr) {
            (Ok(out), Ok(err)) => (out, err),
            _ => {
                record.status = ExecutionStatus::CleanupFailed;
                record.diagnostic = Some("output pipes did not close or could not be read".into());
                (vec![], vec![])
            }
        };
        let overflowed = *overflow_rx.borrow();
        if overflowed && record.status == ExecutionStatus::Exited {
            record.status = ExecutionStatus::OutputLimit;
        }
        Ok(ProcessOutput {
            record,
            stdout: redactor.output(&stdout, overflowed, request.output_limit_bytes),
            stderr: redactor.output(&stderr, overflowed, request.output_limit_bytes),
            protocol_stdout: stdout,
        })
    }
}

#[cfg(test)]
mod protocol_tests {
    use super::*;
    #[tokio::test]
    async fn protocol_parsing_precedes_redaction_without_exposing_raw_output() {
        let root = tempfile::tempdir().unwrap();
        let output = Runner::new(1)
            .unwrap()
            .run(
                ProcessRequest {
                    command: crate::domain::CommandSpec {
                        program: "printf".into(),
                        args: vec!["%s".into(), "{\"count\":42}".into()],
                    },
                    cwd: root.path().into(),
                    environment: BTreeMap::from([("AUTH_TOKEN".into(), "42".into())]),
                    stdin: None,
                    timeout: Duration::from_secs(1),
                    output_limit_bytes: 1024,
                    policy: ExecutionPolicy::Host { trusted: true },
                },
                &Cancellation::default(),
            )
            .await
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&output.protocol_stdout).unwrap()["count"],
            42
        );
        assert!(!output.stdout.contains("42"));
        assert!(output.stdout.contains("[REDACTED]"));
        let secret = "opaque-\"-value";
        let encoded = serde_json::to_string(secret).unwrap();
        assert_eq!(
            crate::security::Redactor::new([secret.into()]).text(&encoded),
            "\"[REDACTED]\""
        );
    }
}
async fn output_limit(receiver: &mut watch::Receiver<bool>) {
    loop {
        if *receiver.borrow_and_update() {
            return;
        }
        if receiver.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

async fn drain<R: AsyncRead + Unpin>(
    mut pipe: R,
    limit: usize,
    overflow: watch::Sender<bool>,
) -> std::io::Result<Vec<u8>> {
    let mut result = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        let count = pipe.read(&mut buffer).await?;
        if count == 0 {
            break;
        }
        let keep = count.min(limit.saturating_sub(result.len()));
        result.extend_from_slice(&buffer[..keep]);
        if keep < count {
            overflow.send_replace(true);
        }
    }
    Ok(result)
}
async fn finish_reader(
    task: &mut tokio::task::JoinHandle<std::io::Result<Vec<u8>>>,
) -> Result<Vec<u8>> {
    match tokio::time::timeout(Duration::from_secs(2), &mut *task).await {
        Ok(Ok(Ok(bytes))) => Ok(bytes),
        _ => {
            task.abort();
            Err(Error::Execution(
                "output reader failed or a descendant retained the pipe".into(),
            ))
        }
    }
}

#[derive(Clone)]
pub struct Docker {
    endpoint: String,
}
impl Docker {
    pub async fn check() -> Result<Self> {
        let endpoint =
            std::env::var("DOCKER_HOST").unwrap_or_else(|_| "unix:///var/run/docker.sock".into());
        if !endpoint.starts_with("unix:///") || endpoint.contains(['\0', '\n', '\r']) {
            return Err(Error::Configuration(
                "container execution requires a local Unix Docker socket".into(),
            ));
        }
        let value = Self { endpoint };
        let info = value.control(&["info", "--format", "{{json .}}"]).await?;
        let info: serde_json::Value = serde_json::from_str(&info)
            .map_err(|_| Error::Execution("Docker returned invalid runtime information".into()))?;
        if info["OSType"] != "linux"
            || [
                "MemoryLimit",
                "SwapLimit",
                "CpuCfsQuota",
                "CpuCfsPeriod",
                "PidsLimit",
            ]
            .iter()
            .any(|key| info[key] != true)
        {
            return Err(Error::Configuration(
                "Docker cannot enforce all required Linux resource limits".into(),
            ));
        }
        Ok(value)
    }
    fn command(&self) -> Command {
        let mut value = Command::new("docker");
        value.args(["--host", &self.endpoint]);
        value
    }
    pub async fn image_id(&self, image: &str) -> Result<String> {
        let result = self
            .control(&["image", "inspect", "--format", "{{.Id}}", "--", image])
            .await?;
        let result = result.trim();
        if !result.starts_with("sha256:")
            || result.len() != 71
            || !result[7..].bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err(Error::Execution(
                "Docker image identity is unavailable; images must already exist locally".into(),
            ));
        }
        Ok(result.into())
    }
    async fn verify(&self, name: &str, policy: &ExecutionPolicy) -> Result<()> {
        let inspected = self.control(&["inspect", name]).await?;
        let value: serde_json::Value = serde_json::from_str(&inspected)?;
        let item = &value[0];
        let host = &item["HostConfig"];
        let ExecutionPolicy::Container {
            cpus,
            memory_mb,
            pids,
            network,
            ..
        } = policy
        else {
            return Err(Error::Invariant(
                "container verification requires a container policy".into(),
            ));
        };
        let expected_network = if *network == NetworkPolicy::None {
            "none"
        } else {
            "bridge"
        };
        let mounts = item["Mounts"].as_array();
        if host["ReadonlyRootfs"] != true
            || host["Privileged"] != false
            || host["Memory"].as_u64() != Some(memory_mb * 1_048_576)
            || host["MemorySwap"].as_u64() != Some(memory_mb * 1_048_576)
            || host["PidsLimit"].as_u64() != Some(*pids as u64)
            || host["NetworkMode"] != expected_network
            || host["NanoCpus"]
                .as_f64()
                .is_none_or(|n| (n / 1e9 - cpus).abs() > 1e-6)
            || !host["CapDrop"]
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v == "ALL"))
            || !host["SecurityOpt"].as_array().is_some_and(|a| {
                a.iter().any(|v| {
                    v.as_str()
                        .is_some_and(|s| s.starts_with("no-new-privileges"))
                })
            })
            || !mounts.is_some_and(|m| {
                m.len() == 2
                    && ["/workspace", "/home/metrixa"].iter().all(|dest| {
                        m.iter()
                            .any(|v| v["Type"] == "bind" && v["Destination"] == *dest)
                    })
            })
        {
            return Err(Error::Execution(
                "Docker did not preserve the requested isolation policy".into(),
            ));
        }
        Ok(())
    }

    pub async fn version(&self) -> Result<String> {
        Ok(self
            .control(&["version", "--format", "{{.Server.Version}}"])
            .await?
            .trim()
            .into())
    }
    async fn remove(&self, name: &str) -> Result<()> {
        let mut command = self.command();
        command.args(["rm", "--force", name]);
        let output =
            tokio::time::timeout(Duration::from_secs(10), command.kill_on_drop(true).output())
                .await
                .map_err(|_| Error::Execution("Docker cleanup timed out".into()))??;
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !output.status.success() && !stderr.contains("No such container") {
            return Err(Error::Execution("Docker container cleanup failed".into()));
        }
        Ok(())
    }
    async fn control(&self, args: &[&str]) -> Result<String> {
        let mut command = self.command();
        command
            .args(args)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .stdin(Stdio::null())
            .kill_on_drop(true);
        let output = tokio::time::timeout(Duration::from_secs(10), command.output())
            .await
            .map_err(|_| Error::Execution("Docker control command timed out".into()))??;
        if !output.status.success() {
            return Err(Error::Execution(
                "Docker control command failed; verify the local daemon and preloaded image".into(),
            ));
        }
        if output.stdout.len() > 1_048_576 {
            return Err(Error::Execution(
                "Docker control output exceeds bound".into(),
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}
