use clap::{Parser, Subcommand};
use metrixa::{
    Error, Result, comparison, config, domain::*, engine, evaluation::Evidence,
    runner::Cancellation, storage::Store,
};
use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser)]
#[command(
    version,
    about = "Measure. Compare. Improve. Local-first coding-agent evaluation."
)]
struct Cli {
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    Validate {
        #[arg(long, default_value = "metrixa.toml")]
        project: PathBuf,
        #[arg(long)]
        experiment: PathBuf,
    },
    Run {
        #[arg(long, default_value = "metrixa.toml")]
        project: PathBuf,
        #[arg(long)]
        experiment: PathBuf,
    },
    Compare {
        experiment: String,
        #[arg(long)]
        pass_at_k: Option<u32>,
    },
    Gate {
        experiment: String,
        #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
        minimum_delta: f64,
        #[arg(long)]
        require_interval: bool,
        #[arg(long, default_value_t = 2)]
        minimum_pairs: usize,
        #[arg(long)]
        allow_invalid: bool,
    },
    Export {
        experiment: String,
        #[arg(long,default_value="json",value_parser=["json","csv"])]
        format: String,
        #[arg(long)]
        output: Option<PathBuf>,
    },
    List,
    Inspect {
        experiment: String,
        #[arg(long)]
        verify: bool,
    },
    Trial {
        trial: String,
    },
    Artifact {
        trial: String,
        selector: String,
    },
}
fn experiment_id(text: &str) -> Result<ExperimentId> {
    uuid::Uuid::parse_str(text)
        .map(ExperimentId)
        .map_err(|_| Error::Configuration("experiment ID must be a UUID".into()))
}
fn trial_id(text: &str) -> Result<TrialId> {
    uuid::Uuid::parse_str(text)
        .map(TrialId)
        .map_err(|_| Error::Configuration("trial ID must be a UUID".into()))
}
fn existing(root: &Path) -> Result<Store> {
    if !root.join("metrixa.sqlite3").is_file() {
        return Err(Error::NotFound(format!(
            "no experiment database in {}; run an experiment or set --data-dir",
            root.display()
        )));
    }
    Store::open(root)
}
fn json(value: &impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}
fn verify(store: &Store, trials: &[Trial]) -> Result<()> {
    for trial in trials {
        for artifact in &trial.artifacts {
            Evidence::read(store.root(), artifact)?;
        }
        if matches!(
            trial.outcome,
            Some(TrialOutcome::Passed | TrialOutcome::Failed)
        ) {
            for kind in [
                "agent-stdout",
                "agent-stderr",
                "patch",
                "inputs",
                "trial",
                "protected-before",
                "protected-after",
                "protected-graded",
            ] {
                if !trial.artifacts.iter().any(|a| a.kind == kind) {
                    return Err(Error::Invariant(format!(
                        "trial {} lacks required {kind} evidence",
                        trial.id
                    )));
                }
            }
        }
    }
    Ok(())
}
fn display_estimate(name: &str, estimate: &Option<Estimate>, scale: f64, unit: &str) {
    match estimate {
        Some(e) => {
            print!("{name}: {:.4} {unit}", e.value * scale);
            match (e.lower, e.upper) {
                (Some(lower), Some(upper)) => println!(
                    "; 95% task interval [{:.4}, {:.4}]",
                    lower * scale,
                    upper * scale
                ),
                _ => println!(
                    "; interval unavailable: {}",
                    e.unavailable_reason
                        .as_deref()
                        .unwrap_or("not enough evidence")
                ),
            }
        }
        None => println!("{name}: unavailable"),
    }
}
fn csv(trials: &[Trial]) -> Result<String> {
    let mut text="trial_id,task_id,variant,repetition,state,outcome,agent_duration_ms,total_tokens,cost_usd\n".to_string();
    for t in trials {
        let state = serde_json::to_value(t.state)?;
        let outcome = serde_json::to_value(t.outcome)?;
        let metric = |name: &str| {
            t.metrics
                .iter()
                .find(|m| m.name == name)
                .and_then(|m| m.value)
                .map(|v| v.to_string())
                .unwrap_or_default()
        };
        let fields = [
            t.id.to_string(),
            t.task_id.clone(),
            t.variant_id.clone(),
            t.repetition.to_string(),
            state.as_str().unwrap_or_default().into(),
            outcome.as_str().unwrap_or_default().into(),
            metric("agent_duration"),
            metric("total_tokens"),
            metric("cost"),
        ];
        text.push_str(
            &fields
                .iter()
                .map(|s| format!("\"{}\"", s.replace('"', "\"\"")))
                .collect::<Vec<_>>()
                .join(","),
        );
        text.push('\n');
    }
    Ok(text)
}
async fn execute(cli: Cli, cancel: &Cancellation) -> Result<u8> {
    let root = engine::data_root(cli.data_dir.clone());
    match cli.command {
        Command::Validate {
            project,
            experiment,
        } => {
            let loaded = config::load(&project, &experiment)?;
            if cli.json {
                json(
                    &serde_json::json!({"valid":true,"tasks":loaded.suite.tasks.len(),"repeats":loaded.definition.repeats,"concurrency":loaded.definition.concurrency,"trials":loaded.suite.tasks.len()*loaded.definition.repeats as usize*2}),
                )?;
            } else {
                println!(
                    "Valid: {} tasks, {} repeats, {} trials, concurrency {}",
                    loaded.suite.tasks.len(),
                    loaded.definition.repeats,
                    loaded.suite.tasks.len() * loaded.definition.repeats as usize * 2,
                    loaded.definition.concurrency
                );
            }
            Ok(0)
        }
        Command::Run {
            project,
            experiment,
        } => {
            let mut loaded = config::load(&project, &experiment)?;
            if let Some(root) = cli.data_dir {
                loaded.project.data_dir = if root.is_absolute() {
                    root
                } else {
                    std::env::current_dir()?.join(root)
                };
            }
            let report = engine::run(loaded, cancel).await?;
            let code = engine::exit_code(&report);
            if cli.json {
                json(&report)?;
            } else {
                println!(
                    "Experiment {}: {:?}",
                    report.experiment.id, report.experiment.state
                );
                for variant in &report.experiment.variants {
                    let trials: Vec<_> = report
                        .trials
                        .iter()
                        .filter(|t| t.variant_id == variant.id)
                        .collect();
                    let passed = trials
                        .iter()
                        .filter(|t| t.outcome == Some(TrialOutcome::Passed))
                        .count();
                    let failed = trials
                        .iter()
                        .filter(|t| t.outcome == Some(TrialOutcome::Failed))
                        .count();
                    println!(
                        "{}: {} passed, {} failed, {} invalid/incomplete",
                        variant.id,
                        passed,
                        failed,
                        trials.len() - passed - failed
                    );
                }
                println!("Evidence: {}", report.experiment.project.data_dir.display());
            }
            Ok(code)
        }
        Command::Compare {
            experiment,
            pass_at_k,
        } => {
            let store = existing(&root)?;
            let id = experiment_id(&experiment)?;
            let experiment = store.experiment(id)?;
            let trials = store.trials(id)?;
            verify(&store, &trials)?;
            let report = comparison::compare(&experiment, &trials, pass_at_k)?;
            if cli.json {
                json(&report)?;
            } else {
                let c = &report.comparison;
                println!(
                    "Experiment {}: {} valid pairs across {} tasks; {} invalid, {} missing",
                    id, c.valid_pairs, c.task_count, c.invalid_trials, c.missing_trials
                );
                println!(
                    "Task-weighted pass rates: baseline {}; candidate {}",
                    c.baseline_pass_rate
                        .map(|v| format!("{:.1}%", v * 100.0))
                        .unwrap_or_else(|| "unavailable".into()),
                    c.candidate_pass_rate
                        .map(|v| format!("{:.1}%", v * 100.0))
                        .unwrap_or_else(|| "unavailable".into())
                );
                display_estimate(
                    "Correctness delta",
                    &c.correctness_delta,
                    100.0,
                    "percentage points",
                );
                for (name, m) in &report.metrics {
                    display_estimate(
                        &format!(
                            "{name} delta ({}/{} pairs)",
                            m.pairs,
                            m.pairs + m.missing_pairs
                        ),
                        &m.estimate,
                        1.0,
                        &m.unit,
                    );
                }
                if let Some(values) = report.pass_at_k {
                    for (variant, m) in values {
                        println!(
                            "{variant} {}: {}",
                            m.name,
                            m.value
                                .map(|v| format!("{v:.6}"))
                                .unwrap_or_else(|| format!(
                                    "unavailable: {}",
                                    m.unavailable_reason.unwrap_or_default()
                                ))
                        );
                    }
                }
                for warning in c.warnings.iter() {
                    println!("Warning: {warning}");
                }
            }
            Ok(0)
        }
        Command::Gate {
            experiment,
            minimum_delta,
            require_interval,
            minimum_pairs,
            allow_invalid,
        } => {
            let store = existing(&root)?;
            let id = experiment_id(&experiment)?;
            let experiment = store.experiment(id)?;
            let trials = store.trials(id)?;
            verify(&store, &trials)?;
            let report = comparison::compare(&experiment, &trials, None)?;
            let decision = comparison::gate(
                &report,
                RegressionGate {
                    minimum_delta,
                    require_interval,
                    minimum_pairs,
                    allow_invalid,
                },
            )?;
            if cli.json {
                json(&decision)?;
            } else {
                println!("Gate: {}", if decision.passed { "PASS" } else { "FAIL" });
                for reason in &decision.reasons {
                    println!("- {reason}");
                }
            }
            Ok(if decision.passed { 0 } else { 1 })
        }
        Command::Export {
            experiment,
            format,
            output,
        } => {
            let store = existing(&root)?;
            let id = experiment_id(&experiment)?;
            let experiment = store.experiment(id)?;
            let trials = store.trials(id)?;
            verify(&store, &trials)?;
            let text = if format == "csv" {
                csv(&trials)?
            } else {
                serde_json::to_string_pretty(
                    &serde_json::json!({"schema_version":SCHEMA_VERSION,"comparison":comparison::compare(&experiment,&trials,None)?,"experiment":experiment,"trials":trials}),
                )? + "\n"
            };
            if let Some(path) = output {
                use std::io::Write;
                let mut file = std::fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(path)?;
                file.write_all(text.as_bytes())?;
                file.sync_all()?;
            } else {
                print!("{text}");
            }
            Ok(0)
        }
        Command::List => {
            let values = existing(&root)?.experiments()?;
            if cli.json {
                json(&values)?;
            } else {
                for value in values {
                    println!("{}\t{:?}\t{}", value.id, value.state, value.definition.name);
                }
            }
            Ok(0)
        }
        Command::Inspect { experiment, verify } => {
            let store = existing(&root)?;
            let id = experiment_id(&experiment)?;
            let experiment = store.experiment(id)?;
            let trials = store.trials(id)?;
            if verify {
                for trial in &trials {
                    for artifact in &trial.artifacts {
                        Evidence::read(store.root(), artifact)?;
                    }
                }
            }
            if cli.json {
                json(
                    &serde_json::json!({"experiment":experiment,"trials":trials,"artifacts_verified":verify}),
                )?;
            } else {
                println!(
                    "{}: {:?}; baseline {}",
                    id, experiment.state, experiment.repository.commit
                );
                for trial in trials {
                    println!(
                        "{}\t{}\t{}\t{}\t{:?}\t{:?}",
                        trial.id,
                        trial.task_id,
                        trial.variant_id,
                        trial.repetition,
                        trial.state,
                        trial.outcome
                    );
                }
                if verify {
                    println!("All referenced artifacts passed integrity checks");
                }
            }
            Ok(0)
        }
        Command::Trial { trial } => {
            let value = existing(&root)?.trial(trial_id(&trial)?)?;
            json(&value)?;
            Ok(0)
        }
        Command::Artifact { trial, selector } => {
            let store = existing(&root)?;
            let trial = store.trial(trial_id(&trial)?)?;
            let matches: Vec<_> = trial
                .artifacts
                .iter()
                .filter(|a| a.kind == selector || a.relative_path.ends_with(Path::new(&selector)))
                .collect();
            if matches.len() != 1 {
                return Err(Error::Configuration("artifact selector must match exactly one kind or relative path; inspect the trial for available paths".into()));
            }
            print!("{}", Evidence::read(store.root(), matches[0])?);
            Ok(0)
        }
    }
}
#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let cancel = Cancellation::default();
    let signal_cancel = cancel.clone();
    let signal = tokio::spawn(async move {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("install SIGTERM handler");
        tokio::select! {_=tokio::signal::ctrl_c()=>{},_=terminate.recv()=>{}}
        signal_cancel.cancel();
    });
    let result = execute(cli, &cancel).await;
    signal.abort();
    match result {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            if cancel.is_cancelled() {
                eprintln!("execution cancelled during preparation");
                return ExitCode::from(130);
            }
            eprintln!("{error}");
            ExitCode::from(match error {
                Error::Configuration(_) | Error::Parse { .. } | Error::NotFound(_) => 2,
                _ => 3,
            })
        }
    }
}
