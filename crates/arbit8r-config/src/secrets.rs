//! Finding API keys without ever storing them in the config file.
//!
//! A key is looked up in two places, in order:
//! 1. the environment variable named in the config (`OPENROUTER_API_KEY` by
//!    default), then
//! 2. the operating system's keychain (macOS Keychain, Windows Credential
//!    Manager, Linux kernel keyring), under the service name `arbit8r`.
//!
//! The keychain sits behind the [`SecretStore`] trait so tests can use an
//! in-memory store instead of touching the real keychain.

use std::fmt;

use crate::ConfigError;

/// Keychain service name all arbit8r secrets are stored under.
pub const KEYCHAIN_SERVICE: &str = "arbit8r";

/// Keychain entry name for the OpenRouter API key.
pub const OPENROUTER_KEY_NAME: &str = "openrouter-api-key";

/// A secret string that never prints itself. `{:?}` and `{}` show a masked
/// form, so a key cannot leak into logs by accident.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The real value. Call this only where the key is actually sent.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Something safe to show, such as `sk-o…1a2b`.
    pub fn masked(&self) -> String {
        let chars: Vec<char> = self.0.chars().collect();
        if chars.len() <= 8 {
            return "…".repeat(3);
        }
        let head: String = chars[..4].iter().collect();
        let tail: String = chars[chars.len() - 4..].iter().collect();
        format!("{head}…{tail}")
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Secret({})", self.masked())
    }
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.masked())
    }
}

/// Where a key was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeySource {
    /// From this environment variable.
    Env(String),
    /// From the OS keychain.
    Keychain,
}

impl fmt::Display for KeySource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeySource::Env(var) => write!(f, "environment variable {var}"),
            KeySource::Keychain => f.write_str("system keychain"),
        }
    }
}

/// Somewhere secrets can be kept. The real one is the OS keychain.
pub trait SecretStore {
    fn get(&self, name: &str) -> Result<Option<Secret>, ConfigError>;
    fn set(&self, name: &str, value: &Secret) -> Result<(), ConfigError>;
    fn delete(&self, name: &str) -> Result<bool, ConfigError>;
}

/// The operating system's keychain, through the `keyring` crate.
#[derive(Debug, Default, Clone, Copy)]
pub struct Keychain;

impl Keychain {
    fn entry(name: &str) -> Result<keyring::Entry, ConfigError> {
        keyring::Entry::new(KEYCHAIN_SERVICE, name).map_err(ConfigError::Keychain)
    }
}

impl SecretStore for Keychain {
    fn get(&self, name: &str) -> Result<Option<Secret>, ConfigError> {
        match Self::entry(name)?.get_password() {
            Ok(v) => Ok(Some(Secret::new(v))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(ConfigError::Keychain(e)),
        }
    }

    fn set(&self, name: &str, value: &Secret) -> Result<(), ConfigError> {
        Self::entry(name)?
            .set_password(value.expose())
            .map_err(ConfigError::Keychain)
    }

    fn delete(&self, name: &str) -> Result<bool, ConfigError> {
        match Self::entry(name)?.delete_credential() {
            Ok(()) => Ok(true),
            Err(keyring::Error::NoEntry) => Ok(false),
            Err(e) => Err(ConfigError::Keychain(e)),
        }
    }
}

/// Finds the OpenRouter key: first the env var named in the config, then
/// the keychain. `Ok(None)` means it is in neither place.
pub fn openrouter_key(
    config: &crate::Config,
    env: impl Fn(&str) -> Option<String>,
    store: &dyn SecretStore,
) -> Result<Option<(Secret, KeySource)>, ConfigError> {
    let var = &config.openrouter.api_key_env;
    if let Some(v) = env(var).filter(|v| !v.trim().is_empty()) {
        return Ok(Some((Secret::new(v.trim()), KeySource::Env(var.clone()))));
    }
    Ok(store
        .get(OPENROUTER_KEY_NAME)?
        .map(|s| (s, KeySource::Keychain)))
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use super::*;
    use crate::Config;

    /// An in-memory stand-in for the keychain.
    #[derive(Default)]
    pub struct MemoryStore(RefCell<HashMap<String, String>>);

    impl SecretStore for MemoryStore {
        fn get(&self, name: &str) -> Result<Option<Secret>, ConfigError> {
            Ok(self.0.borrow().get(name).cloned().map(Secret::new))
        }
        fn set(&self, name: &str, value: &Secret) -> Result<(), ConfigError> {
            self.0
                .borrow_mut()
                .insert(name.into(), value.expose().into());
            Ok(())
        }
        fn delete(&self, name: &str) -> Result<bool, ConfigError> {
            Ok(self.0.borrow_mut().remove(name).is_some())
        }
    }

    #[test]
    fn env_var_wins_over_keychain() {
        let store = MemoryStore::default();
        store
            .set(OPENROUTER_KEY_NAME, &Secret::new("from-keychain"))
            .unwrap();
        let env = |k: &str| (k == "OPENROUTER_API_KEY").then(|| "from-env".to_owned());
        let (key, source) = openrouter_key(&Config::default(), env, &store)
            .unwrap()
            .unwrap();
        assert_eq!(key.expose(), "from-env");
        assert_eq!(source, KeySource::Env("OPENROUTER_API_KEY".into()));
    }

    #[test]
    fn falls_back_to_keychain_and_ignores_blank_env() {
        let store = MemoryStore::default();
        store
            .set(OPENROUTER_KEY_NAME, &Secret::new("from-keychain"))
            .unwrap();
        let (key, source) = openrouter_key(&Config::default(), |_| Some("  ".into()), &store)
            .unwrap()
            .unwrap();
        assert_eq!(key.expose(), "from-keychain");
        assert_eq!(source, KeySource::Keychain);
    }

    #[test]
    fn missing_everywhere_is_none() {
        let found = openrouter_key(&Config::default(), |_| None, &MemoryStore::default()).unwrap();
        assert!(found.is_none());
    }

    #[test]
    fn secret_never_prints_in_full() {
        let s = Secret::new("sk-or-v1-abcdef123456");
        assert_eq!(s.to_string(), "sk-o…3456");
        assert_eq!(format!("{s:?}"), "Secret(sk-o…3456)");
        assert_eq!(Secret::new("short").to_string(), "………");
    }
}
