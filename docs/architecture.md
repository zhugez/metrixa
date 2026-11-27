# Architecture

Metrixa is a local evaluation engine. Measure. Compare. Improve.

The initial structure is one Rust library and CLI package. Modules separate domain/configuration, storage, workspace management, process execution, adapters, evaluation, experiment orchestration, comparison and reporting. Add a separate crate only when an independently consumed interface or dependency boundary requires it.

## Execution flow

1. Parse and validate versioned TOML/YAML. Resolve paths relative to their declaring file.
2. Discover adapters and resolve a Git commit. Freeze definitions and the environment in a new experiment record.
3. Plan task/profile/repetition trials with unique IDs and a counterbalanced order.
4. Create independent baseline workspaces and fresh per-trial agent state.
5. Apply recorded profile inputs. Hash protected evaluator inputs.
6. Execute the adapter under the selected policy, draining bounded output and supervising shutdown.
7. Preserve agent logs, structured observations and a patch. Check protected inputs before grading.
8. Run deterministic evaluators under the same trust boundary. Record each verdict separately from execution status.
9. Persist the terminal trial and artifact references before workspace cleanup.
10. Compare matching valid pairs, report missing evidence, and apply an explicit regression gate.

A planned/running record survives interruption. A terminal record has exactly one outcome. On restart, interrupted observations remain incomplete until explicitly handled. The engine must never silently treat them as task failures or rerun them under the same completed identity.

## Replaceable responsibilities

| Module | Owns | Does not own |
| --- | --- | --- |
| `domain` | Versioned entities, IDs, outcomes, lifecycle, metric provenance | Processes or SQL |
| `config` | Parsing, cross-field validation, relative path resolution | Executing configured code |
| `storage` | SQLite migrations, transactions, immutable identity and retrieval | Evaluator semantics |
| `workspace` | Baselines, trial clones, patches, cleanup | Host security claims |
| `runner` | Minimal environment, policies, bounded I/O, timeout and cancellation | Agent event semantics |
| `adapter` | Discovery, arguments, capabilities and structured output | Task correctness |
| `evaluation` | Recorded commands, protected inputs and verdicts | Model selection |
| `engine` | Scheduling, trial state and evidence coordination | Agent-specific flags |
| `comparison` | Matched observations, estimators and gates | Hidden missing-data imputation |
| `main` / CLI | Terminal, JSON/CSV and exit behavior | Reinterpreting stored outcomes |

Use concrete types and small interfaces at actual replacement points. Avoid a plugin loader, general workflow engine, async trait dependency or ORM in the first release.

## Persistence

SQLite stores schema version, indexed experiment/trial identity and versioned JSON records. Foreign keys and unique trial coordinates prevent orphaned or duplicate results. Transactions update each record and its artifact references together. Reject a database from a newer schema version.

Artifacts live below the configured data directory. Names and relative references cannot escape it. Records include content hashes and byte counts. Raw credentials are not part of records. Preserve redacted text logs and patches with explicit redaction metadata. Never describe redaction as protection against arbitrary encoding by hostile programs.

## Execution boundaries

Host execution is available only after an explicit trust decision and offers no sandbox. Container execution must enforce the supported network, CPU, memory and PID limits, restrict mounts, drop capabilities, and prevent privilege escalation. Resolve and record image identity. Refuse unsupported controls and remote-daemon mount semantics. See ADR 0002.

Per-trial state controls engine-managed memory, skills, prompts and harness configuration. Record remote mutable state and settings that cannot be isolated. Fresh local state cannot establish a deterministic external provider.

## Dependency decisions

Registry searches and primary API documentation were checked on 2026-11-26. `Cargo.lock` records the resolved graph. License metadata and build checks are recorded in verification.md. This table does not claim a completed vulnerability audit.

| Dependency | Reason and boundary |
| --- | --- |
| Clap 4 | Typed public CLI parsing. Avoid handwritten option parsing |
| Tokio 1 | Async processes, timers, signals and bounded scheduling. Enable only required features |
| Serde / serde_json 1 | Typed configuration and versioned evidence records |
| TOML 1 | Maintained typed TOML parser. Registry search returned the 1.x series |
| serde-saphyr 2.2 | Stable typed YAML parser with safety budgets. Avoid the deprecated serde_yaml and serde_yml chains [R27–R29] and the registry's prerelease 3.x candidate |
| rusqlite 0.43 | Direct SQLite with bundled SQLite for a defined local build. Avoid an ORM or database service |
| UUID 1 | Random unique experiment and trial IDs. Do not infer IDs from timestamps |
| SHA-2 0.11 | Definition/artifact integrity with SHA-256 rather than a noncryptographic hash |
| thiserror 2 | Typed operational errors with source chains |
| Tracing | Structured diagnostics with explicit fields. Never log whole credential-bearing environments |
| tempfile (tests/workspaces) | Safe unique temporary directories and cleanup ownership |

Linux process-group signaling uses nix 0.30 with process, signal and user features. Tokio/std create a separate process group; nix sends group-wide cleanup signals and supplies the container UID/GID. This avoids custom unsafe FFI. Git and Docker remain explicit external executables, not large embedded libraries.

Research sources and observations are in [research/references.md](research/references.md). Comparison assumptions are in [research/evaluation-methodology.md](research/evaluation-methodology.md). The requirements checklist, not this design document, establishes completed functionality.
