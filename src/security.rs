use crate::{Error, Result, config::validate_relative};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Default)]
pub struct Redactor {
    secrets: Vec<String>,
}
impl Redactor {
    pub fn new(values: impl IntoIterator<Item = String>) -> Self {
        let mut secrets: Vec<_> = values.into_iter().filter(|v| !v.is_empty()).collect();
        let escaped: Vec<_> = secrets
            .iter()
            .filter_map(|value| serde_json::to_string(value).ok())
            .map(|value| value[1..value.len() - 1].to_string())
            .collect();
        secrets.extend(escaped);
        secrets.sort_by_key(|v| std::cmp::Reverse(v.len()));
        secrets.dedup();
        Self { secrets }
    }
    pub fn contains(&self, input: &str) -> bool {
        self.secrets.iter().any(|secret| input.contains(secret))
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.secrets.is_empty()
    }
    pub(crate) fn contains_bytes(&self, input: &[u8]) -> bool {
        self.secrets.iter().any(|secret| {
            input
                .windows(secret.len())
                .any(|bytes| bytes == secret.as_bytes())
        })
    }
    pub fn text(&self, input: &str) -> String {
        let mut output = input.to_owned();
        for secret in &self.secrets {
            output = output.replace(secret, "[REDACTED]");
        }
        output
    }
    pub fn output(&self, bytes: &[u8], truncated: bool, limit: usize) -> String {
        let mut output = String::from_utf8_lossy(bytes).into_owned();
        if truncated {
            let cut = self
                .secrets
                .iter()
                .flat_map(|s| s.char_indices().skip(1).map(move |(i, _)| &s[..i]))
                .filter(|prefix| output.ends_with(prefix))
                .map(str::len)
                .max()
                .unwrap_or(0);
            if cut > 0 {
                output.truncate(output.len() - cut);
                output.push_str("[REDACTED]");
            }
        }
        let mut result = self.text(&output);
        if result.len() > limit {
            let mut end = limit;
            while !result.is_char_boundary(end) {
                end -= 1;
            }
            result.truncate(end);
        }
        result
    }
}

pub fn forwarded_environment(names: &[String]) -> Result<BTreeMap<String, String>> {
    names
        .iter()
        .map(|name| {
            std::env::var(name).map(|v| (name.clone(), v)).map_err(|_| {
                Error::Configuration(format!(
                    "required environment variable is missing or not Unicode: {name}"
                ))
            })
        })
        .collect()
}

pub fn safe_path(root: &Path, relative: &str, create_parents: bool) -> Result<PathBuf> {
    validate_relative(relative)?;
    let mut current = root.canonicalize()?;
    let parts: Vec<_> = Path::new(relative).components().collect();
    for (index, part) in parts.iter().enumerate() {
        current.push(part.as_os_str());
        match fs::symlink_metadata(&current) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink()
                    || (!metadata.is_dir() && index + 1 < parts.len())
                {
                    return Err(Error::Execution(
                        "workspace path crosses a symlink or non-directory".into(),
                    ));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if create_parents
                    && index + 1 < parts.len()
                    && let Err(error) = fs::create_dir(&current)
                    && (error.kind() != std::io::ErrorKind::AlreadyExists
                        || !fs::symlink_metadata(&current)?.is_dir())
                {
                    return Err(error.into());
                }
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(current)
}

pub fn write_workspace_file(root: &Path, relative: &str, content: &[u8]) -> Result<()> {
    let path = safe_path(root, relative, true)?;
    fs::write(path, content)?;
    Ok(())
}
