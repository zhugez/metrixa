# Release preparation and publication

Metrixa is Apache-2.0. Publishing, tagging and pushing require maintainer authorization. Do not replace an existing tag or release. Keep unrelated working-tree changes out of release commits.

## Source checks

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked
cargo package --locked --allow-dirty
cargo package --list --allow-dirty
```

`--allow-dirty` verifies an authorized working tree locally. It does not establish a committed release identity. Inspect the package list for credentials, `.pi`, `.metrixa`, generated demo repositories/results and target files. They must be absent. Cargo.lock and LICENSE must be included. Cargo verifies the packaged crate under `target/package`. Installation from a source checkout is `cargo install --path . --locked`.

Run actual Docker and explicitly bounded credentialed Pi smoke checks when those integrations change. Do not claim live integration verification from a mock or parser fixture.

## Linux/WSL x86_64 binary

Use the Rust `x86_64-unknown-linux-musl` target and a musl C compiler for bundled SQLite. For example, install `musl-tools` through the build machine's package manager and add the Rust target with `rustup target add x86_64-unknown-linux-musl`. These are build requirements, not installer requirements. `CC_x86_64_unknown_linux_musl` can point to a local musl compiler wrapper.

Commit the release's Cargo.toml, Cargo.lock and `src/` first. The packager rejects untracked or changed build inputs so BUILD-INFO.json identifies committed source. Retain Rust's standard-library license documentation, `strip` and `readelf` on the build machine. Fetch locked dependencies before using the offline packager.

```sh
cargo test --locked --release --target x86_64-unknown-linux-musl
cargo clippy --locked --all-targets --target x86_64-unknown-linux-musl -- -D warnings
python3 scripts/package_release.py
```

The packager checks that the ELF binary has no dynamic interpreter or required shared libraries. It includes the runnable demo, LICENSE, Cargo.lock, dependency notices, Rust/musl notices and BUILD-INFO.json. Output is `target/dist/metrixa-v0.1.0-x86_64-unknown-linux-musl.tar.gz` and `target/dist/SHA256SUMS`. The checksum and build identity describe that exact archive. Regenerating the archive can change its checksum.

Set `version` and `expected_sha256` in `install.sh` to that version and archive digest. Update release notes and installation paths when changing versions. Then run:

```sh
sh -n install.sh
python3 scripts/check_installer.py --archive target/dist/metrixa-v0.1.0-x86_64-unknown-linux-musl.tar.gz
```

The Python check uses temporary HOME directories, a controlled download and the real archive. It checks PATH handling, licenses/demo retention, installation/reinstallation, foreign-file refusal, checksum/download failure, unsupported platforms, managed upgrades, modified same-version preservation and truncated scripts. It also runs the installed executable through the bundled credential-free experiment, verifies evidence, checks the expected comparison, exercises passing/rejected gates and reads the CSV export. Temporary homes and demo evidence are removed.

## Publish and verify

After reviewing checks and the exact commit, publish only with authorization. Push the release source and installer, create the version tag without moving an existing tag, and attach the archive, SHA256SUMS and install.sh to the GitHub Release. Use `docs/releases/v0.1.0.md` as release notes. Do not publish the repository's local state or raw integration evidence.

Run the README's exact public install command in a fresh HOME without GitHub credentials. Confirm the pinned checksum, `metrixa --version`, `metrixa --help` and the complete bundled mock workflow. Reinstall and verify PATH configuration is not duplicated. A locally mocked download is not public-install verification. Record the release URL, hashes, commands, results and any verification gaps in `docs/verification.md` before declaring completion.

## Dependencies and limits

Dependency review uses Cargo.lock versions, package license metadata and narrow feature choices. rusqlite bundles SQLite. Tokio supervises asynchronous processes. nix supplies process groups and user identity. serde-saphyr supplies YAML parsing, and clap supplies CLI parsing. No model SDK, hosted service or telemetry dependency is required.

A current RustSec advisory scan is desirable before publication. State whether it ran. Packaging and checksum success are not vulnerability-free, signature or reproducible-build claims.
