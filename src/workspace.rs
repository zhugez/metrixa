use crate::{
    Error, Result,
    domain::*,
    runner::{Cancellation, ProcessRequest, Runner},
    security::Redactor,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::TempDir;

async fn git(
    runner: &Runner,
    cwd: &Path,
    args: Vec<String>,
    cancellation: &Cancellation,
) -> Result<String> {
    let mut safe = vec![
        "-c".into(),
        "core.hooksPath=/dev/null".into(),
        "-c".into(),
        "core.fsmonitor=false".into(),
        "-c".into(),
        "core.untrackedCache=false".into(),
        "--literal-pathspecs".into(),
    ];
    safe.extend(args);
    let output = runner
        .run(
            ProcessRequest {
                command: CommandSpec {
                    program: "git".into(),
                    args: safe,
                },
                cwd: cwd.into(),
                environment: BTreeMap::new(),
                stdin: None,
                timeout: Duration::from_secs(60),
                output_limit_bytes: 16_777_216,
                policy: ExecutionPolicy::Host { trusted: true },
            },
            cancellation,
        )
        .await?;
    if output.record.status != ExecutionStatus::Exited || output.record.exit_code != Some(0) {
        return Err(Error::Execution(format!(
            "Git operation failed ({:?}, exit {:?})",
            output.record.status, output.record.exit_code
        )));
    }
    Ok(output.stdout)
}

pub async fn snapshot(
    runner: &Runner,
    project: &Project,
    cancellation: &Cancellation,
) -> Result<RepositorySnapshot> {
    let commit = git(
        runner,
        &project.repository,
        vec![
            "rev-parse".into(),
            "--verify".into(),
            format!("{}^{{commit}}", project.reference),
        ],
        cancellation,
    )
    .await?
    .trim()
    .to_owned();
    if ![40, 64].contains(&commit.len()) || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Execution(
            "Git returned an invalid commit identity".into(),
        ));
    }
    let tree = git(
        runner,
        &project.repository,
        vec!["rev-parse".into(), format!("{commit}^{{tree}}")],
        cancellation,
    )
    .await?
    .trim()
    .into();
    let entries = git(
        runner,
        &project.repository,
        vec!["ls-tree".into(), "-r".into(), commit.clone()],
        cancellation,
    )
    .await?;
    if entries.lines().any(|line| line.starts_with("160000 ")) {
        return Err(Error::Configuration(
            "submodules are not supported in this release".into(),
        ));
    }
    let attributes = git(
        runner,
        &project.repository,
        vec![
            "ls-tree".into(),
            "-r".into(),
            "--name-only".into(),
            commit.clone(),
        ],
        cancellation,
    )
    .await?;
    for path in attributes
        .lines()
        .filter(|p| *p == ".gitattributes" || p.ends_with("/.gitattributes"))
    {
        let text = git(
            runner,
            &project.repository,
            vec!["show".into(), format!("{commit}:{path}")],
            cancellation,
        )
        .await?;
        if text.contains("filter=lfs") {
            return Err(Error::Configuration(
                "Git LFS baselines are not supported in this release".into(),
            ));
        }
    }
    let dirty = !git(
        runner,
        &project.repository,
        vec![
            "status".into(),
            "--porcelain".into(),
            "--untracked-files=no".into(),
        ],
        cancellation,
    )
    .await?
    .trim()
    .is_empty();
    Ok(RepositorySnapshot {
        source: project.repository.clone(),
        commit,
        tree,
        dirty,
    })
}

pub struct Workspace {
    worktree: TempDir,
    control: TempDir,
}
impl Workspace {
    pub async fn create(
        runner: &Runner,
        root: &Path,
        snapshot: &RepositorySnapshot,
        cancellation: &Cancellation,
    ) -> Result<Self> {
        fs::create_dir_all(root.join("workspaces"))?;
        fs::create_dir_all(root.join("controls"))?;
        let worktree = tempfile::Builder::new()
            .prefix("trial-")
            .tempdir_in(root.join("workspaces"))?;
        let control = tempfile::Builder::new()
            .prefix("git-")
            .tempdir_in(root.join("controls"))?;
        let source = snapshot
            .source
            .to_str()
            .ok_or_else(|| Error::Configuration("repository path must be UTF-8".into()))?;
        let destination = worktree
            .path()
            .to_str()
            .ok_or_else(|| Error::Configuration("workspace path must be UTF-8".into()))?;
        git(
            runner,
            root,
            vec![
                "clone".into(),
                "--no-hardlinks".into(),
                "--no-checkout".into(),
                "--".into(),
                source.into(),
                destination.into(),
            ],
            cancellation,
        )
        .await?;
        git(
            runner,
            worktree.path(),
            vec![
                "checkout".into(),
                "--detach".into(),
                "--force".into(),
                snapshot.commit.clone(),
            ],
            cancellation,
        )
        .await?;
        git(
            runner,
            worktree.path(),
            vec!["remote".into(), "remove".into(), "origin".into()],
            cancellation,
        )
        .await?;
        let destination = control
            .path()
            .to_str()
            .ok_or_else(|| Error::Configuration("control path must be UTF-8".into()))?;
        git(
            runner,
            root,
            vec![
                "clone".into(),
                "--bare".into(),
                "--no-hardlinks".into(),
                "--".into(),
                source.into(),
                destination.into(),
            ],
            cancellation,
        )
        .await?;
        let value = Self { worktree, control };
        value
            .control_git(
                runner,
                vec!["read-tree".into(), snapshot.commit.clone()],
                cancellation,
            )
            .await?;
        Ok(value)
    }
    pub fn path(&self) -> &Path {
        self.worktree.path()
    }
    async fn control_git(
        &self,
        runner: &Runner,
        args: Vec<String>,
        cancellation: &Cancellation,
    ) -> Result<String> {
        let mut options = vec![
            format!("--git-dir={}", self.control.path().display()),
            format!("--work-tree={}", self.path().display()),
            "-c".into(),
            "core.bare=false".into(),
        ];
        options.extend(args);
        git(runner, self.path(), options, cancellation).await
    }
    pub async fn checkpoint(
        &self,
        runner: &Runner,
        inputs: &[String],
        cancellation: &Cancellation,
    ) -> Result<String> {
        if !inputs.is_empty() {
            let mut args = vec!["add".into(), "--force".into(), "--".into()];
            for path in inputs {
                crate::config::validate_relative(path)?;
                args.push(path.clone());
            }
            self.control_git(runner, args, cancellation).await?;
        }
        Ok(self
            .control_git(runner, vec!["write-tree".into()], cancellation)
            .await?
            .trim()
            .into())
    }
    async fn check_patch_secrets(
        &self,
        runner: &Runner,
        commit: &str,
        redactor: &Redactor,
        cancellation: &Cancellation,
    ) -> Result<()> {
        if redactor.is_empty() {
            return Ok(());
        }
        let invalid = || {
            Error::Execution(
                "secret scan failed for changed files. Metrixa omitted the patch".into(),
            )
        };
        let changes = self
            .control_git(
                runner,
                vec![
                    "diff".into(),
                    "--cached".into(),
                    "--raw".into(),
                    "-z".into(),
                    "--no-abbrev".into(),
                    "--no-renames".into(),
                    "--no-ext-diff".into(),
                    "--no-textconv".into(),
                    commit.into(),
                    "--".into(),
                    ".".into(),
                ],
                cancellation,
            )
            .await?;
        let mut objects = BTreeSet::new();
        let mut entries = changes.split_terminator('\0');
        while let Some(header) = entries.next() {
            let path = entries.next().ok_or_else(invalid)?;
            if redactor.contains(path) {
                return Err(Error::SecretPatch);
            }
            let fields: Vec<_> = header.split_ascii_whitespace().collect();
            if fields.len() != 5 || !fields[0].starts_with(':') {
                return Err(invalid());
            }
            for object in &fields[2..4] {
                if ![40, 64].contains(&object.len())
                    || !object.bytes().all(|byte| byte.is_ascii_hexdigit())
                {
                    return Err(invalid());
                }
                if !object.bytes().all(|byte| byte == b'0') {
                    objects.insert((*object).to_owned());
                }
            }
        }
        if objects.is_empty() {
            return Ok(());
        }
        let input = objects
            .iter()
            .map(|object| format!("{object}\n"))
            .collect::<String>();
        let output = runner
            .run(
                ProcessRequest {
                    command: CommandSpec {
                        program: "git".into(),
                        args: vec![
                            format!("--git-dir={}", self.control.path().display()),
                            "cat-file".into(),
                            "--batch".into(),
                        ],
                    },
                    cwd: self.control.path().into(),
                    environment: BTreeMap::new(),
                    stdin: Some(input.into_bytes()),
                    timeout: Duration::from_secs(60),
                    output_limit_bytes: 16_777_216,
                    policy: ExecutionPolicy::Host { trusted: true },
                },
                cancellation,
            )
            .await?;
        if output.record.status != ExecutionStatus::Exited || output.record.exit_code != Some(0) {
            return Err(invalid());
        }
        let mut remaining = output.protocol_stdout.as_slice();
        for object in &objects {
            let newline = remaining
                .iter()
                .position(|byte| *byte == b'\n')
                .ok_or_else(invalid)?;
            let header = std::str::from_utf8(&remaining[..newline]).map_err(|_| invalid())?;
            let fields: Vec<_> = header.split_ascii_whitespace().collect();
            if fields.len() != 3 || fields[0] != object || fields[1] != "blob" {
                return Err(invalid());
            }
            let size: usize = fields[2].parse().map_err(|_| invalid())?;
            remaining = &remaining[newline + 1..];
            let content = remaining.get(..size).ok_or_else(invalid)?;
            if redactor.contains_bytes(content) {
                return Err(Error::SecretPatch);
            }
            remaining = remaining
                .get(size..)
                .and_then(|bytes| bytes.strip_prefix(b"\n"))
                .ok_or_else(invalid)?;
        }
        if !remaining.is_empty() {
            return Err(invalid());
        }
        Ok(())
    }
    pub async fn patch(
        &self,
        runner: &Runner,
        commit: &str,
        redactor: &Redactor,
        cancellation: &Cancellation,
    ) -> Result<String> {
        self.control_git(
            runner,
            vec!["add".into(), "--all".into(), "--".into(), ".".into()],
            cancellation,
        )
        .await?;
        self.check_patch_secrets(runner, commit, redactor, cancellation)
            .await?;
        let patch = self
            .control_git(
                runner,
                vec![
                    "diff".into(),
                    "--cached".into(),
                    "--binary".into(),
                    "--full-index".into(),
                    "--no-ext-diff".into(),
                    "--no-textconv".into(),
                    commit.into(),
                    "--".into(),
                    ".".into(),
                ],
                cancellation,
            )
            .await?;
        if redactor.contains(&patch) {
            return Err(Error::SecretPatch);
        }
        Ok(patch)
    }
    pub async fn apply_patch(
        &self,
        runner: &Runner,
        patch: &str,
        cancellation: &Cancellation,
    ) -> Result<()> {
        let args = vec![
            format!("--git-dir={}", self.control.path().display()),
            format!("--work-tree={}", self.path().display()),
            "apply".into(),
            "--binary".into(),
            "--whitespace=nowarn".into(),
            "-".into(),
        ];
        let output = runner
            .run(
                ProcessRequest {
                    command: CommandSpec {
                        program: "git".into(),
                        args,
                    },
                    cwd: self.path().into(),
                    environment: BTreeMap::new(),
                    stdin: Some(patch.as_bytes().to_vec()),
                    timeout: Duration::from_secs(60),
                    output_limit_bytes: 1_048_576,
                    policy: ExecutionPolicy::Host { trusted: true },
                },
                cancellation,
            )
            .await?;
        if output.record.status != ExecutionStatus::Exited || output.record.exit_code != Some(0) {
            return Err(Error::Execution(
                "produced patch could not be applied to the grading baseline".into(),
            ));
        }
        Ok(())
    }
    pub fn finish(self, retain: bool) -> Result<Option<PathBuf>> {
        self.control.close()?;
        if retain {
            Ok(Some(self.worktree.keep()))
        } else {
            self.worktree.close()?;
            Ok(None)
        }
    }
}
