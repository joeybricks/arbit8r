//! Configuration loading, validation and API key access for arbit8r.
//!
//! - [`load`] finds and merges the global config and an optional repo file.
//! - [`validate`] reports problems that parse fine but are still wrong.
//! - [`openrouter_key`] finds the API key in the environment or keychain.

use std::path::PathBuf;

mod load;
mod model;
mod secrets;
mod validate;

pub use load::{
    CONFIG_PATH_ENV, Loaded, REPO_FILE_NAME, STARTER_CONFIG, find_repo_config, global_config_path,
    load, load_from, parse,
};
pub use model::{
    Config, GithubSettings, Limits, Mode, ModelConfig, OnLimit, OpenRouterSettings, ScoringRule,
};
pub use secrets::{
    KEYCHAIN_SERVICE, KeySource, Keychain, OPENROUTER_KEY_NAME, Secret, SecretStore, openrouter_key,
};
pub use validate::{Issue, Severity, validate};

/// Everything that can go wrong in this crate.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// A config file exists but could not be read.
    #[error("could not read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// A config file is not valid TOML, or has the wrong shape.
    #[error("invalid config{}: {source}", path.as_ref().map(|p| format!(" in {}", p.display())).unwrap_or_default())]
    Invalid {
        path: Option<PathBuf>,
        #[source]
        source: toml::de::Error,
    },

    /// A repo `.arbit8r.toml` tried to set something only the global
    /// config may set.
    #[error("{key} is not allowed in {path}: {reason}")]
    RepoNotAllowed {
        path: PathBuf,
        key: String,
        reason: String,
    },

    /// The system keychain refused or failed.
    #[error("system keychain error: {0}")]
    Keychain(#[source] keyring::Error),
}
