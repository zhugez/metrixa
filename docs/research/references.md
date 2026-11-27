# Research references

Checked on 2026-11-26 with `agent-browser read`, except the explicitly identified installed files and executable probes. These are primary sources. Access dates describe observations, not guarantees about later interfaces. Project descriptions do not establish that their implementations satisfy every advertised property.

| ID | Primary source | Use |
| --- | --- | --- |
| R01 | https://www.swebench.com/SWE-bench/guides/evaluation/ | Repository patches, Docker tests, result-cache identity |
| R02 | https://github.com/scaleapi/SWE-bench_Pro-os | Longer repository tasks and versioned locked-protocol evaluation |
| R03 | https://github.com/laude-institute/harbor | Agent/environment separation, Terminal-Bench harness, local Docker and remote providers |
| R04 | https://livecodebench.github.io/ | Date-filtered problems, contamination and multiple coding scenarios |
| R05 | https://github.com/openai/human-eval | Functional correctness, execution warning, pass@k prerequisites |
| R06 | https://github.com/google-research/google-research/tree/master/mbpp | Small function tasks, supplied tests and dataset splits |
| R07 | https://github.com/THUDM/AgentBench | Multi-environment agents, task workers and container orchestration |
| R08 | https://inspect.aisi.org.uk/ | Dataset/solver/scorer separation, external agents, sandbox extensions |
| R09 | https://github.com/openai/evals | Evaluation registry, completion functions, custom evaluations |
| R10 | https://github.com/Swival/calibra | Local coding-agent configuration matrices, repeats, evidence and comparisons |
| R11 | https://github.com/earendil-works/pi/tree/main/packages/coding-agent | Pi upstream identity and integration modes |
| R12 | https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/json.md | Pi JSONL framing and events |
| R13 | https://code.claude.com/docs/en/headless | Claude Code print mode, settings discovery, result and permission behavior |
| R14 | https://developers.openai.com/codex/noninteractive/ | Codex exec mode, JSONL, usage and sandbox controls |
| R15 | https://opencode.ai/docs/cli/ | OpenCode noninteractive `run`, evolving client/server state |
| R16 | https://geminicli.com/docs/cli/headless/ | Gemini prompt mode, JSON and stream-JSON output |
| R17 | https://agentclientprotocol.com/protocol/overview | ACP initialization, sessions, updates, cancellation and permissions |
| R18 | https://modelcontextprotocol.io/docs/learn/architecture | MCP host/client/server responsibilities and versioned capabilities |
| R19 | https://github.com/1amageek/Invar | Exact-input verification evidence and limits of model-based claims |
| R20 | https://git-scm.com/docs/git-worktree | Linked worktrees share repository metadata |
| R21 | https://docs.docker.com/engine/containers/run/ | Process isolation, mounts, network and resource controls |
| R22 | https://docs.rs/tokio/latest/tokio/process/index.html | Async supervision, cancellation and reaping requirements |
| R23 | https://www.sqlite.org/pragma.html | Foreign keys, schema versions and lock timeout |
| R24 | https://docs.scipy.org/doc/scipy/reference/generated/scipy.stats.bootstrap.html | Paired resampling, bootstrap methods and degenerate samples |
| R25 | https://aider.chat/docs/benchmarks.html | Editing formats, test feedback and distinct first/second attempts |
| R26 | https://docs.rs/rusqlite/latest/rusqlite/ | Direct SQLite access and dependency surface |
| R27 | https://docs.rs/serde_yaml/latest/serde_yaml/ | Explicit unmaintained status |
| R28 | https://docs.rs/serde_yml/latest/serde_yml/ | Deprecated compatibility shim and migration advice |
| R29 | https://docs.rs/serde-saphyr/latest/serde_saphyr/ | Typed YAML and parser budget controls |

## Installed Pi evidence

The executable reports `1.6.1`. `pi --help` confirms `--mode json`, `--print`, `--no-session`, `--provider`, `--model`, `--thinking`, `--tools`, `--no-extensions`, `--no-mcp`, `--no-skills`, `--skill`, `--no-prompt-templates`, `--no-themes`, `--no-context-files`, `--no-approve`, and `--offline`.

The installed canonical event reference is `/home/dev/.local/lib/node_modules/@earendil-works/pi-coding-agent/docs/json.md`. It specifies strict LF-delimited JSON, authoritative `message_end.message`, cumulative message-level usage, and final `agent_settled`. Its examples are interface documentation, not captured live-model output.

The installed CLI documents `PI_CODING_AGENT_DIR`, `PI_OFFLINE`, and `PI_TELEMETRY`. An isolated run must control these explicitly. Presence of local authentication files is not proof of provider readiness. The checked built-in OpenAI Codex credential probe returned `credentials_not_configured`. Other configured provider names are not evidence of successful authentication.

## Retrieval limits

The Google grounding tool was unavailable because its credentials were absent. Browser retrieval supplied the primary sources above. Old Aider and Terminal-Bench installation URLs returned HTTP 404. Aider's documented benchmark page and Harbor's official Terminal-Bench description supplied the relevant material. Initial Calibra search results were ambiguous. GitHub repository search identified `Swival/calibra`, whose README was then inspected. No claims depend on the incorrect initial repository guess.

No dedicated follow-on agent executable was tested during this milestone. Verify its installed version, help and actual events before implementing its adapter. Research is not an integration certification.
