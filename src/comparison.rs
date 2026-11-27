use crate::{Error, Result, domain::*};
use serde::Serialize;
use std::collections::BTreeMap;
const BOOTSTRAPS: usize = 2000;
#[derive(Debug, Serialize)]
pub struct MetricDelta {
    pub unit: String,
    pub pairs: usize,
    pub missing_pairs: usize,
    pub tasks: usize,
    pub estimate: Option<Estimate>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub comparison: Comparison,
    pub complete: bool,
    pub bootstrap_samples: usize,
    pub seed: u64,
    pub metrics: BTreeMap<String, MetricDelta>,
    pub pass_at_k: Option<BTreeMap<String, Metric>>,
}
#[derive(Debug, Serialize)]
pub struct GateDecision {
    pub passed: bool,
    pub reasons: Vec<String>,
    pub policy: RegressionGate,
}
fn random(state: &mut u64, bound: usize) -> usize {
    let bound = bound as u64;
    let limit = u64::MAX - u64::MAX % bound;
    loop {
        *state = state.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = *state;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^= x >> 31;
        if x < limit {
            return (x % bound) as usize;
        }
    }
}
fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}
fn estimate(groups: &BTreeMap<String, Vec<f64>>, seed: u64) -> Option<Estimate> {
    if groups.is_empty() {
        return None;
    }
    let values: Vec<_> = groups.values().map(|v| mean(v)).collect();
    let value = mean(&values);
    if values.len() < 2 {
        return Some(Estimate {
            value,
            lower: None,
            upper: None,
            unavailable_reason: Some(
                "task-generalization interval requires at least two observed tasks".into(),
            ),
        });
    }
    let mut state = seed;
    let mut draws = Vec::with_capacity(BOOTSTRAPS);
    for _ in 0..BOOTSTRAPS {
        let sum = (0..values.len())
            .map(|_| values[random(&mut state, values.len())])
            .sum::<f64>();
        draws.push(sum / values.len() as f64);
    }
    draws.sort_by(f64::total_cmp);
    Some(Estimate {
        value,
        lower: Some(draws[(BOOTSTRAPS - 1) * 25 / 1000]),
        upper: Some(draws[(BOOTSTRAPS - 1) * 975 / 1000]),
        unavailable_reason: None,
    })
}
fn valid(trial: &Trial, task: &Task) -> bool {
    if trial.state != TrialState::Completed
        || !matches!(
            trial.outcome,
            Some(TrialOutcome::Passed | TrialOutcome::Failed)
        )
        || !matches!(trial.execution.as_ref(),Some(e) if e.status==ExecutionStatus::Exited && e.exit_code==Some(0))
        || trial.evaluations.len() != task.evaluators.len()
    {
        return false;
    }
    let mut failed = false;
    for evaluator in &task.evaluators {
        let matching: Vec<_> = trial
            .evaluations
            .iter()
            .filter(|e| e.evaluator_id == evaluator.id)
            .collect();
        if matching.len() != 1 {
            return false;
        }
        let result = matching[0];
        if result.execution.status != ExecutionStatus::Exited {
            return false;
        }
        match (result.outcome, result.execution.exit_code) {
            (TrialOutcome::Passed, Some(code)) if evaluator.success_codes.contains(&code) => {}
            (TrialOutcome::Failed, Some(code)) if evaluator.failure_codes.contains(&code) => {
                failed = true
            }
            _ => return false,
        }
    }
    trial.outcome
        == Some(if failed {
            TrialOutcome::Failed
        } else {
            TrialOutcome::Passed
        })
}
fn measurement(trial: &Trial, name: &str, unit: &str) -> Option<f64> {
    let mut values = trial.metrics.iter().filter(|m| m.name == name);
    let metric = values.next()?;
    if values.next().is_some() || metric.unit != unit || metric.validate().is_err() {
        return None;
    }
    metric.value
}
pub fn compare(experiment: &Experiment, trials: &[Trial], k: Option<u32>) -> Result<Report> {
    let tasks: BTreeMap<_, _> = experiment
        .suite
        .tasks
        .iter()
        .map(|t| (t.id.as_str(), t))
        .collect();
    let mut coordinates = BTreeMap::new();
    let mut invalid = 0;
    for trial in trials {
        let task = tasks
            .get(trial.task_id.as_str())
            .ok_or_else(|| Error::Invariant("trial references an unknown task".into()))?;
        if trial.experiment_id != experiment.id
            || !["baseline", "candidate"].contains(&trial.variant_id.as_str())
            || trial.repetition >= experiment.definition.repeats
            || coordinates
                .insert(
                    (
                        trial.task_id.as_str(),
                        trial.repetition,
                        trial.variant_id.as_str(),
                    ),
                    trial,
                )
                .is_some()
        {
            return Err(Error::Invariant(
                "trial identities do not form a unique experiment sample".into(),
            ));
        }
        if !valid(trial, task) {
            invalid += 1;
        }
    }
    let expected = experiment.suite.tasks.len() * experiment.definition.repeats as usize * 2;
    let missing = expected.saturating_sub(trials.len());
    let complete = experiment.state == ExperimentState::Completed
        && missing == 0
        && trials.iter().all(|t| t.state == TrialState::Completed);
    let specifications = [
        ("agent_duration", "ms"),
        ("input_tokens", "tokens"),
        ("output_tokens", "tokens"),
        ("cache_read_tokens", "tokens"),
        ("cache_write_tokens", "tokens"),
        ("total_tokens", "tokens"),
        ("cost", "USD"),
        ("tool_calls", "calls"),
    ];
    let mut metric_groups: BTreeMap<&str, BTreeMap<String, Vec<f64>>> = specifications
        .iter()
        .map(|(name, _)| (*name, BTreeMap::new()))
        .collect();
    let mut baseline = BTreeMap::<String, Vec<f64>>::new();
    let mut candidate = baseline.clone();
    let mut differences = baseline.clone();
    let mut pairs = 0;
    for task in &experiment.suite.tasks {
        for repetition in 0..experiment.definition.repeats {
            let (Some(b), Some(c)) = (
                coordinates.get(&(task.id.as_str(), repetition, "baseline")),
                coordinates.get(&(task.id.as_str(), repetition, "candidate")),
            ) else {
                continue;
            };
            if !valid(b, task) || !valid(c, task) {
                continue;
            }
            pairs += 1;
            let bv = f64::from(b.outcome == Some(TrialOutcome::Passed));
            let cv = f64::from(c.outcome == Some(TrialOutcome::Passed));
            baseline.entry(task.id.clone()).or_default().push(bv);
            candidate.entry(task.id.clone()).or_default().push(cv);
            differences
                .entry(task.id.clone())
                .or_default()
                .push(cv - bv);
            for (name, unit) in specifications {
                if let (Some(bv), Some(cv)) =
                    (measurement(b, name, unit), measurement(c, name, unit))
                {
                    metric_groups
                        .get_mut(name)
                        .expect("known metric")
                        .entry(task.id.clone())
                        .or_default()
                        .push(cv - bv);
                }
            }
        }
    }
    let mut warnings=vec!["Estimates describe the observed task distribution; external-provider randomness and benchmark contamination are not controlled.".into(),"95% percentile intervals resample whole tasks with replacement and preserve observed repetitions. They are not trial-level binomial intervals.".into()];
    if invalid > 0 || missing > 0 {
        warnings.push(format!("Excluded invalid/incomplete trials: {invalid}; missing trials: {missing}. Paired estimates use only valid matched observations."));
    }
    if !complete {
        warnings.push("Experiment is incomplete or interrupted; gates reject it.".into());
    }
    let correctness = estimate(&differences, experiment.definition.seed);
    if matches!(correctness.as_ref(),Some(e) if e.lower.is_some() && e.lower==e.upper) {
        warnings.push("Correctness bootstrap is degenerate: all observed task deltas coincide. A point interval does not prove absence of uncertainty.".into());
    }
    let metrics = specifications
        .iter()
        .map(|(name, unit)| {
            let groups = &metric_groups[name];
            let count = groups.values().map(Vec::len).sum();
            (
                (*name).into(),
                MetricDelta {
                    unit: (*unit).into(),
                    pairs: count,
                    missing_pairs: pairs - count,
                    tasks: groups.len(),
                    estimate: estimate(groups, experiment.definition.seed),
                },
            )
        })
        .collect::<BTreeMap<_, _>>();
    let comparison = Comparison {
        experiment_id: experiment.id,
        valid_pairs: pairs,
        invalid_trials: invalid,
        missing_trials: missing,
        task_count: differences.len(),
        baseline_pass_rate: estimate(&baseline, experiment.definition.seed).map(|e| e.value),
        candidate_pass_rate: estimate(&candidate, experiment.definition.seed).map(|e| e.value),
        correctness_delta: correctness,
        runtime_delta_ms: metrics["agent_duration"].estimate.clone(),
        warnings,
    };
    let pass_at_k = if let Some(k) = k {
        if k == 0 {
            return Err(Error::Configuration(
                "pass@k requires k greater than zero".into(),
            ));
        }
        let mut results = BTreeMap::new();
        for variant in &experiment.variants {
            let reason = if !complete || invalid > 0 || missing > 0 {
                Some("pass@k requires a complete valid experiment")
            } else if variant.profile.sampling != SamplingProtocol::Independent
                || matches!(variant.profile.agent, AgentConfig::Mock { .. })
                || variant.profile.external_state.is_some()
            {
                Some(
                    "independent exchangeable attempts must be explicitly declared; mocks and declared external state are ineligible",
                )
            } else if k > experiment.definition.repeats {
                Some("pass@k requires n >= k attempts per task")
            } else {
                None
            };
            let value = if reason.is_none() {
                Some(
                    experiment
                        .suite
                        .tasks
                        .iter()
                        .map(|task| {
                            let successes = trials
                                .iter()
                                .filter(|t| {
                                    t.task_id == task.id
                                        && t.variant_id == variant.id
                                        && t.outcome == Some(TrialOutcome::Passed)
                                })
                                .count() as u32;
                            pass_probability(experiment.definition.repeats, successes, k)
                        })
                        .sum::<f64>()
                        / experiment.suite.tasks.len() as f64,
                )
            } else {
                None
            };
            results.insert(variant.id.clone(),crate::adapter::metric(&format!("pass_at_{k}"),"probability",value,"metrixa.exchangeable_attempts","task mean of 1 - C(n-c,k)/C(n,k); conditional on the declared independence and exchangeability assumptions",reason.unwrap_or("unavailable")));
        }
        Some(results)
    } else {
        None
    };
    Ok(Report {
        comparison,
        complete,
        bootstrap_samples: BOOTSTRAPS,
        seed: experiment.definition.seed,
        metrics,
        pass_at_k,
    })
}
pub fn pass_probability(n: u32, c: u32, k: u32) -> f64 {
    if k == 0 || k > n || c > n {
        return f64::NAN;
    }
    if n - c < k {
        return 1.0;
    }
    1.0 - (0..k)
        .map(|i| (n - c - i) as f64 / (n - i) as f64)
        .product::<f64>()
}
pub fn gate(report: &Report, policy: RegressionGate) -> Result<GateDecision> {
    policy.validate()?;
    let comparison = &report.comparison;
    let mut reasons = vec![];
    if !report.complete {
        reasons.push("experiment is incomplete or interrupted".into());
    }
    if !policy.allow_invalid && (comparison.invalid_trials > 0 || comparison.missing_trials > 0) {
        reasons.push("invalid or missing trials are present".into());
    }
    if comparison.valid_pairs < policy.minimum_pairs {
        reasons.push(format!(
            "need at least {} valid pairs; observed {}",
            policy.minimum_pairs, comparison.valid_pairs
        ));
    }
    match &comparison.correctness_delta {
        None => reasons.push("correctness delta is unavailable".into()),
        Some(estimate) => {
            let value = if policy.require_interval {
                estimate.lower
            } else {
                Some(estimate.value)
            };
            match value {
                Some(value) if value >= policy.minimum_delta => {}
                Some(value) => reasons.push(format!(
                    "correctness delta {value:.6} is below required {:.6}",
                    policy.minimum_delta
                )),
                None => reasons.push("required task interval is unavailable".into()),
            }
        }
    }
    Ok(GateDecision {
        passed: reasons.is_empty(),
        reasons,
        policy,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_statistics_and_exchangeable_attempt_formula() {
        assert_eq!(pass_probability(4, 0, 2), 0.0);
        assert_eq!(pass_probability(4, 4, 2), 1.0);
        assert!((pass_probability(4, 1, 2) - 0.5).abs() < 1e-12);
        assert!(pass_probability(1, 1, 2).is_nan());
        let one = BTreeMap::from([("a".into(), vec![1.0; 10])]);
        let result = estimate(&one, 42).unwrap();
        assert_eq!(result.value, 1.0);
        assert!(result.lower.is_none());
        let groups = BTreeMap::from([("a".into(), vec![1.0; 10]), ("b".into(), vec![-1.0])]);
        let result = estimate(&groups, 42).unwrap();
        assert_eq!(result.value, 0.0);
        assert_eq!(result.lower, Some(-1.0));
        assert_eq!(result.upper, Some(1.0));
        assert_eq!(result.lower, estimate(&groups, 42).unwrap().lower);
    }
}
