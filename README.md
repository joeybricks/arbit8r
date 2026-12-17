# arbit8r

A terminal app (TUI) that asks one or more LLMs, via [OpenRouter](https://openrouter.ai), to judge a code change against its description. Each model returns a pass/fail verdict with findings, and arbit8r reports them back to you in the TUI or as comments on a GitHub pull request.

Status: early development. Nothing usable yet.

Licensed under the [MIT licence](LICENSE).

## Configuration

```sh
arbit8r config init      # write a starter ~/.config/arbit8r/config.toml
arbit8r config check     # show the merged config and any problems
arbit8r config set-key   # store your OpenRouter API key in the system keychain
arbit8r config path      # show where config files are looked for
```

The config holds your models, named model sets, the scoring rule and spending limits. A repo can override settings with its own `.arbit8r.toml`: tables merge key by key, while lists such as `[[models]]` replace the global list. For safety, a repo file can only lower spending limits (never raise them or switch `on_limit` to `"ask"`) and cannot set `[openrouter]` or `[github]`. API keys never go in the file: they come from `OPENROUTER_API_KEY` (or the variable named in the config) or the system keychain.

## Development

Requires Rust 1.85 or newer.

```sh
cargo build                 # build everything
cargo run -p arbit8r -- --version
cargo test --workspace      # run all tests
cargo fmt --all             # format
cargo clippy --workspace --all-targets -- -D warnings
```

Branches:

- `develop` is the default branch. Every change goes through a pull request into `develop`.
- `master` only receives releases: a pull request from `develop` when a version is ready.
- Both are protected, and CI must pass before merging: formatting, Clippy, tests on Linux, the minimum Rust version, docs, and a dependency licence and security audit (`cargo-deny`). macOS tests run after each merge to `develop` or `master`.

### PR explainer

Every PR also gets a comment from Claude explaining what it does, what changed, and linking straight to the lines worth reading, so PRs are easy to review on a phone. It is updated on every push and never blocks a merge. It needs a `CLAUDE_CODE_OAUTH_TOKEN` (from `claude setup-token`) or `ANTHROPIC_API_KEY` repository secret; without one it skips itself.
