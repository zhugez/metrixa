use crate::{
    Error, Result,
    config::{validate_id, validate_relative},
    domain::*,
};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

const DATABASE_SCHEMA: u32 = 1;

pub struct Store {
    connection: Connection,
    root: PathBuf,
}

impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        for path in [root.to_path_buf(), root.join("metrixa.sqlite3")] {
            if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(Error::Invariant(
                    "storage directory and database must not be symlinks".into(),
                ));
            }
        }
        fs::create_dir_all(root)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
        }
        let mut connection = Connection::open(root.join("metrixa.sqlite3"))?;
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        let found: u32 = connection.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if found > DATABASE_SCHEMA {
            return Err(Error::Schema {
                found,
                supported: DATABASE_SCHEMA,
            });
        }
        if found == 0 {
            let transaction = connection.transaction()?;
            transaction.execute_batch("CREATE TABLE experiments (
                id TEXT PRIMARY KEY NOT NULL, created_ms INTEGER NOT NULL,
                state TEXT NOT NULL, payload TEXT NOT NULL
            );
            CREATE TABLE trials (
                id TEXT PRIMARY KEY NOT NULL,
                experiment_id TEXT NOT NULL REFERENCES experiments(id),
                task_id TEXT NOT NULL, variant_id TEXT NOT NULL, repetition INTEGER NOT NULL CHECK(repetition >= 0),
                state TEXT NOT NULL, outcome TEXT, payload TEXT NOT NULL,
                UNIQUE(experiment_id, task_id, variant_id, repetition)
            );
            CREATE TABLE artifacts (
                trial_id TEXT NOT NULL REFERENCES trials(id), path TEXT NOT NULL,
                sha256 TEXT NOT NULL, bytes INTEGER NOT NULL CHECK(bytes >= 0),
                payload TEXT NOT NULL, PRIMARY KEY(trial_id,path)
            );
            CREATE INDEX trial_experiment ON trials(experiment_id);
            PRAGMA user_version = 1;")?;
            transaction.commit()?;
        }
        connection.pragma_update(None, "journal_mode", "WAL")?;
        Ok(Self {
            connection,
            root: root.canonicalize()?,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn insert_experiment(&self, experiment: &Experiment) -> Result<()> {
        if experiment.schema_version != SCHEMA_VERSION
            || experiment.state != ExperimentState::Planned
        {
            return Err(Error::Invariant(
                "new experiment must use the current schema and planned state".into(),
            ));
        }
        experiment.project.validate()?;
        experiment.definition.validate()?;
        experiment.suite.validate()?;
        if experiment.variants.len() != 2
            || !["baseline", "candidate"]
                .iter()
                .all(|id| experiment.variants.iter().any(|v| v.id == *id))
        {
            return Err(Error::Invariant(
                "experiment requires distinct baseline and candidate variants".into(),
            ));
        }
        for variant in &experiment.variants {
            variant.profile.validate()?;
            if crate::config::definition_hash(&variant.profile)? != variant.profile_sha256 {
                return Err(Error::Invariant(
                    "profile hash does not match recorded definition".into(),
                ));
            }
        }
        self.connection.execute(
            "INSERT INTO experiments(id,created_ms,state,payload) VALUES (?1,?2,?3,?4)",
            params![
                experiment.id.to_string(),
                sql_integer(experiment.created_unix_ms)?,
                enum_json(&experiment.state)?,
                serde_json::to_string(experiment)?
            ],
        )?;
        Ok(())
    }

    pub fn experiment(&self, id: ExperimentId) -> Result<Experiment> {
        let payload: String = self
            .connection
            .query_row(
                "SELECT payload FROM experiments WHERE id=?1",
                [id.to_string()],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("experiment {id}")))?;
        let value: Experiment = serde_json::from_str(&payload)?;
        if value.id != id || value.schema_version != SCHEMA_VERSION {
            return Err(Error::Invariant(
                "stored experiment identity or version mismatch".into(),
            ));
        }
        Ok(value)
    }

    pub fn experiments(&self) -> Result<Vec<Experiment>> {
        let mut statement = self
            .connection
            .prepare("SELECT payload FROM experiments ORDER BY created_ms,id")?;
        let rows = statement.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
    }

    pub fn transition_experiment(
        &self,
        id: ExperimentId,
        next: ExperimentState,
        diagnostic: Option<String>,
    ) -> Result<()> {
        let mut value = self.experiment(id)?;
        if !value.state.permits(next) {
            return Err(Error::Invariant(format!(
                "invalid experiment transition {:?} -> {next:?}",
                value.state
            )));
        }
        let previous = enum_json(&value.state)?;
        value.state = next;
        value.diagnostic = diagnostic;
        let updated = self.connection.execute(
            "UPDATE experiments SET state=?1,payload=?2 WHERE id=?3 AND state=?4",
            params![
                enum_json(&next)?,
                serde_json::to_string(&value)?,
                id.to_string(),
                previous
            ],
        )?;
        if updated != 1 {
            return Err(Error::Invariant("concurrent experiment transition".into()));
        }
        Ok(())
    }

    pub fn insert_trial(&mut self, trial: &Trial) -> Result<()> {
        trial.validate()?;
        if trial.state != TrialState::Planned
            || trial.execution.is_some()
            || !trial.artifacts.is_empty()
            || !trial.evaluations.is_empty()
            || !trial.metrics.is_empty()
        {
            return Err(Error::Invariant(
                "new trial must be planned without execution evidence".into(),
            ));
        }
        let experiment = self.experiment(trial.experiment_id)?;
        if !matches!(
            experiment.state,
            ExperimentState::Planned | ExperimentState::Running
        ) || !experiment.suite.tasks.iter().any(|t| t.id == trial.task_id)
            || !experiment.variants.iter().any(|v| v.id == trial.variant_id)
            || trial.repetition >= experiment.definition.repeats
        {
            return Err(Error::Invariant(
                "trial does not match its experiment definitions".into(),
            ));
        }
        self.connection.execute("INSERT INTO trials(id,experiment_id,task_id,variant_id,repetition,state,outcome,payload) VALUES (?1,?2,?3,?4,?5,?6,NULL,?7)", params![
            trial.id.to_string(), trial.experiment_id.to_string(), trial.task_id, trial.variant_id, trial.repetition,
            enum_json(&trial.state)?, serde_json::to_string(trial)?
        ])?;
        Ok(())
    }

    pub fn trial(&self, id: TrialId) -> Result<Trial> {
        let payload: String = self
            .connection
            .query_row(
                "SELECT payload FROM trials WHERE id=?1",
                [id.to_string()],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("trial {id}")))?;
        let value: Trial = serde_json::from_str(&payload)?;
        value.validate()?;
        if value.id != id {
            return Err(Error::Invariant("stored trial identity mismatch".into()));
        }
        Ok(value)
    }

    pub fn trials(&self, id: ExperimentId) -> Result<Vec<Trial>> {
        self.experiment(id)?;
        let mut statement = self.connection.prepare("SELECT payload FROM trials WHERE experiment_id=?1 ORDER BY task_id,repetition,variant_id")?;
        let rows = statement.query_map([id.to_string()], |r| r.get::<_, String>(0))?;
        rows.map(|row| {
            let trial: Trial = serde_json::from_str(&row?)?;
            trial.validate()?;
            Ok(trial)
        })
        .collect()
    }

    pub fn save_trial(&mut self, trial: &Trial) -> Result<()> {
        trial.validate()?;
        let old = self.trial(trial.id)?;
        if old == *trial {
            return Ok(());
        }
        if old.state == TrialState::Completed
            || old.experiment_id != trial.experiment_id
            || old.task_id != trial.task_id
            || old.variant_id != trial.variant_id
            || old.repetition != trial.repetition
            || (old.state != trial.state && !old.state.permits(trial.state))
        {
            return Err(Error::Invariant(
                "trial identity, terminal record or lifecycle cannot be overwritten".into(),
            ));
        }
        for artifact in &trial.artifacts {
            validate_id(&artifact.kind)?;
            validate_relative(
                artifact
                    .relative_path
                    .to_str()
                    .ok_or_else(|| Error::Invariant("artifact path must be UTF-8".into()))?,
            )?;
            if artifact.sha256.len() != 64
                || !artifact.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(Error::Invariant("artifact requires a SHA-256 hash".into()));
            }
        }
        let transaction = self.connection.transaction()?;
        let updated = transaction.execute(
            "UPDATE trials SET state=?1,outcome=?2,payload=?3 WHERE id=?4 AND payload=?5",
            params![
                enum_json(&trial.state)?,
                trial.outcome.map(|o| enum_json(&o)).transpose()?,
                serde_json::to_string(trial)?,
                trial.id.to_string(),
                serde_json::to_string(&old)?
            ],
        )?;
        if updated != 1 {
            return Err(Error::Invariant("concurrent trial update".into()));
        }
        transaction.execute(
            "DELETE FROM artifacts WHERE trial_id=?1",
            [trial.id.to_string()],
        )?;
        for artifact in &trial.artifacts {
            transaction.execute(
                "INSERT INTO artifacts(trial_id,path,sha256,bytes,payload) VALUES (?1,?2,?3,?4,?5)",
                params![
                    trial.id.to_string(),
                    artifact.relative_path.to_string_lossy(),
                    artifact.sha256,
                    sql_integer(artifact.bytes)?,
                    serde_json::to_string(artifact)?
                ],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }
}

fn sql_integer(value: u64) -> Result<i64> {
    i64::try_from(value).map_err(|_| Error::Invariant("value exceeds SQLite integer range".into()))
}

fn enum_json(value: &impl serde::Serialize) -> Result<String> {
    Ok(serde_json::to_value(value)?
        .as_str()
        .ok_or_else(|| Error::Invariant("state must serialize as a string".into()))?
        .to_owned())
}
