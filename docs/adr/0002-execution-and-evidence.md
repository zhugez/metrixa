# ADR 0002: Explicit execution policy and evidence validity

Status: accepted for implementation, 2026-11-26.

## Context

Agents, tests, build scripts and repository hooks can execute code. Git worktrees share repository metadata [R20]. Tokio future cancellation alone does not guarantee process cleanup [R22]. Missing or invalid observations must not silently become coding failures.

## Decision

Use independent local clones checked out at a resolved commit, with no hardlinked object store or shared Git configuration. Disable hooks for engine-controlled Git operations. Do not modify the user's working tree or mount the original repository into a container. Initially reject unsupported submodules and Git LFS requirements with an explicit error.

Host execution requires explicit trust and has no filesystem/network isolation guarantee. Container execution uses a local Docker daemon, a recorded image identity, restricted bind mounts, a read-only root filesystem, a writable trial workspace and bounded temporary storage. Drop Linux capabilities, forbid privilege escalation, and apply configured CPU, memory, PID and network policies. Do not accept arbitrary additional Docker arguments. Requested unsupported policies fail before agent execution.

Pass commands as program/argument arrays. Build a minimal environment, with fresh HOME and adapter state. Forward credentials only by allowlisted environment names. Do not copy ambient authentication directories. Kill and reap supervised process groups on timeout/cancellation, and force-remove the owned named container. Preserve cleanup failures as operational errors.

Hash protected test/evaluator inputs before execution. Record modifications and invalidate affected trials. Capture logs and a bounded patch before workspace cleanup. Keep evaluator code/settings fixed and preserve their definitions outside the agent workspace. Apply the same execution policy during grading. Treat container isolation as risk reduction, not a hardened hostile-tenant boundary.

Distinguish task pass/fail from configuration, infrastructure, agent, evaluator, timeout and cancellation outcomes. Gate invalid or incomplete evidence separately. Do not infer correctness from agent exit status.

## Consequences

Independent clones cost more disk and setup time than linked worktrees. Clean ownership simplifies cleanup and avoids shared Git metadata as an agent mutation path. Extremely large repositories may need a later content-addressed snapshot design.

Credential-bearing network agents can exfiltrate the credentials they receive. Exact-value redaction reduces accidental persistence but cannot defeat encoded or transformed secrets. Host mode and containers on a shared kernel are unsuitable for strong adversarial multi-tenancy.

## Verification

Require real fixture checks for baseline independence, protected files, traversal and symlink rejection, output bounds, descendant cleanup, signal cancellation, secret redaction, invalid image/policy behavior and actual Docker controls. Require a credentialed real Pi run before declaring full Pi integration verification. Preserve unavailable measurements and verification gaps explicitly.
