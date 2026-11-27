# Evaluation landscape

Research date: 2026-11-26. Reference IDs resolve in [references.md](references.md). Descriptions below summarize inspected documentation. Decisions and limitations are Metrixa's assessment.

## Benchmarks and datasets

| Project | Architecture and strength | Limitation for this release | Adopted pattern |
| --- | --- | --- | --- |
| SWE-bench [R01] | Apply generated patches to real repository baselines, then evaluate with repository tests in Docker | Dataset-specific preparation and test semantics. Its documented cache uses run and instance identity, which requires care when predictions change | Record immutable baseline, patch, evaluator definition and unique execution identity |
| SWE-bench Pro [R02] | Longer repository tasks. Its current repository distinguishes versioned public tasks and fresh-sandbox regrading from its legacy pipeline | Heavy images and distinct dataset protocols. Scores require the exact declared version | Preserve benchmark identity, conditions and regrading evidence. Do not claim automatic compatibility |
| Terminal-Bench / Harbor [R03] | Terminal-oriented tasks with agent/environment separation. Harbor supports local Docker and multiple environment providers | Broader orchestration and external infrastructure exceed this local engine's first release | Separate task, adapter, runner and verifier. Keep the local container path enforceable |
| LiveCodeBench [R04] | Time-stamped contest problems with generation, repair, execution and output-prediction scenarios | Function/contest performance is not equivalent to repository-agent effectiveness. Date filters reduce contamination risk but cannot prove no exposure | Store task origin, version and dates. Never infer uncontaminated evaluation from a model name |
| HumanEval [R05] | Executable functional-correctness checks and explicit pass@k estimator prerequisites | Narrow function tasks. The inspected repository is marked unmaintained and warns about executing generated code | Use deterministic checks and explicit sampling assumptions. Reuse the method, not its unsafe execution defaults |
| MBPP [R06] | Small Python tasks with test cases and documented dataset splits | Limited test coverage and split contamination can distort conclusions | Record split and evaluator identity. Treat passing as evidence about the configured tests |
| Aider benchmarks [R25] | Measures whether an agent can produce applicable edits and pass tests, including a separate correction attempt | Retry feedback and edit formats change the treatment. The historical page is not a current model ranking | Record attempt budget and feedback policy. Never pool first attempts and repair attempts as independent samples |
| AgentBench [R07] | Multiple interactive environments and task workers. The current repository also documents a function-calling version | Service/controller complexity and non-coding environments are unnecessary for local repository comparisons | Distinguish task failure from environment failures. Keep environment definitions explicit |

## Frameworks and overlapping products

**Inspect [R08].** Tasks compose datasets, solvers or agents, and scorers. Sandbox extensions and external-agent bridges cover substantial evaluation infrastructure. Metrixa adopts responsibility separation and complete logs. It does not duplicate Inspect's provider layer, model catalog or viewer.

**OpenAI Evals [R09].** A registry and completion-function interface support custom evaluations, including model grading. Metrixa adopts versioned evaluation definitions. It defaults to command-based correctness checks and does not require a model gateway or account.

**Calibra [R10].** This is direct product overlap. Its README describes local configuration matrices across models, instructions, skills, MCP and environments, repeated trials, failure categories, budgets, statistical comparisons and a dashboard. Metrixa must not claim novelty for these features. Its intended distinction is a Rust CLI/library with replaceable executable-agent adapters, SQLite evidence and enforced execution policies. Whether that distinction is useful requires user evaluation, not a feature-list claim. Calibra's documented reproducibility language does not establish deterministic external-model behavior. Metrixa records seeds without promising that outcome.

**Invar [R19].** The inspected project records exact inputs and verification evidence, with separate verdicts and explicit limits for generated models. Metrixa adopts evidence provenance and separate execution/verdict fields. A user can invoke an installed verification tool through a command evaluator. No Invar protocol, daemon integration or formal-verification claim is included.

## Infrastructure assessment

Git linked worktrees share repository metadata [R20]. They reduce checkout cost but do not provide a security boundary. Metrixa will use independent local clones of a resolved commit, disable hooks during engine-controlled Git operations, and avoid mounting the source repository into agent containers. Reject unsupported submodules or other baseline requirements rather than silently omit them.

Docker exposes container mounts, networks and resource controls [R21]. A container is not a complete defense against hostile code or a compromised kernel. Metrixa will enforce the requested supported controls, avoid a Docker-socket mount, and record image identity. Remote Docker daemons and unsupported policies must fail closed.

Tokio processes require explicit shutdown and reaping [R22]. Cancellation of a future alone does not establish descendant cleanup. Metrixa will supervise process groups on the verified Linux platform and remove named containers during cancellation.

SQLite offers local transactions and explicit foreign-key/schema controls [R23]. It fits a single local engine better than a service or ORM. Store typed versioned records, indexed trial identity and artifact hashes. Preserve a planned record before process execution so an interrupted run remains inspectable.

## Decisions that follow

1. Ship one package with modules, not a workspace of empty crates.
2. Keep Pi, executable and deterministic mock adapters in scope. Research does not make other adapters implemented.
3. Compare explicit baseline/candidate profiles over the same resolved commit and task definitions.
4. Make missing measurements explicit. Keep invalid trials outside correctness denominators and visible in gates.
5. Retain logs, patches, hashes and protected-file evidence before workspace cleanup.
6. Use deterministic evaluators first. An exit code is meaningful only with recorded evaluator exit semantics.
7. Offer terminal/JSON/CSV evidence and gates. Defer dashboards, remote workers, optimization and leaderboard publication.

These are implementation decisions, not claims of completed functionality. The requirements checklist tracks verification.
