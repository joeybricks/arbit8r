//! The shape of arbit8r's configuration file.
//!
//! Every struct here derives `Deserialize`, so `toml` can turn the text of a
//! config file straight into these types. `deny_unknown_fields` makes a typo
//! like `per_reveiw_usd` an error instead of being silently ignored.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The whole configuration, after merging the global file and any repo file.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Where review results go by default.
    #[serde(default)]
    pub default_mode: Mode,

    /// How the judges' verdicts are combined into one decision.
    #[serde(default)]
    pub scoring_rule: ScoringRule,

    /// For the `weighted` rule: the share of total weight (0 to 1) that must
    /// vote pass.
    #[serde(default = "default_weighted_threshold")]
    pub weighted_threshold: f64,

    /// Spending limits.
    #[serde(default)]
    pub limits: Limits,

    /// OpenRouter connection settings.
    #[serde(default)]
    pub openrouter: OpenRouterSettings,

    /// GitHub connection settings.
    #[serde(default)]
    pub github: GithubSettings,

    /// The models you can pick as judges.
    #[serde(default)]
    pub models: Vec<ModelConfig>,

    /// Named groups of models, such as `default` or `thorough`.
    #[serde(default)]
    pub model_sets: BTreeMap<String, Vec<String>>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            default_mode: Mode::default(),
            scoring_rule: ScoringRule::default(),
            weighted_threshold: default_weighted_threshold(),
            limits: Limits::default(),
            openrouter: OpenRouterSettings::default(),
            github: GithubSettings::default(),
            models: Vec::new(),
            model_sets: BTreeMap::new(),
        }
    }
}

impl Config {
    /// Looks up a model by its short name.
    pub fn model(&self, name: &str) -> Option<&ModelConfig> {
        self.models.iter().find(|m| m.name == name)
    }

    /// Returns the models in a named set, skipping names that do not exist.
    pub fn model_set(&self, set: &str) -> Option<Vec<&ModelConfig>> {
        let names = self.model_sets.get(set)?;
        Some(names.iter().filter_map(|n| self.model(n)).collect())
    }
}

fn default_weighted_threshold() -> f64 {
    0.5
}

/// Where review results are reported.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Show findings in the terminal UI.
    #[default]
    Tui,
    /// Post findings as comments on a GitHub pull request.
    Pr,
}

/// How judges' pass/fail verdicts become one decision.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScoringRule {
    /// Every judge must pass.
    #[default]
    Unanimous,
    /// More than half must pass.
    Majority,
    /// Passing judges' weights must reach `weighted_threshold` of the total.
    Weighted,
    /// At least one judge must pass.
    Any,
}

/// What to do when a call would break a spending limit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OnLimit {
    /// Refuse the call.
    #[default]
    Block,
    /// Ask before going over.
    Ask,
}

/// Spending limits in US dollars. `None` means no limit.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub per_review_usd: Option<f64>,
    pub per_session_usd: Option<f64>,
    pub daily_usd: Option<f64>,
    pub monthly_usd: Option<f64>,
    #[serde(default)]
    pub on_limit: OnLimit,
}

/// OpenRouter connection settings.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OpenRouterSettings {
    /// Environment variable that holds the API key.
    #[serde(default = "default_openrouter_env")]
    pub api_key_env: String,
}

impl Default for OpenRouterSettings {
    fn default() -> Self {
        Self {
            api_key_env: default_openrouter_env(),
        }
    }
}

fn default_openrouter_env() -> String {
    "OPENROUTER_API_KEY".to_owned()
}

/// GitHub connection settings.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GithubSettings {
    /// Environment variable that holds a GitHub token. If unset, arbit8r
    /// falls back to `gh auth token` (from milestone M6).
    #[serde(default = "default_github_env")]
    pub token_env: String,
}

impl Default for GithubSettings {
    fn default() -> Self {
        Self {
            token_env: default_github_env(),
        }
    }
}

fn default_github_env() -> String {
    "GITHUB_TOKEN".to_owned()
}

/// One model that can act as a judge.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ModelConfig {
    /// Short name you refer to it by, such as `cheap`.
    pub name: String,
    /// OpenRouter model id, such as `deepseek/deepseek-chat`.
    pub id: String,
    /// Weight for the `weighted` scoring rule.
    #[serde(default = "default_weight")]
    pub weight: f64,
    /// Cap on how many tokens one reply may use.
    pub max_output_tokens: Option<u32>,
}

fn default_weight() -> f64 {
    1.0
}
