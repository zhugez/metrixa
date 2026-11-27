# Contributing

Use Linux, Rust stable, Git and Python 3. Start with the credential-free demo in README.md. Keep the package modular; adapters own agent-specific interfaces, the runner owns process/policy enforcement, and comparison code consumes typed observations. Prefer existing standard-library/dependency features to new infrastructure.

Before proposing changes run:

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked
```

Add a focused regression check for changed behavior. Do not hide operational errors as task failure or missing values as zero. Preserve existing records and schema-version rejection. Changes to Pi parsing must cite and verify the real executable interface. A parser fixture cannot replace the bounded real integration smoke.

Docker verification is opt-in: cargo run --locked --example verify_container. It needs a local preloaded Alpine image and the supported daemon. Pi verification is opt-in: see docs/adapters.md and examples/verify_pi.rs for explicit provider/model/key inputs, timeout and evidence settings. Never place keys, auth stores, private endpoints or full sensitive sessions in an issue or patch. CI requires neither integration.

Describe the user-visible behavior, constraints and checks in a proposed change. Keep Cargo.lock in the change when dependencies change. Apache-2.0 applies to contributions. Security reporting is described in SECURITY.md.
