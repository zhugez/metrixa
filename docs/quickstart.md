# Clean start and command reference

## Install

The prebuilt release supports Linux/WSL x86_64. With `curl`, `sha256sum`, `tar` and standard Linux shell utilities installed:

```sh
curl -fsSL https://github.com/zhugez/metrixa/raw/main/install.sh | sh
```

No Rust, source checkout or sudo is required. The installer verifies a pinned SHA-256, retains the package at `${XDG_DATA_HOME:-$HOME/.local/share}/metrixa/0.1.0`, and links the binary at `~/.local/bin/metrixa`. It updates Bash, Zsh or POSIX shell configuration if PATH needs that directory. Open a new terminal afterward and run `metrixa --version`. Other shells receive manual PATH instructions. See [release details](releases/v0.1.0.md) for manual installation and limitations.

Git is required for experiments, and the bundled credential-free demo also needs Python 3. Docker and Pi are optional integrations. Follow the README demo using the installed binary and bundled files.

## Build from source

Alternatively, install current Rust stable and Git, then clone `https://github.com/zhugez/metrixa.git`. From the checkout, run `cargo install --path . --locked`, or build an optimized binary with `cargo build --release --locked`. Rust is only required for source builds. Cargo uses the versions in Cargo.lock when --locked is supplied. Source users can run `python3 setup.py` from `examples/demo` and use the installed `metrixa` for the README's remaining demo commands.

## Commands

Commands below assume `metrixa` is on PATH and the current directory contains metrixa.toml. Use `--project PATH` for validate/run and `--data-dir PATH` for a different evidence location. Project-relative paths are resolved against the project file; suite/profile paths are resolved against the experiment file. Inspection commands default to .metrixa in the current directory.

| Command | Purpose |
| --- | --- |
| validate --experiment FILE | Strictly validate the complete configuration without agents or graders |
| run --experiment FILE | Plan all trial IDs, run pairs, grade patches and persist results |
| list | List local experiments |
| inspect ID --verify | Show trials and verify all referenced artifact hashes |
| trial ID | Print one complete trial as JSON |
| artifact TRIAL SELECTOR | Read a verified artifact by kind or unambiguous relative path |
| compare ID --pass-at-k K | Show paired estimates, metric availability and optional conditional pass@k |
| gate ID --minimum-delta 0 | Reject observed correctness regression or insufficient evidence |
| export ID --format json | Export definitions, observations and derived comparison |
| export ID --format csv | Export one row per trial; absent metrics are empty fields |

Global --json selects machine-readable run, inspect, comparison, list and gate reports. The artifact command prints artifact contents. Export --output PATH exclusively creates the file; omit --output for stdout. Compare, gate and export verify referenced artifacts and require the evidence needed for scored observations. CSV contains observation rows; use JSON to preserve full provenance and uncertainty.

Run exits 0 when all trials have valid task observations, including ordinary task failures. Use gate to enforce candidate quality. Operational exit statuses: 2 configuration/missing input, 3 infrastructure/integrity, 4 timeout, 5 agent error, 6 evaluator error, 130 cancellation. Gate exits 1 for a rejected policy and 0 for a passed policy. Clap syntax errors exit 2. When several operational outcomes occur, cancellation has priority, then infrastructure, configuration, timeout, agent and evaluator errors. Every trial still retains its own outcome.

Ctrl-C and SIGTERM request cancellation. The process waits for owned execution cleanup and persists terminal cancellation where preparation reached the experiment store. SIGKILL, power loss and runtime panic can leave incomplete records; they must not be counted as failures or silently resumed. Inspect them and launch a new experiment ID. There is no resume or automatic pruning command in this release. Evidence remains until the operator archives/removes it. Do not delete evidence while a run is active.

Expected demo: baseline 0/4, candidate 4/4, delta +1.0. Gate minimum delta 0.5 passes. To demonstrate a rejected gate without changing files, require --minimum-pairs 5. Tests also swap the profiles and verify a true regression fails. Re-running creates a new experiment; remove or rename an existing export before repeating the README command.
