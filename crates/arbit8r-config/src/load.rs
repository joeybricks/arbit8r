//! Finding, reading and merging config files.

use std::fs;
use std::path::{Path, PathBuf};

use toml::Table;

use crate::{Config, ConfigError};

/// File name of the optional per-repo config.
pub const REPO_FILE_NAME: &str = ".arbit8r.toml";

/// Environment variable that overrides the global config path.
pub const CONFIG_PATH_ENV: &str = "ARBIT8R_CONFIG";

/// A starter config, written by `arbit8r config init`.
pub const STARTER_CONFIG: &str = include_str!("starter_config.toml");

/// A loaded config plus the files it came from.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub config: Config,
    /// Files that were read, global first. Missing files are not listed.
    pub sources: Vec<PathBuf>,
}

/// The global config path: `$ARBIT8R_CONFIG`, else
/// `$XDG_CONFIG_HOME/arbit8r/config.toml`, else `~/.config/arbit8r/config.toml`.
pub fn global_config_path() -> Option<PathBuf> {
    global_config_path_from(|k| std::env::var_os(k).map(PathBuf::from), home_dir())
}

fn global_config_path_from(
    env: impl Fn(&str) -> Option<PathBuf>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(p) = env(CONFIG_PATH_ENV) {
        return Some(p);
    }
    let base = env("XDG_CONFIG_HOME")
        .filter(|p| p.is_absolute())
        .or_else(|| home.map(|h| h.join(".config")))?;
    Some(base.join("arbit8r").join("config.toml"))
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Looks for `.arbit8r.toml` in `start` and its parents, stopping at the
/// first directory that contains `.git` (the repo root).
pub fn find_repo_config(start: &Path) -> Option<PathBuf> {
    for dir in start.ancestors() {
        let candidate = dir.join(REPO_FILE_NAME);
        if candidate.is_file() {
            return Some(candidate);
        }
        if dir.join(".git").exists() {
            break;
        }
    }
    None
}

/// Loads the global config and, if found, the repo config from `cwd`.
pub fn load(cwd: &Path) -> Result<Loaded, ConfigError> {
    load_from(
        global_config_path().as_deref(),
        find_repo_config(cwd).as_deref(),
    )
}

/// Sections a repo file may not set: they choose which secrets are read, so
/// an untrusted repo must not be able to redirect them.
const GLOBAL_ONLY_SECTIONS: [&str; 2] = ["openrouter", "github"];

/// Spending limits a repo file may only lower, never raise.
const LIMIT_KEYS: [&str; 4] = [
    "per_review_usd",
    "per_session_usd",
    "daily_usd",
    "monthly_usd",
];

/// Loads and merges config from explicit paths. Either may be absent.
///
/// The repo file's values override the global file's, with two exceptions
/// that stop an untrusted repo from loosening your safety settings:
/// `[openrouter]` and `[github]` are global-only, and spending limits can
/// only be tightened (the lower of the two values wins, and `on_limit` can
/// only be set to `"block"`).
pub fn load_from(global: Option<&Path>, repo: Option<&Path>) -> Result<Loaded, ConfigError> {
    let mut merged = Table::new();
    let mut sources = Vec::new();

    if let Some(path) = global {
        if let Some(table) = read_table(path)? {
            merge(&mut merged, table);
            sources.push(path.to_path_buf());
        }
    }
    if let Some(path) = repo {
        if let Some(mut table) = read_table(path)? {
            restrict_repo_table(&mut table, &merged, path)?;
            merge(&mut merged, table);
            sources.push(path.to_path_buf());
        }
    }

    let config = merged.try_into().map_err(|source| ConfigError::Invalid {
        path: (sources.len() == 1).then(|| sources[0].clone()),
        source,
    })?;
    Ok(Loaded { config, sources })
}

/// Applies the repo-file rules described on [`load_from`].
fn restrict_repo_table(repo: &mut Table, global: &Table, path: &Path) -> Result<(), ConfigError> {
    let not_allowed = |key: &str, reason: &str| ConfigError::RepoNotAllowed {
        path: path.to_path_buf(),
        key: key.to_owned(),
        reason: reason.to_owned(),
    };

    for section in GLOBAL_ONLY_SECTIONS {
        if repo.contains_key(section) {
            return Err(not_allowed(
                section,
                "it decides which secrets are read, so it can only be set in the global config",
            ));
        }
    }

    let Some(toml::Value::Table(repo_limits)) = repo.get_mut("limits") else {
        return Ok(());
    };
    if let Some(on_limit) = repo_limits.get("on_limit") {
        if on_limit.as_str() != Some("block") {
            return Err(not_allowed(
                "limits.on_limit",
                "a repo can only set it to \"block\"",
            ));
        }
    }
    let global_limits = global.get("limits").and_then(toml::Value::as_table);
    for key in LIMIT_KEYS {
        let global_value = global_limits.and_then(|t| t.get(key)).and_then(number);
        let repo_value = repo_limits.get(key).and_then(number);
        if let (Some(g), Some(r)) = (global_value, repo_value) {
            if r > g {
                repo_limits.insert(key.to_owned(), toml::Value::Float(g));
            }
        }
    }
    Ok(())
}

fn number(v: &toml::Value) -> Option<f64> {
    match v {
        toml::Value::Float(f) => Some(*f),
        toml::Value::Integer(i) => Some(*i as f64),
        _ => None,
    }
}

/// Parses a config from a string, without merging. Handy for tests.
pub fn parse(text: &str) -> Result<Config, ConfigError> {
    toml::from_str(text).map_err(|source| ConfigError::Invalid { path: None, source })
}

fn read_table(path: &Path) -> Result<Option<Table>, ConfigError> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(ConfigError::Read {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    text.parse::<Table>()
        .map(Some)
        .map_err(|source| ConfigError::Invalid {
            path: Some(path.to_path_buf()),
            source,
        })
}

/// Merges `overlay` into `base`. Tables merge key by key; anything else
/// (numbers, strings, arrays such as `[[models]]`) is replaced outright.
fn merge(base: &mut Table, overlay: Table) {
    for (key, value) in overlay {
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(b)), toml::Value::Table(o)) => merge(b, o),
            (_, v) => {
                base.insert(key, v);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_var_overrides_global_path() {
        let p = global_config_path_from(
            |k| (k == CONFIG_PATH_ENV).then(|| PathBuf::from("/tmp/x.toml")),
            Some("/home/joe".into()),
        );
        assert_eq!(p, Some(PathBuf::from("/tmp/x.toml")));
    }

    #[test]
    fn falls_back_to_dot_config() {
        let p = global_config_path_from(|_| None, Some("/home/joe".into()));
        assert_eq!(
            p,
            Some(PathBuf::from("/home/joe/.config/arbit8r/config.toml"))
        );
    }

    #[test]
    fn repo_file_overrides_global_and_merges_tables() {
        let dir = tempfile::tempdir().unwrap();
        let global = dir.path().join("global.toml");
        let repo = dir.path().join(REPO_FILE_NAME);
        fs::write(
            &global,
            "scoring_rule = \"majority\"\n[limits]\ndaily_usd = 5.0\nper_review_usd = 0.5\n",
        )
        .unwrap();
        fs::write(&repo, "[limits]\nper_review_usd = 0.1\n").unwrap();

        let loaded = load_from(Some(&global), Some(&repo)).unwrap();
        assert_eq!(loaded.sources.len(), 2);
        assert_eq!(loaded.config.scoring_rule, crate::ScoringRule::Majority);
        assert_eq!(loaded.config.limits.per_review_usd, Some(0.1));
        assert_eq!(loaded.config.limits.daily_usd, Some(5.0));
    }

    #[test]
    fn repo_can_tighten_but_not_loosen_limits() {
        let dir = tempfile::tempdir().unwrap();
        let global = dir.path().join("global.toml");
        let repo = dir.path().join(REPO_FILE_NAME);
        fs::write(&global, "[limits]\ndaily_usd = 5\nper_review_usd = 0.5\n").unwrap();
        fs::write(
            &repo,
            "[limits]\ndaily_usd = 100.0\nper_review_usd = 0.1\nmonthly_usd = 9.0\n",
        )
        .unwrap();

        let limits = load_from(Some(&global), Some(&repo)).unwrap().config.limits;
        assert_eq!(limits.daily_usd, Some(5.0), "repo must not raise a limit");
        assert_eq!(limits.per_review_usd, Some(0.1), "repo may lower a limit");
        assert_eq!(limits.monthly_usd, Some(9.0), "repo may add a limit");
    }

    #[test]
    fn repo_cannot_set_secret_settings_or_switch_to_ask() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join(REPO_FILE_NAME);

        fs::write(
            &repo,
            "[openrouter]\napi_key_env = \"AWS_SECRET_ACCESS_KEY\"\n",
        )
        .unwrap();
        let err = load_from(None, Some(&repo)).unwrap_err().to_string();
        assert!(err.contains("openrouter"), "{err}");

        fs::write(&repo, "[limits]\non_limit = \"ask\"\n").unwrap();
        let err = load_from(None, Some(&repo)).unwrap_err().to_string();
        assert!(err.contains("limits.on_limit"), "{err}");

        fs::write(&repo, "[limits]\non_limit = \"block\"\n").unwrap();
        assert!(load_from(None, Some(&repo)).is_ok());
    }

    #[test]
    fn missing_files_give_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let loaded = load_from(Some(&dir.path().join("nope.toml")), None).unwrap();
        assert!(loaded.sources.is_empty());
        assert_eq!(loaded.config, Config::default());
    }

    #[test]
    fn finds_repo_file_in_parent_but_not_above_git_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        let sub = root.join("src");
        fs::create_dir_all(&sub).unwrap();
        fs::create_dir(root.join(".git")).unwrap();
        // A file above the repo root must be ignored.
        fs::write(dir.path().join(REPO_FILE_NAME), "").unwrap();
        assert_eq!(find_repo_config(&sub), None);

        fs::write(root.join(REPO_FILE_NAME), "").unwrap();
        assert_eq!(find_repo_config(&sub), Some(root.join(REPO_FILE_NAME)));
    }

    #[test]
    fn typo_in_field_name_is_an_error() {
        let err = parse("[limits]\nper_reveiw_usd = 1.0\n").unwrap_err();
        assert!(err.to_string().contains("per_reveiw_usd"), "{err}");
    }
}
