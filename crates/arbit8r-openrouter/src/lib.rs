//! OpenRouter client for arbit8r: chat completions, streaming, cost tracking.
//!
//! Placeholder crate: functionality arrives in a later milestone (see PLAN.md).

/// Name of this crate, used to check the workspace wiring in tests.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_is_set() {
        assert_eq!(CRATE_NAME, "arbit8r-openrouter");
    }
}
