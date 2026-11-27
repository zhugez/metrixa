# Verification record

This record summarizes local release-candidate verification observed on 2026-11-26 in the reference environment recorded in requirements.md. Historical checkpoints remain below. The final section records the complete release checks and limits. Later changes require rerunning affected checks.

## Research and design

- Four research documents exist and contain substantive content. A local-link check passed.
- Primary references, installed Pi help/JSON documentation, architecture and ADRs 0001–0002 are recorded.
- The required credentialed Pi task passed through an explicitly configured compatible endpoint. The adapter section records the first run; final verification records the recheck.

## Domain, configuration and storage

Commands observed passing:

```text
cargo fmt
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

The test command passed five integration tests. They cover typed-record serialization, invalid policies/profiles/paths, unknown fields, bounded file reads, definition-relative paths, SQLite persistence/reopening, duplicate coordinates, distinct failure outcomes, metric provenance, immutable terminal trials, artifact transaction rollback, foreign keys and future-schema rejection.

During initial dependency resolution, serde-saphyr required its explicit `deserialize` feature. SHA-2 0.11's output formatting and rusqlite 0.43's signed SQL integer API also required corresponding code changes. An invalid-YAML test initially assumed an unquoted scalar would be rejected as a string. The parser supports that conversion; the test now checks an actually unsupported field. All checks above passed after those corrections. No failures were suppressed.

## Workspaces and supervised execution

`cargo fmt`, `cargo test --locked` and strict all-target Clippy pass with ten integration tests. The execution checks cover literal stdin, host trust, reserved environment variables, fresh agent state, redaction including truncated secret prefixes, bounded output, missing executables, early pipe closure, timeout, cancellation, descendant termination, launch concurrency, independent repository baselines, patch application, engine-owned Git metadata, symlink rejection and cleanup/retention.

`cargo run --locked --example verify_container` passed against local image `sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf`. It inspected effective cgroup CPU/memory/PID limits, the isolated network interface list, read-only root mount, no-new-privileges and empty effective capabilities. It also verified a writable workspace, credential redaction, timeout, cancellation and absence of new owned containers after cleanup. The runtime validates its created container configuration before starting it. The image was already local; the engine did not pull it.

## Adapters and live Pi

`METRIXA_VERIFY_INSTALLED_PI=1 cargo test --locked` passed thirteen integration tests, including the actual installed Pi version command. Strict all-target Clippy also passed. Adapter tests cover mock edits, generic executable stdin/version discovery, missing executables, cancellation, strict Pi JSONL framing, Unicode separators inside strings, settlement, final-message accounting and unavailable prices/usage.

`cargo run --locked --example verify_pi` passed a bounded credentialed task using Pi 1.6.1 and an explicitly configured compatible endpoint. Pi created exactly `verified\n` in `answer.txt`, emitted one tool execution and terminal settlement, and reported 37,172 total tokens across authoritative final messages. The measured agent duration was 7,686 ms. These are provider-reported usage fields, not independently measured billing. Cost remains unavailable because price provenance was not verified. The fresh agent state received only a generated model definition containing an allowlisted environment reference. No ambient authentication store was copied. Redacted event evidence is local at `.metrixa/verification/pi-smoke.json`; credentials and the private endpoint are excluded from release material.

The earlier built-in openai-codex authentication probe remained unconfigured. The compatible-endpoint route resolved the live-verification blocker. A successful bounded task does not establish provider determinism or broad task performance.

## Deterministic grading and evidence

Fifteen locked integration tests and strict all-target Clippy pass. The grading fixture executes test, build, analysis and assertion commands against known good/bad Python changes. Configured task-failure exit codes stay distinct from unexpected evaluator exits, missing evaluators and evaluator timeouts. Evidence files are immutable, bounded, redacted and SHA-256 checked when read. Checks detect changed protected files, symlinks and altered stored artifacts. Fresh-workspace grading and the complete trial evidence lifecycle are connected and exercised in the experiment milestone.

## Public experiment workflow

Seventeen locked integration tests and strict all-target Clippy pass. The public CLI validates definitions, executes eight trials (two tasks, two repetitions, two variants), preserves the source repository, grades in fresh workspaces, records profile-input tree identities, and removes owned workspaces. The known broken baseline fails all four observations and the corrected candidate passes all four. Public list, inspect, trial, artifact and artifact-integrity checks pass. Missing agents persist configuration-error trials, agent crashes remain agent errors, protected-grader edits prevent grading, unexpected evaluator exits remain evaluator errors, and untrusted host configuration is rejected. CLI regression and uncertainty checks follow in the comparison milestone.

## Comparisons, exports and gates

The comparison checkpoint passed nineteen tests and strict all-target Clippy. Known inputs cover equal task weighting despite unequal repetition counts, deterministic whole-task bootstrap intervals, missing metrics, invalid/incomplete observations and conditional pass@k. Public CLI fixtures verify candidate-minus-baseline deltas of +1 and -1, passing/rejected gates, minimum-pair rejection, mock pass@k ineligibility, eligible independent executable pass@2, JSON/CSV exports and overwrite refusal. Operational errors remain invalid observations rather than ordinary task failures.

## Final local release verification

The independent completion audit initially rejected completion for escaped definition secrets and Pi settings in the generic runner. Both findings were corrected. Definitions are checked as decoded strings and object keys before repository preparation or persistence. The regression covers quotes, backslashes, newlines, tabs, the redaction marker and an escaped object key. It requires configuration rejection without adding an experiment and checks decoded SQLite records and JSON exports for the secret.

The generic host/container runner no longer injects Pi environment settings. It supplies fresh HOME and temporary state. Pi flags and fresh model/settings preparation remain in the adapter. The installed Pi configuration source confirms its default .pi/agent directory under HOME; --offline remains an explicit adapter flag. Host/container checks verify absent Pi variables while reserved environment overrides remain rejected. A Pi fixture checks the flag and fresh state, and the actual credentialed Pi smoke passed again.

A later audit found that --offline alone left Pi telemetry enabled. The adapter now prepares fresh .pi/agent/settings.json with enableInstallTelemetry=false. It launches Pi through /usr/bin/env with PI_TELEMETRY=0 so container environment defaults cannot enable telemetry.

The installed-Pi regression loads Pi 1.6.1's actual argument parser, settings manager, telemetry predicate and client identity function. It verifies disabled effective telemetry and null provider attribution, with a conflicting repository setting ignored by --no-approve. The ordinary fixture checks the state file and adapter-only telemetry override. The generic runner remains Pi-neutral.

A subsequent audit found that image-defined PI_CODING_AGENT_DIR could bypass fresh HOME. Reviewing Pi's source also showed that PI_PACKAGE_DIR can rename its configuration directory and state variables. The shared launcher clears PI_CODING_AGENT_DIR, PI_CODING_AGENT_SESSION_DIR and PI_PACKAGE_DIR for both version discovery and trial execution.

An actual Docker image regression enables state-directory redirects, a conflicting package directory and telemetry. A generic request confirms their presence before the Pi adapter clears redirects and disables telemetry. This check uses Alpine with a shell protocol fixture and removes the owned image and containers. Both version discovery and trial launch clear the overrides.

The installed-Pi test replays the adapter's exact command with conflicting directory variables and package metadata. It verifies actual settings, models, authentication and session paths under fresh HOME. It reads the generated endpoint model definition and confirms that workspace authentication is absent from fresh state.

A fourth completion audit found that failed version probes lost their operational outcomes and execution evidence. The adapter now retains the typed outcome, process record and redacted logs. The engine preserves the error and records discovery.json, discovery-stdout.log and discovery-stderr.log before finalizing affected trials. The manifest identifies the agent_discovery phase. Preflight validation errors have no process record.

The CLI discovery regression covers timeout, spawn failure, nonzero exit, signal termination, output limit, empty version text and cancellation. It checks documented exit codes, terminal trial outcomes, decoded SQLite records, redacted evidence, verified inspection and JSON exports. Failed discovery prevents task execution and grading. It leaves task metrics unavailable, supplies no valid comparison pairs and fails the regression gate. The shared execution-status mapping also checks cleanup failure as infrastructure error.

A fifth completion audit found that Git's binary patch encoding could persist recoverable credentials despite text checks. Patch collection now checks changed filenames and complete old/new Git blob bytes before generating or persisting a patch. It also checks the final patch text. Detected credentials omit the patch and reject grading as an agent error. Malformed, oversized or incomplete scan output fails closed as an infrastructure error.

The public CLI regression covers binary additions, replacements and deletions, a credential-bearing filename, multiline text, and a safe binary change. Unsafe cases retain no patch and run no evaluator. Checks inspect decoded SQLite records, JSON exports and retained files. The safe case applies its retained patch with git apply --binary and verifies the recovered bytes.

Verification also exposed concurrent parent-directory creation returning File exists. The shared path helper now accepts an existing directory only after checking its filesystem type without following symlinks. A barrier regression runs eight writers across 64 fresh shared directories. It reproduced the failure before the correction and passes afterward. Existing symlink rejection remains checked.

The descendant test observed a process disappear between immediate status reads. It now allows up to two seconds to observe termination and still rejects a surviving descendant. The focused cleanup check passed 20 repetitions before the final full-suite run.

A sixth completion audit recovered a forwarded credential by concatenating normal Pi text-delta fields across retained events. Exact-value redaction removed the completed credential but left recoverable fragments. The adapter now omits Pi stdout/stderr payloads before persistence, including failed discovery output. Logs retain an explicit notice, and discovery records explain the limitation. Bounded protocol parsing still supplies settlement checks and validated metrics.

The public CLI regression first failed by recovering the credential from agent-stdout. It now checks successful, nonzero-exit, truncated, output-limited and timed-out runs, plus a value known only through the other profile. It inspects decoded SQLite records, exports, retained event deltas and artifact integrity. Normal CLI fixtures now allow ten seconds for agent/evaluator commands after a parallel run exceeded their two-second deadlines under measured host CPU pressure. Timeout-specific cases keep explicit one- or two-second limits.

The final suite contains 25 tests, including installed Pi discovery, effective state paths and telemetry checks when METRIXA_VERIFY_INSTALLED_PI=1. Formatting, locked tests and strict all-target Clippy pass. Additional checks cover private raw protocol parsing before persisted-log redaction, JSON-escaped secrets, non-UTF-8 Pi output, CLI timeout/cancellation, workspace cleanup, redacted agent output, rejection of secret-bearing patches and rejection of remote Docker endpoints.

Commands:

```text
cargo fmt --check
METRIXA_VERIFY_INSTALLED_PI=1 cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked
cargo package --locked --allow-dirty
cargo run --locked --example verify_container
cargo run --locked --example verify_pi
```

The optimized release build and local Cargo package verification pass. The package contains 53 files, including Cargo.lock, LICENSE, implementation, tests, documentation and runnable demo definitions. Package-content checks exclude .pi, .metrixa, generated demo repositories/results and target artifacts. These local source-candidate checks create no commits, tags or publications and do not push changes. This source candidate includes working-tree adapter and test changes beyond the separate installer snapshot below.

The README workflow passed in a fresh temporary directory using copied demo definitions and the built release binary. It completed eight trials, verified stored artifacts, measured the expected +1.0 correctness delta, accepted the configured gate, rejected an insufficient-pair gate, and exported eight CSV/JSON observations. All 22 local Markdown links checked successfully. The credential-free CI workflow supplies those same checks with pinned action revisions. Hosted CI has not run in this local preparation.

The final Docker recheck passed against the same recorded immutable local Alpine image. Resource/network/root-filesystem/privilege checks, writable workspace, redaction, timeout, cancellation and owned-container cleanup passed again.

The pre-audit Pi recheck reported 37,176 total tokens and 6,431 ms agent duration. Its evidence remains at .metrixa/verification/pi-smoke-final.json. The runner-boundary recheck reported 37,174 tokens and 6,556 ms at .metrixa/verification/pi-smoke-audit-fix.json. That configuration left Pi's default telemetry enabled and did not satisfy the telemetry exclusion.

The credentialed Pi 1.6.1 smoke after the discovery-failure correction passed, with state and package directory overrides cleared. Adapter-owned settings and the explicit environment override disabled telemetry. It created exactly verified followed by a newline and observed one tool execution and terminal settlement. It reported 37,171 total tokens and measured 9,065 ms agent duration. Usage remains provider-reported, and cost remains unavailable. Redacted evidence is local at .metrixa/verification/pi-smoke-discovery-typed.json and excluded from the package.

The credentialed Pi 1.6.1 file-edit smoke passed after the patch-persistence correction. It used the same isolated state and telemetry controls, created exactly verified followed by a newline, and observed one tool execution and terminal settlement. It reported 37,170 total tokens and measured 8,373 ms agent duration. Usage remains provider-reported, and cost remains unavailable. Evidence is local at .metrixa/verification/pi-smoke-release-candidate.json. The separate public CLI regression verifies patch safety and binary replay.

The final credentialed Pi 1.6.1 file-edit smoke passed after the streaming-log correction. It created exactly verified followed by a newline, observed one tool execution and terminal settlement, and retained omission notices instead of stdout/stderr payloads. It reported 37,174 total tokens and measured 38,640 ms agent duration. Usage remains provider-reported, and cost remains unavailable. Evidence is local at .metrixa/verification/pi-smoke-stream-private.json.

The smoke used a 45-second timeout and 1024 output-token setting with explicitly forwarded credentials. These bounds do not establish a monetary budget.

Cargo metadata resolved 107 packages with license fields present for every package. Direct dependency choices and narrow features are documented in architecture.md and releasing.md. cargo-audit is not installed (cargo audit --version returned no such command). No RustSec advisory scan was completed, and this release record makes no vulnerability-free claim. A current advisory scan remains recommended before registry publication.

Platform evidence is limited to Linux. Host mode remains an explicit trust decision. Exact-text redaction does not contain deliberate transformed exfiltration, retained workspaces can hold unredacted files, local hashes are not authenticated storage, and provider state/independence are not guaranteed. Read security.md and methodology.md before interpreting results or selecting policies.

## One-command binary release preparation — 2026-11-27

The installer work reuses Invar's Linux/WSL x86_64 pattern. The release source baseline is `d0a0cfd89caf08f90203c4f2ab13a5933753ba97`. Later working-tree changes to the adapter and CLI tests are outside this installer release and remain unstaged. The binary's BUILD-INFO.json identifies build commit `08e2f971cb8671b0362e59492d68cd89f676c519`, compiler and binary/lockfile hashes. The build commit retains the baseline's Cargo.toml, Cargo.lock and src tree unchanged.

GitHub rejected the initial push because the local author email was private. The two unpublished release commits were recreated with a project release identity and identical trees. The archive was then rebuilt from an isolated, clean worktree. Its executable hash is unchanged. No account privacy setting or unrelated working-tree change was modified.

Observed checks:

```text
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked --target x86_64-unknown-linux-musl
python3 scripts/package_release.py
cargo test --locked --release --target x86_64-unknown-linux-musl
cargo clippy --locked --all-targets --target x86_64-unknown-linux-musl -- -D warnings
cargo package --locked --allow-dirty
sh -n install.sh
python3 scripts/check_installer.py --archive target/dist/metrixa-v0.1.0-x86_64-unknown-linux-musl.tar.gz
```

Native locked tests and strict Clippy passed. The committed release source was also extracted into a temporary directory and tested with `cargo test --locked --release --target x86_64-unknown-linux-musl --manifest-path PATH/Cargo.toml`, using the existing target cache. That exact snapshot passed 25 Rust tests with no failed or ignored tests. Musl-target strict all-target Clippy passed. These are installer-release checks, not new live Pi or Docker verification.

A build-only musl C compiler was extracted locally under target from Ubuntu's musl/musl-dev/musl-tools packages. No system-wide install or sudo was needed. ELF inspection found no interpreter or required shared libraries. The archive retains 88 dependency notice sets, Rust and musl notices, the project license, Cargo.lock, build identity and only the clean runnable demo files.

Archive: `metrixa-v0.1.0-x86_64-unknown-linux-musl.tar.gz` (3,179,103 bytes).

```text
archive SHA-256: 41a4518b3b2bbbddba033f68338ae6e6ae586bf37e94ab86822a2a73d6bab13c
binary SHA-256: 16ba01fa53be4f33a2e95271f27ea33085d75d393cd1ffcfe4412cbd27581628
Cargo.lock SHA-256: 0493a1eef31515b500bc13e46f9224e694a8402dd9c3958fdf915d7a715f331a
```

The installer pins the actual archive checksum. Thirteen installer checks passed with temporary HOME directories and the real archive. They cover installation, idempotent reinstall, PATH/profile handling, spaces in paths, XDG data paths, retained licenses/demo, foreign files/symlinks, modified same-version binaries, managed upgrades, unsupported OS/architecture, download/checksum failure and truncated scripts. Failure checks preserve the previous executable.

The installed executable ran --help and the bundled mock workflow without Rust or GitHub credentials on its PATH. Validation, eight trials, verified inspection, the expected +1.0 correctness delta, passing/rejected gates and an eight-row CSV export passed. The local Cargo package verified and contained 53 files without local state or generated demo results. Site generation checked 22 pages and 185 local links/assets, including quickstart anchors. No Cloudflare deployment is included in this installer release. No new advisory scan, signature or reproducible-build claim is made.

The controlled-download installer check does not establish public URL availability. The separate public-command check is recorded below.

## Published release and public installation — 2026-11-27

GitHub Release `v0.1.0` was published at `2026-11-27T01:23:32Z` at https://github.com/zhugez/metrixa/releases/tag/v0.1.0. The tag points to `1ff987acfafcc82a3fb5236316011e576b8c4bf5`. GitHub reported a published, non-draft, non-prerelease release with all three assets uploaded: the 3,179,103-byte Linux musl archive, SHA256SUMS and install.sh. The source branch and tag were pushed without force or replacement.

The exact command extracted from README was executed against the public URL in a temporary HOME with spaces in its path:

```sh
curl -fsSL https://github.com/zhugez/metrixa/raw/main/install.sh | sh
```

The environment forwarded no GitHub credentials. Neither cargo nor rustc was on PATH. The actual public download passed the installer's pinned checksum. The installed version was `metrixa 0.1.0`; --help succeeded, and the installed binary hash and BUILD-INFO.json matched the locally verified release archive.

The README's complete demo shell block then ran against the bundled installed files after loading the generated Bash PATH configuration. It validated the experiment, ran eight trials, verified referenced artifacts, measured a +1.0 correctness delta, passed the 0.5 gate and exported eight CSV rows. A separate insufficient-pair gate returned the expected status 1. Executing the public install command again preserved the binary and left exactly one PATH line in .bashrc. The temporary HOME and its demo/evidence were removed after verification.

Hosted CI for the actual release tag and commit `1ff987acfafcc82a3fb5236316011e576b8c4bf5` also completed successfully: https://github.com/zhugez/metrixa/actions/runs/45922297710. Its pipeline checks formatting, locked Rust tests, strict all-target Clippy, the optimized build and the credential-free public experiment workflow.

The machine-readable local receipt is `target/installer-verification/public-install.json`. It records the exact command, version, source commit, archive/binary hashes, absent Rust tools and credentials, trial/export counts, gate status and reinstall/PATH checks. Historical live Pi and Docker evidence above remains historical; this installer change did not rerun those credentialed integrations. The existing site can regenerate documentation from these sources, but no production website deployment is part of this release.
