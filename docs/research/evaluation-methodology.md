# Evaluation methodology

This document defines the first-release comparison contract. References resolve in [references.md](references.md). These are design requirements until linked implementation checks pass.

## Unit of evaluation

An experiment freezes a resolved repository commit, task suite, profiles, evaluator settings, execution policy, engine version and environment metadata. A trial runs one profile on one task at one repetition index. A pair contains baseline and candidate trials with the same task and repetition. Variants share starting conditions except for recorded profile differences.

Profile changes may include an agent executable, model, prompt, skills, memory inputs or harness configuration. Represent file inputs as recorded workspace overlays. Give each trial a fresh state directory. Disable ambient Pi extensions, skills, context files, themes, MCP and session reuse by default. Enable only explicit recorded inputs that the adapter supports.

External endpoints, remote memory, provider routing, model revisions and hardware scheduling may remain uncontrolled. Profiles must disclose them. A recorded seed controls engine scheduling and resampling. It does not make a provider deterministic. Counterbalance pair execution order with a recorded seed. Bound concurrency to limit resource interference.

## Outcomes and denominators

Distinguish passed tasks and failed tasks from configuration, infrastructure, agent, evaluator, timeout and cancellation errors. Preserve the execution phase, diagnostic and exit information. A process crash is not evidence that the task solution was wrong. A command's configured ordinary failure exit codes produce a task failure. Spawn errors, unexpected codes and broken evaluator setup produce evaluator failures.

Only completed passed/failed observations enter correctness estimates. Report valid, invalid, missing and unmatched observations separately, per variant and per pair. An incomplete pair cannot enter a paired correctness delta. Invalid observations can bias the selected sample. State that limitation and make gates reject missing or invalid evidence by default. Never display missing correctness as zero or missing cost as free.

Protected evaluator inputs are hashed before and after agent execution. A protected-file modification invalidates the evaluation. Also evaluate in a fresh grading workspace populated with the produced patch where practical. Preserve tampering evidence. This prevents accidental self-grading changes, not every malicious test evasion. Build tools and repository scripts are code and require the same execution policy as agents.

## Repeated paired comparisons

Compute each complete pair's correctness delta as candidate minus baseline. Average pair deltas within each task, then average tasks with equal weight. This avoids overweighting a task merely because it has more valid repetitions. Display task-level outcomes and counts alongside aggregate rates.

For uncertainty, resample task clusters with replacement, preserving all paired repetitions inside each selected task. Compute a two-sided percentile bootstrap interval with a recorded pseudorandom seed and resample count. Paired resampling follows the paired-data principle described in SciPy's primary documentation [R24]. The implementation must test known constant and mixed examples.

The interval describes task-sampling uncertainty under exchangeability of the included tasks. It does not establish representativeness, provider independence or protection against repeated hypothesis selection. Repetitions within a task are not independent new tasks. With fewer than two task clusters, report the point estimate and explicitly unavailable task-generalization interval. A constant bootstrap distribution can give a zero-width interval. Label this degeneracy and do not claim certainty about unseen tasks.

A gate can require a minimum point delta or lower interval bound, a minimum pair count, and no invalid/missing evidence. Requiring an unavailable interval is an insufficient-evidence result, not a pass. Separate threshold failure from configuration or execution failure in exit codes. Document each code in CLI help and the clean-start guide.

## Runtime, tokens and cost

Measure elapsed duration with a monotonic clock around the supervised agent invocation. Record whether setup and evaluation time are included. Compare paired elapsed-time differences on matching available observations. Label host load, container startup and concurrency as possible confounders.

Pi usage comes from completed assistant messages, not repeated cumulative streaming updates [R12]. Sum each final assistant message once. Record input, output and cache tokens separately when present. Preserve provider-reported cost as reported cost, with currency and source. A reported zero from an unknown price table is not a validated zero-dollar bill. Leave cost unavailable unless the adapter can justify its pricing provenance. Generic executable stdout has no implied token or cost schema.

Reports show correctness before speed or cost. Do not rank incorrect solutions as improvements merely because they terminate quickly. Compare time/cost on explicitly named populations, and disclose coverage. Avoid an arbitrary composite score. Any future Pareto view must preserve the underlying outcomes and missing-data policy.

## pass@k

The HumanEval reference explicitly declines pass@k when fewer than k samples exist [R05]. For n exchangeable independent attempts and c successes for the same task/profile, use `1 - C(n-c,k)/C(n,k)`. Compute the equivalent product to avoid large factorials. Require positive k, n >= k, complete valid trials and an explicitly declared independent-sampling protocol.

Do not report pass@k for deterministic mock repeats, adaptive repair attempts, correlated resumed sessions, mixed models or an experiment with invalid/missing trials. An externally supplied seed cannot establish independence. If prerequisites are not declared and met, output an unavailable reason. Aggregate eligible tasks with equal weight and disclose eligibility.

## Contamination, feedback and interpretation

Store dataset origin/version, task dates and visibility when supplied. Date-based filtering can reduce known training overlap, as LiveCodeBench describes [R04]. It does not prove unseen data. Public fixtures are workflow checks, not claims about agent quality.

Freeze tests and grading rules before comparing profiles. Never tune a prompt against held-out results and continue calling them held out. Separate first-attempt and feedback-assisted protocols, as illustrated by Aider's benchmark [R25]. Keep task selection and repeat budgets fixed where possible. Report exploratory comparisons as exploratory.

A first-release report establishes only the outcomes of the recorded workflow. It does not certify general software correctness, security, deterministic models or universal agent rankings.
