//! `arbit8r config ...` subcommands.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use arbit8r_config::{
    Config, Keychain, Loaded, OPENROUTER_KEY_NAME, STARTER_CONFIG, Secret, SecretStore, Severity,
};
use clap::Subcommand;

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Write a starter config file you can then edit.
    Init {
        /// Overwrite the file if it already exists.
        #[arg(long)]
        force: bool,
    },
    /// Show the merged config and report any problems.
    Check,
    /// Print where the config files are looked for.
    Path,
    /// Store your OpenRouter API key in the system keychain (asks for it,
    /// without showing what you type).
    SetKey,
    /// Remove the OpenRouter API key from the system keychain.
    DeleteKey,
}

pub fn run(cmd: ConfigCommand, config_override: Option<PathBuf>) -> Result<ExitCode> {
    // Only the commands that need the config file work out its path, so the
    // keychain commands still work without a home directory.
    let global = || match &config_override {
        Some(p) => Ok(p.clone()),
        None => arbit8r_config::global_config_path()
            .context("could not work out your home directory; pass --config <FILE>"),
    };
    match cmd {
        ConfigCommand::Init { force } => init(&global()?, force),
        ConfigCommand::Check => check(&global()?),
        ConfigCommand::Path => {
            let cwd = std::env::current_dir()?;
            println!("global: {}", global()?.display());
            match arbit8r_config::find_repo_config(&cwd) {
                Some(p) => println!("repo:   {}", p.display()),
                None => println!(
                    "repo:   none (put a {} in your repo to override settings)",
                    arbit8r_config::REPO_FILE_NAME
                ),
            }
            Ok(ExitCode::SUCCESS)
        }
        ConfigCommand::SetKey => set_key(),
        ConfigCommand::DeleteKey => {
            if Keychain.delete(OPENROUTER_KEY_NAME)? {
                println!("Removed the OpenRouter API key from the system keychain.");
            } else {
                println!("No OpenRouter API key was stored in the system keychain.");
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn init(path: &Path, force: bool) -> Result<ExitCode> {
    if path.exists() && !force {
        bail!(
            "{} already exists; use --force to overwrite it",
            path.display()
        );
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("could not create {}", dir.display()))?;
    }
    fs::write(path, STARTER_CONFIG)
        .with_context(|| format!("could not write {}", path.display()))?;
    println!("Wrote a starter config to {}", path.display());
    println!("Edit it, then run `arbit8r config check`.");
    Ok(ExitCode::SUCCESS)
}

fn check(global: &Path) -> Result<ExitCode> {
    let cwd = std::env::current_dir()?;
    let repo = arbit8r_config::find_repo_config(&cwd);
    let loaded = arbit8r_config::load_from(Some(global), repo.as_deref())?;
    let key =
        arbit8r_config::openrouter_key(&loaded.config, |var| std::env::var(var).ok(), &Keychain);
    let issues = arbit8r_config::validate(&loaded.config);

    print!("{}", report(&loaded, global, &key_status(key)));
    if issues.is_empty() {
        println!("\nNo problems found.");
        return Ok(ExitCode::SUCCESS);
    }
    println!("\nProblems:");
    for issue in &issues {
        println!("  {issue}");
    }
    let has_errors = issues.iter().any(|i| i.severity == Severity::Error);
    Ok(if has_errors {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn key_status(
    key: Result<Option<(Secret, arbit8r_config::KeySource)>, arbit8r_config::ConfigError>,
) -> String {
    match key {
        Ok(Some((secret, source))) => format!("found in {source} ({secret})"),
        Ok(None) => {
            "not found; set the environment variable or run `arbit8r config set-key`".to_owned()
        }
        Err(e) => format!("could not check: {e}"),
    }
}

/// Builds the human-readable summary printed by `config check`.
fn report(loaded: &Loaded, global: &Path, key_status: &str) -> String {
    let c: &Config = &loaded.config;
    let mut out = String::new();

    let _ = writeln!(out, "Config files:");
    if loaded.sources.is_empty() {
        let _ = writeln!(
            out,
            "  none found (looked for {}); using defaults. Run `arbit8r config init`.",
            global.display()
        );
    }
    for s in &loaded.sources {
        let _ = writeln!(out, "  {}", s.display());
    }

    let _ = writeln!(out, "\nModels ({}):", c.models.len());
    let width = c.models.iter().map(|m| m.name.len()).max().unwrap_or(0);
    for m in &c.models {
        let max = m
            .max_output_tokens
            .map(|t| format!(", max {t} output tokens"))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "  {:width$}  {}  (weight {}{max})",
            m.name, m.id, m.weight
        );
    }

    let _ = writeln!(out, "\nModel sets:");
    if c.model_sets.is_empty() {
        let _ = writeln!(out, "  none");
    }
    for (name, models) in &c.model_sets {
        let _ = writeln!(out, "  {name}: {}", models.join(", "));
    }

    let rule = format!("{:?}", c.scoring_rule).to_lowercase();
    let _ = write!(out, "\nScoring rule: {rule}");
    if c.scoring_rule == arbit8r_config::ScoringRule::Weighted {
        let _ = write!(out, " (threshold {})", c.weighted_threshold);
    }
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Default mode: {}",
        format!("{:?}", c.default_mode).to_lowercase()
    );

    let l = &c.limits;
    let usd = |v: Option<f64>| v.map_or("none".to_owned(), |v| format!("${v:.2}"));
    let _ = writeln!(
        out,
        "\nSpending limits: per review {}, per session {}, daily {}, monthly {} (on limit: {})",
        usd(l.per_review_usd),
        usd(l.per_session_usd),
        usd(l.daily_usd),
        usd(l.monthly_usd),
        format!("{:?}", l.on_limit).to_lowercase()
    );

    let _ = writeln!(out, "\nOpenRouter API key: {key_status}");
    out
}

fn set_key() -> Result<ExitCode> {
    let key = rpassword::prompt_password("OpenRouter API key (input hidden): ")
        .context("could not read the key")?;
    let key = key.trim();
    if key.is_empty() {
        bail!("no key entered; nothing stored");
    }
    Keychain.set(OPENROUTER_KEY_NAME, &Secret::new(key))?;
    println!(
        "Stored in the system keychain under \"{}\".",
        arbit8r_config::KEYCHAIN_SERVICE
    );
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_shows_models_sets_and_limits_without_the_key() {
        let config = arbit8r_config::parse(STARTER_CONFIG).unwrap();
        let loaded = Loaded {
            config,
            sources: vec!["/home/joe/.config/arbit8r/config.toml".into()],
        };
        let status = key_status(Ok(Some((
            Secret::new("sk-or-v1-supersecretvalue"),
            arbit8r_config::KeySource::Keychain,
        ))));
        let text = report(&loaded, Path::new("/unused"), &status);

        assert!(text.contains("cheap   deepseek/deepseek-chat"), "{text}");
        assert!(text.contains("thorough: cheap, strong"), "{text}");
        assert!(text.contains("per review $0.50"), "{text}");
        assert!(text.contains("system keychain (sk-o…alue)"), "{text}");
        assert!(!text.contains("supersecret"), "key leaked: {text}");
    }

    #[test]
    fn init_refuses_to_overwrite_without_force() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/config.toml");
        assert!(init(&path, false).is_ok());
        assert!(init(&path, false).is_err());
        assert!(init(&path, true).is_ok());
        assert_eq!(fs::read_to_string(&path).unwrap(), STARTER_CONFIG);
    }
}
