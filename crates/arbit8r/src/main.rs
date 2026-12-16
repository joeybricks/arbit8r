//! arbit8r: have LLM judges review code changes against their description.

use clap::Parser;

/// Have LLM judges review code changes against their description.
#[derive(Debug, Parser)]
#[command(name = "arbit8r", version, about)]
struct Cli {}

fn main() {
    let _cli = Cli::parse();
    println!(
        "arbit8r {}: nothing to do yet, see PLAN.md",
        env!("CARGO_PKG_VERSION")
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
