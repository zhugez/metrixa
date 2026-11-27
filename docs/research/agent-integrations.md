# Agent integration research

Checked on 2026-11-26. Sources are listed in [references.md](references.md). Installed Pi behavior is distinguished from documentation-only observations.

## First-release boundary

An adapter declares supported capabilities, discovers and versions its executable, validates its profile, builds an argument vector, and interprets output. The runner owns environment isolation, working directories, output limits, timeout, cancellation and process cleanup. Evaluators own correctness. A successful agent exit is not a successful coding task.

No implicit shell interprets a command or prompt. The generic adapter passes a prompt through stdin or one argument at an explicitly selected position. No string interpolation expands executable paths or shell expressions. Explicitly configured shells are trusted user programs and receive the same policy as other commands.

Capabilities include file edits, structured events, token measurements, reported cost, tool events, seed control and cancellation. Represent unsupported requirements as validation failures. Represent unavailable optional observations with a reason. Do not infer equivalent semantics from similarly named capabilities in different agents.

## Pi: implemented release target

The installed `pi --version` reports `1.6.1`. Its help and installed JSON reference confirm the following interface [R11, R12]:

```text
/usr/bin/env -u PI_CODING_AGENT_DIR -u PI_CODING_AGENT_SESSION_DIR -u PI_PACKAGE_DIR -- PI_TELEMETRY=0 \
  pi --mode json --print --no-session --offline \
  --no-extensions --no-mcp --no-skills --no-prompt-templates \
  --no-themes --no-context-files --no-approve \
  --provider PROVIDER --model MODEL -- PROMPT
```

The adapter must pass only configured optional flags. `--offline` disables startup network activity and permits the model's required provider connection. Use a fresh `HOME`. Clear `PI_CODING_AGENT_DIR`, `PI_CODING_AGENT_SESSION_DIR` and `PI_PACKAGE_DIR` inside the adapter. This prevents image defaults from redirecting settings, models, authentication and sessions. Set `PI_TELEMETRY=0` and prepare `enableInstallTelemetry=false` in fresh settings.

Forward only explicitly allowed credential environment variables. Never copy the user's authentication store into retained artifacts or read it as automatic authorization. Explicit profile skills must refer to recorded workspace inputs and use `--skill`. A system prompt can use the documented `--system-prompt` flag.

Pi stdout is LF-framed JSONL with an initial session record. Strip an optional CR before LF. Do not split on Unicode line separators. Continuously drain both stdout and stderr. The final `message_end.message` is authoritative. Sum usage only for final assistant messages. Preserve provider identifiers, stop reasons, tool events, retries and terminal settlement where available. An assistant `error`/`aborted` stop reason or unsettled stream cannot become a task success merely because the process returned zero.

`message_update.usage` is cumulative for a response, so adding every update would overcount. `agent_end` is not final settlement because retries or queued work can follow. `agent_settled` closes the session-level invocation. Bound line/output size and reject malformed/truncated required events. Cost values can reflect local price tables, so the default is unavailable billing cost unless the source is explicitly established.

Observed release prerequisites: no live credentialed Pi task was run in this research milestone. A built-in OpenAI Codex readiness probe returned `credentials_not_configured`. Configured custom provider names alone do not prove readiness. Actual structured-event and credentialed smoke verification remains mandatory before claiming full Pi verification.

## Generic executable: implemented release target

Require a program and argument array. A separate optional version command is recorded and supervised. A missing version command means version information is unavailable, not a guessed version. The profile selects stdin or argument prompt transport. The runner supplies a fresh workspace and minimal environment.

Capture bounded logs and exit information. Treat token/cost/tool-event support as unavailable without a separate future documented protocol. The executable may edit workspace files. Task correctness comes from the configured evaluator. Distinguish a nonzero agent exit from a failing task test.

## Deterministic mock: implemented release target

Apply configured relative text-file edits to a disposable workspace. Permit configured delay and explicit agent failure for deterministic runner checks. Reject absolute paths, traversal, symlink escapes and control-file replacement. Record a mock version and deterministic provenance. Repeats test orchestration, persistence, comparisons and gates. They do not simulate provider variability or justify pass@k.

## Researched follow-on adapters

| Interface | Official observation | Required follow-on verification |
| --- | --- | --- |
| Claude Code [R13] | `claude -p` supports noninteractive invocation and structured output options. Ambient settings, hooks, MCP and memory affect execution. Print-mode failures can appear in stdout | Pin installed CLI behavior, choose settings/discovery controls, verify final result and usage fields, permission prompts, background work and shutdown |
| Codex CLI [R14] | `codex exec --json` emits JSONL events including turn completion usage. Exec permissions and project trust affect behavior. Documentation includes ephemeral runs | Verify installed flags, sandbox, required MCP failures, final turn failure, usage accounting and credential isolation |
| OpenCode [R15] | `opencode run` supports noninteractive prompts. Current documentation describes persistent client/server state and a standalone option | Inspect the installed version before selecting output flags. Isolate server/session state and verify process ownership. Do not assume older JSON event formats |
| Gemini CLI [R16] | `-p` selects headless mode. `--output-format` supports JSON and streamed event output with usage statistics | Verify installed output schemas, settings/extensions, approvals, exit categories, partial events and cancellation |
| Aider [R25] | Benchmarks exercise applicable edits, test feedback and multiple attempts | Inspect current scripting documentation and installed CLI before choosing any flags. Keep auto-commit and retry controls explicit |
| ACP [R17] | JSON-RPC initialization negotiates capabilities. Session creation, prompts, updates, permissions and cancellation are distinct methods | Implement a separate stateful adapter only when needed. Verify transport framing and protocol version. Permission callbacks need explicit policy |
| MCP [R18] | Hosts connect clients to context/tool servers through versioned capabilities | Record MCP configuration as part of an agent harness. It is not an agent execution protocol or a model provider. Do not add an unnecessary engine-level gateway |

Cross-agent comparisons must record configuration differences, tool access, prompt construction, memory state, retry budgets and provider behavior. A shared adapter API does not remove those differences.

## Behavioral verification tools

Invar's inspected repository [R19] distinguishes execution completion from verification verdicts and records unsupported model scope. A user-supplied command evaluator can invoke an installed tool and preserve its output. This is a composition point, not a shipped Invar adapter. Do not invent flags or claim that tests establish a formal proof.
