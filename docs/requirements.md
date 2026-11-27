# First-release requirements and evidence

Status: the listed local release-candidate checks pass. The verification record includes independent audit corrections. Completion acceptance is recorded separately in the goal log. Publication remains a separate maintainer action.

## Inspection record

The initial tracked tree contains README.md, LICENSE, and .gitignore. There is no application code or test suite to preserve. The existing license is Apache-2.0. The untracked .pi/ directory belongs to the active goal and must remain untouched.

Observed reference environment: Linux x86_64, Rust 1.100.0, Cargo 1.100.0, Git CLI, Docker client/server 29.1.3, and Pi 1.6.1. A later `rustup component add rustfmt clippy` check reported both components up to date. Docker has a local Alpine image. Pi authentication configuration exists. No provider API key was present in the checked environment variables. Credential contents were not displayed. A bounded credentialed Pi smoke subsequently passed through an explicitly configured compatible endpoint; see docs/verification.md.

## Requirement map

| Requirement | Implementation/evidence target | Status |
| --- | --- | --- |
| Current landscape and methodology research | Four files under docs/research/, 29 primary reference entries, installed Pi help/JSON reference, docs/architecture.md and ADRs 0001–0002. Document/link check passed | Complete |
| Modular Rust monolith, Apache-2.0, stable toolchain, locked build | Cargo.toml, Cargo.lock, LICENSE, architecture ADR; locked test and strict Clippy pass on the observed stable toolchain | Complete |
| Required domain entities, IDs, states, typed failure categories | src/domain.rs; tests/domain_storage.rs serialization and lifecycle checks; CLI discovery regressions preserve operational outcomes, redacted process evidence, SQLite/export records and exit status | Complete |
| TOML project/profile and YAML task/experiment definitions | src/config.rs; bounded/strict input, relative resolution, host trust, capabilities, traversal and invalid-value checks pass | Complete |
| Pi, executable, mock adapters and capability negotiation | tests/adapters.rs, actual Pi 1.6.1 discovery, effective state-path and telemetry/attribution checks, conflicting Docker image-environment regression, and bounded credentialed file-edit smoke with final settlement and provider usage | Complete |
| Recorded baseline and independent trial workspaces | Execution tests and public eight-trial fixture verify recorded commits, separate agent/grading clones, profile-input tree IDs, engine Git metadata, patches and cleanup | Complete |
| Host trust boundary, container policies, supervised processes | tests/execution.rs and cargo run --locked --example verify_container pass, including actual cgroups, network, privileges and cleanup | Complete |
| No implicit shell, bounded concurrency and output | Runner checks literal arguments, semaphore bounds and output flooding; public paired scheduler pre-persists IDs and limits active workers | Complete |
| Secret handling and artifact integrity | Runner/evidence and public CLI checks cover decoded definition-secret rejection, decoded SQLite/export inspection, known/JSON-escaped text redaction, immutable hashes, tampered artifacts, protected graders and symlinks; changed filenames and old/new blob bytes are checked before patch persistence; credential-bearing patches are omitted and rejected for grading; safe binary patches apply successfully; credentialed Pi payload omission prevents recovery across streaming deltas, with successful/failed/truncated/output-limited/timed-out CLI cases | Complete |
| Deterministic test/build/analysis/assertion evaluators | tests/evaluation.rs passes known good/bad Python changes and distinguishes unexpected exits, missing evaluators and timeouts | Complete |
| SQLite history, artifacts, metadata and optional metrics | Persistence/reopen checks and public list, inspect, trial, verified artifact, JSON/CSV export checks | Complete |
| Repeated paired experiments and controlled configuration | Two tasks, two repeats, both variants; known 0/4 baseline and 4/4 candidate, protected grading and fresh local state | Complete |
| Statistical uncertainty, missing data, valid pass@k | Task-weighted/cluster-bootstrap known values, unequal task repetitions, missing-data rejection, mock ineligibility and independent executable pass@k | Complete |
| Reports, exports and regression gates | Public +1/-1 correctness deltas, accepted/rejected gates, JSON/CSV, missing cost, artifact integrity and CI example | Complete |
| Clean-start, integration, security, contributor and release docs | Fresh-directory README workflow passes; required documents, runnable example, pinned-action credential-free CI and package verification delivered; 19 local Markdown links checked | Complete |
| Full formatting, lint, locked test/build/package verification | docs/verification.md: 25 tests, installed Pi discovery, formatting, strict Clippy, optimized build, 51-file verified Cargo package, packaged clean-start demo and actual Docker/Pi rechecks | Complete |

## Explicit follow-on scope

Dedicated adapters for Claude Code, Codex, OpenCode, Gemini CLI, Aider and ACP are researched and documented, not advertised as implemented. MCP is a capability of an agent's harness rather than a Metrixa model gateway. Invar and other behavioral tools can be used through command evaluators. Hosted services, dashboards, distributed execution, automatic optimization and leaderboard publication are excluded.

## Verification limits and release boundary

- Formatting, strict Clippy, locked tests, release build and Cargo package verification pass. The packaged credential-free demonstration passes from a fresh temporary directory.
- Actual local Docker controls and cleanup passed. Host mode remains an explicit trust decision. Linux is the verified platform.
- Installed Pi discovery, effective state-path/telemetry checks, conflicting Docker image-environment regression and a bounded credentialed file-edit smoke passed after the protocol, redaction and adapter-owned state corrections. Provider determinism, independent sampling and billing accuracy remain unverified.
- cargo-audit is unavailable, so no RustSec advisory scan ran. Hosted CI also has not run. These limits are recorded in verification.md; neither check is represented as passed.
- The listed local checks pass after the documented audit corrections. Independent completion acceptance is recorded separately. No main-repository commit, push, publication, deployment or credential modification is authorized or performed.
