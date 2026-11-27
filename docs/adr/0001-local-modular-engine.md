# ADR 0001: One local modular Rust engine

Status: accepted for implementation, 2026-11-26.

## Context

The repository has no application code. The release needs replaceable execution, agents, evaluators, storage and reporting. It does not need distributed workers or independently published crates. Inspect, Harbor and Calibra demonstrate composable responsibilities and substantial existing product overlap [R03, R08, R10 in ../research/references.md].

## Decision

Use one package with a library and CLI. Keep responsibilities in modules with typed inputs and outputs. Use SQLite plus local artifacts. Store versioned JSON definitions alongside indexed relational identity. Apply schema migrations transactionally and reject future schema versions. Use `Cargo.lock` for repeatable dependency resolution.

Choose command evaluators and executable adapters instead of a model gateway or plugin runtime. Pi supplies its agent behavior. The mock adapter supplies deterministic workflow verification. Add no mandatory service, account or telemetry.

Use typed TOML for project/profile files and typed YAML for task suites/experiments. Reject unknown fields and invalid cross-references. Bound input size. Prefer the stable serde-saphyr parser over deprecated YAML parsers. No includes, tag-driven construction or executable configuration extensions are required.

## Consequences

The package compiles as one unit. Its public library types must remain coherent. A future independently consumed adapter SDK may justify crate extraction. That extraction is not necessary to ship this release.

Full evidence records duplicate some indexed SQL fields. Storage must update them in one transaction and verify immutable identities. This modest duplication avoids a large schema for every adapter-specific observation.

## Verification

Require valid/invalid configuration checks, serialization round trips, database reopen/retrieval, lifecycle invariants, duplicate coordinate rejection, foreign-key enforcement and rejection of newer schemas. Review dependency metadata after resolution. Final verification adds locked formatting, lint, tests, build and package checks.
