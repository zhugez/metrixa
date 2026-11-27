# Metrixa

**Measure. Compare. Improve.**

Metrixa is an Apache-2.0, local-first Rust CLI and library for comparing coding agents and their configurations. It runs repeated paired tasks against a recorded Git baseline, grades changes with deterministic commands, stores evidence in SQLite and local files, and returns CI regression-gate exit statuses.

The first release implements **Pi**, **generic executable**, and **deterministic mock** adapters. It has no required account, hosted service, telemetry, or model gateway. Linux is the verified execution platform. Host execution requires explicit trust; supported local Docker controls are checked before execution.

## Install

On **Linux/WSL x86_64**:

```sh
curl -fsSL https://github.com/zhugez/metrixa/raw/main/install.sh | sh
```

The installer downloads the static v0.1.0 binary, checks its pinned SHA-256 and installs it under your user account. No Rust, source checkout or sudo is needed. It requires `curl`, `sha256sum`, `tar` and standard Linux shell utilities. It configures PATH for Bash, Zsh and POSIX shells when needed. Open a new terminal afterward, then run `metrixa --version` or `metrixa --help`.

The complete package, including licenses and demo files, stays under `${XDG_DATA_HOME:-$HOME/.local/share}/metrixa/0.1.0`; `~/.local/bin/metrixa` links to the executable. Existing installations from another source are not overwritten. Other platforms have no prebuilt release. [Manual installation and release details](docs/releases/v0.1.0.md) · [Build from source](docs/quickstart.md#build-from-source).

## Try it without credentials

After installation, you need Git and Python 3 for this demo. From a directory without an existing `metrixa-demo` folder:

```sh
cp -R "${XDG_DATA_HOME:-$HOME/.local/share}/metrixa/0.1.0/examples/demo" metrixa-demo
cd metrixa-demo
python3 setup.py
metrixa validate --experiment experiment.yaml
metrixa run --experiment experiment.yaml --json > run.json
ID=$(python3 -c 'import json; print(json.load(open("run.json"))["experiment"]["id"])')
metrixa inspect "$ID" --verify
metrixa compare "$ID"
metrixa gate "$ID" --minimum-delta 0.5
metrixa export "$ID" --format csv --output trials.csv
```

The demo has two tasks and two repetitions per variant. The unchanged mock baseline fails; the corrected mock candidate passes. Mock results demonstrate engine behavior, not coding-agent ability. Setup refuses to replace an existing demo repository. Export refuses to overwrite files. The demo configuration explicitly trusts the local Python grader.

## What gets recorded

Each experiment records definitions, resolved repository commit/tree, profile hashes, discovered versions, policies, environment names and limitations. Independent clones and fresh local agent state are created for each trial. Logs, patches, protected-input hashes, evaluator results and metric provenance remain after workspace cleanup. Pi logs contain omission notices to prevent credential recovery from streaming fragments. Execution records and validated metrics remain available. Artifact reads verify recorded hashes and sizes.

Correctness and operational failures stay separate. Comparisons match task/repetition, average repetitions within tasks, weight tasks equally and bootstrap whole task clusters. Missing tokens and unverified cost remain unavailable. pass@k requires complete valid observations and declared independent exchangeable attempts; mocks are ineligible. External providers are not deterministic, and a fixed seed does not make them so.

## Documentation

- [Clean start and CLI](docs/quickstart.md)
- [Configuration](docs/configuration.md) and [adapters](docs/adapters.md)
- [Comparison methodology](docs/methodology.md)
- [Threat model and isolation limits](docs/security.md)
- [Architecture](docs/architecture.md), [ADRs](docs/adr/0001-local-modular-engine.md), and [research](docs/research/landscape.md)
- [Requirements and evidence](docs/requirements.md), [verification](docs/verification.md), and [release procedure](docs/releasing.md)
- [Contributing](CONTRIBUTING.md), [security reporting](SECURITY.md), [changelog](CHANGELOG.md)

Dedicated Claude Code, Codex, OpenCode, Gemini, Aider and ACP integrations are follow-on work. MCP remains agent harness configuration. The generic adapter accepts executable argument arrays; it does not certify another agent's protocol or metrics.
