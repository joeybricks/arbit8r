//! arbit8r: have LLM judges review code changes against their description.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod config_cmd;

/// Have LLM judges review code changes against their description.
#[derive(Debug, Parser)]
#[command(name = "arbit8r", version, about)]
struct Cli {
    /// Use this config file instead of the global one.
    #[arg(long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Create, inspect and check your configuration.
    #[command(subcommand)]
    Config(config_cmd::ConfigCommand),
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Some(Command::Config(cmd)) => config_cmd::run(cmd, cli.config),
        None => {
            println!(
                "arbit8r {}: the terminal UI arrives in a later version.\n\
                 For now, try `arbit8r config init` and `arbit8r config check`.",
                env!("CARGO_PKG_VERSION")
            );
            Ok(ExitCode::SUCCESS)
        }
    };
    match result {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_config_check_with_global_flag() {
        let cli =
            Cli::try_parse_from(["arbit8r", "config", "check", "--config", "x.toml"]).unwrap();
        assert_eq!(cli.config, Some(PathBuf::from("x.toml")));
        assert!(matches!(
            cli.command,
            Some(Command::Config(config_cmd::ConfigCommand::Check))
        ));
    }
}
