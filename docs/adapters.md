# First-release adapters

## Deterministic mock

```toml
schema_version = 1
id = "example"
[agent]
kind = "mock"
delay_ms = 0
exit_code = 0
[agent.edits]
"answer.txt" = "verified\n"
```

The mock writes configured files and can simulate delay/nonzero exit. It exercises scheduling, evidence and grading. It supplies monotonic duration but no model tokens, provider cost or meaningful agent performance score.

## Generic executable

```toml
schema_version = 1
id = "my-agent"
[agent]
kind = "executable"
prompt_transport = "stdin"
command = { program = "/absolute/path/to/agent", args = ["--noninteractive"] }
version_command = { program = "/absolute/path/to/agent", args = ["--version"] }
```

The default transport writes the prompt to stdin. argument appends one literal prompt argument to the configured argument array. Configure a required -- separator yourself when the target needs it. There is no implicit shell. An explicitly selected shell is trusted code under the same execution policy. A version command is optional; absence is recorded as a discovery limitation. Version probes are bounded. Exit zero means execution completed, not that the coding task passed. Tokens and cost remain unavailable because there is no universal executable-agent schema.

Failed version probes retain their process record in trial.execution, with discovery.json, discovery-stdout.log and discovery-stderr.log evidence. The manifest identifies the phase as agent_discovery. Task execution and grading do not start after failed discovery. Preflight validation errors have no process record.

A version-probe timeout returns exit 4. Spawn or cleanup failures return 3. A nonzero exit, signal termination or output limit returns 5. Cancellation returns 130. An unavailable configured host agent or a successful probe without version text remains configuration error 2. These failures remain invalid statistical observations, and task metrics remain unavailable.

## Pi

The installed Pi 1.6.1 interface and a credentialed file-edit smoke were verified; see verification.md. First-release framing is deliberately tied to session version 3 and the observed terminal event contract. A future incompatible interface fails rather than silently treating unknown events as success.

Retained Pi stdout/stderr contain omission notices instead of output payloads. This applies to successful, failed, truncated, timed-out and output-limited task runs, and to failed discovery probes. Ordinary streaming deltas can split credentials across events, so exact-value redaction alone cannot protect these logs. Bounded raw protocol data stays private during parsing. Execution records, validated usage measurements, observed tool counts and settlement checks remain available. The same policy applies when the Pi profile forwards no environment values, because another profile may identify a credential.

```toml
schema_version = 1
id = "pi-example"
environment = ["METRIXA_PI_API_KEY"]
[agent]
kind = "pi"
executable = "pi"
provider = "YOUR_PROVIDER"
model = "YOUR_MODEL"
thinking = "off"
tools = ["read", "write", "edit", "bash"]
[agent.endpoint]
base_url = "https://YOUR_COMPATIBLE_ENDPOINT/v1"
api = "openai-completions"
api_key_env = "METRIXA_PI_API_KEY"
context_window = 128000
max_output_tokens = 1024
```

Replace the explicit provider/model/endpoint with values verified for your account. This is a configuration example, not a bundled working credential or claim about a named service. Supply the key through the allowlisted environment variable. Without endpoint, Pi's built-in provider configuration must understand the explicitly allowlisted provider environment variable. No ambient auth file is copied.

The Pi adapter writes .pi/agent/settings.json under the runner's fresh HOME with enableInstallTelemetry set to false. It adds .pi/agent/models.json when an endpoint is configured. Pi uses these default locations without a state-directory environment override. --no-approve ignores project-local settings.

The adapter clears PI_CODING_AGENT_DIR, PI_CODING_AGENT_SESSION_DIR and PI_PACKAGE_DIR before starting Pi. Package metadata can change Pi's configuration directory and the names of its state variables. Both version discovery and task execution use this launcher. Image defaults therefore cannot redirect Pi's state and session directories outside fresh HOME.

The adapter launches Pi through /usr/bin/env with PI_TELEMETRY=0. This explicit override prevents image environment defaults from enabling telemetry. Pi host installations and container images must provide /usr/bin/env with -u support. Pi-specific flags and state files belong to the adapter. Generic executables and graders receive no engine-injected Pi environment settings.

Pi runs print-mode LF JSONL with fresh state, no session persistence, and ambient extensions, skills, MCP, themes, context files and prompt templates disabled. Only explicit skills/context/system prompt are added. --offline disables startup network work, not provider requests. Parsing requires a supported session header, successful final assistant message and nonaborted agent_settled event. Authoritative message_end usage is counted once; streamed/cumulative usage is ignored. All-zero usage is treated as unreported. Cost is unavailable because verified pricing provenance is not implemented. Tools are observed execution-start counts, not a cost proxy. A provider-reported usage field is not independently verified billing.

Custom endpoint APIs are openai-completions, openai-responses, anthropic-messages and google-generative-ai. Output tokens are bounded at 8192; this is an output setting, not a provider dollar budget. A run may make multiple calls within its timeout. Host tools and Docker images must contain their runtime dependencies. Dedicated adapters for other agents, ACP transports and automatic MCP provisioning are not implemented.
