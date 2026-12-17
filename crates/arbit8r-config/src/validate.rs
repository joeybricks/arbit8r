//! Checks that go beyond "does the file parse": things that are valid TOML
//! and valid types but still wrong, such as a model set naming a model that
//! does not exist.

use std::collections::HashSet;
use std::fmt;

use crate::{Config, ScoringRule};

/// How serious a problem is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Worth knowing, but arbit8r can still run.
    Warning,
    /// arbit8r cannot run correctly until this is fixed.
    Error,
}

/// One problem found in a config.
#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    pub severity: Severity,
    pub message: String,
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self.severity {
            Severity::Warning => "warning",
            Severity::Error => "error",
        };
        write!(f, "{label}: {}", self.message)
    }
}

/// Returns every problem found, errors and warnings mixed. An empty list
/// means the config is good.
pub fn validate(config: &Config) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut error = |m: String| {
        issues.push(Issue {
            severity: Severity::Error,
            message: m,
        })
    };

    // Models
    let mut seen = HashSet::new();
    for m in &config.models {
        if m.name.trim().is_empty() {
            error(format!("a model with id `{}` has an empty name", m.id));
        } else if !seen.insert(m.name.as_str()) {
            error(format!("model name `{}` is used more than once", m.name));
        }
        if !m.id.contains('/') {
            error(format!(
                "model `{}` has id `{}`; OpenRouter ids look like `provider/model`",
                m.name, m.id
            ));
        }
        if !(m.weight.is_finite() && m.weight > 0.0) {
            error(format!(
                "model `{}` has weight {}; it must be above 0",
                m.name, m.weight
            ));
        }
        if m.max_output_tokens == Some(0) {
            error(format!("model `{}` has max_output_tokens = 0", m.name));
        }
    }

    // Model sets
    for (set, names) in &config.model_sets {
        if names.is_empty() {
            error(format!("model set `{set}` is empty"));
        }
        for n in names {
            if config.model(n).is_none() {
                error(format!(
                    "model set `{set}` names `{n}`, which is not in [[models]]"
                ));
            }
        }
    }

    // Scoring
    if config.scoring_rule == ScoringRule::Weighted
        && !(config.weighted_threshold > 0.0 && config.weighted_threshold <= 1.0)
    {
        error(format!(
            "weighted_threshold is {}; it must be above 0 and at most 1",
            config.weighted_threshold
        ));
    }

    // Limits
    let l = &config.limits;
    for (name, value) in [
        ("per_review_usd", l.per_review_usd),
        ("per_session_usd", l.per_session_usd),
        ("daily_usd", l.daily_usd),
        ("monthly_usd", l.monthly_usd),
    ] {
        match value {
            Some(v) if !(v.is_finite() && v >= 0.0) => {
                error(format!("limits.{name} is {v}; it must be 0 or more"));
            }
            _ => {}
        }
    }

    // Warnings
    let mut warn = |m: String| {
        issues.push(Issue {
            severity: Severity::Warning,
            message: m,
        })
    };
    if config.models.is_empty() {
        warn("no models configured; add at least one [[models]] entry".into());
    } else if !config.model_sets.contains_key("default") {
        warn("no `default` model set; arbit8r will not know which models to use".into());
    }
    if [
        l.per_review_usd,
        l.per_session_usd,
        l.daily_usd,
        l.monthly_usd,
    ]
    .iter()
    .all(Option::is_none)
    {
        warn("no spending limits set; consider at least limits.daily_usd".into());
    }
    // Each limit covers a wider span than the one before it, so a narrower
    // limit set higher than any wider one can never be reached.
    let ordered = [
        ("per_review_usd", l.per_review_usd),
        ("per_session_usd", l.per_session_usd),
        ("daily_usd", l.daily_usd),
        ("monthly_usd", l.monthly_usd),
    ];
    for (i, (small_name, small)) in ordered.iter().enumerate() {
        // Compare against the nearest wider limit that is set.
        let wider = ordered[i + 1..]
            .iter()
            .find_map(|(name, v)| v.map(|v| (*name, v)));
        match (small, wider) {
            (Some(s), Some((big_name, b))) if *s > b => warn(format!(
                "limits.{small_name} ({s}) is larger than limits.{big_name} ({b}), so it never applies"
            )),
            _ => {}
        }
    }

    issues.sort_by_key(|i| std::cmp::Reverse(i.severity));
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    fn messages(config: &str) -> Vec<String> {
        validate(&parse(config).unwrap())
            .into_iter()
            .map(|i| i.to_string())
            .collect()
    }

    #[test]
    fn starter_config_has_no_issues() {
        let issues = validate(&parse(crate::STARTER_CONFIG).unwrap());
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn unknown_model_in_set_is_an_error() {
        let m = messages(
            r#"
            [limits]
            daily_usd = 1.0
            [[models]]
            name = "cheap"
            id = "a/b"
            [model_sets]
            default = ["cheap", "strong"]
            "#,
        );
        assert_eq!(
            m,
            ["error: model set `default` names `strong`, which is not in [[models]]"]
        );
    }

    #[test]
    fn duplicate_names_bad_ids_and_weights_are_errors() {
        let m = messages(
            r#"
            [limits]
            daily_usd = 1.0
            [[models]]
            name = "x"
            id = "nope"
            weight = 0
            [[models]]
            name = "x"
            id = "a/b"
            [model_sets]
            default = ["x"]
            "#,
        );
        assert_eq!(m.len(), 3, "{m:?}");
        assert!(m.iter().all(|s| s.starts_with("error:")));
    }

    #[test]
    fn negative_limit_is_an_error_and_inverted_limits_warn() {
        let m = messages(
            r#"
            [limits]
            per_review_usd = 10.0
            per_session_usd = 2.0
            monthly_usd = -1
            "#,
        );
        assert_eq!(
            m[0],
            "error: limits.monthly_usd is -1; it must be 0 or more"
        );
        assert!(m.iter().any(|s| s.contains("never applies")));
    }

    #[test]
    fn limit_order_skips_unset_limits() {
        let m = messages("[limits]\nper_review_usd = 10.0\ndaily_usd = 5.0\n");
        assert!(
            m.iter()
                .any(|s| s.contains("per_review_usd (10) is larger than limits.daily_usd (5)")),
            "{m:?}"
        );
    }

    #[test]
    fn empty_config_warns_about_models_and_limits() {
        let m = messages("");
        assert_eq!(m.len(), 2, "{m:?}");
        assert!(m.iter().all(|s| s.starts_with("warning:")));
    }
}
