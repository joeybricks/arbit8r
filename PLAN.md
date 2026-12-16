# arbit8r plan

Status: draft for review. Comment on this PR with anything you want changed.

## 1. What arbit8r is

arbit8r is a terminal app, in the style of Claude Code, that judges a code change against its description.

You give it:

- **a change**: a local `git diff`, a branch, or a GitHub pull request, and
- **a description**: what the change is meant to do (the PR body, or text you type).

It sends both to one or more models on OpenRouter. Each model acts as a **judge** and returns a pass or fail verdict, with findings that point at files and lines. arbit8r combines the judges' verdicts into one decision and reports it:

- **Interactive mode**: findings stream back into the TUI, and you can ask follow-up questions.
- **PR mode**: findings are posted as a review on the GitHub PR, with a summary comment and inline comments.

### Goals

- Pick one model or several for each review, from a list you configure.
- Score by combining the judges' pass/fail decisions, with a configurable rule.
- Feel like Claude Code: a chat-style TUI with streaming output and slash commands.
- Simple config: models, API keys and defaults in one file, editable from the TUI.
- Built in small, reviewable PRs, starting from this plan.

### Not goals (for now)

- A web dashboard or HTML reports. Everything lives in the TUI.
- Writing or fixing code. arbit8r judges and comments; it does not edit.
- Providers other than OpenRouter. OpenRouter already reaches most models.

## 2. How a review works

```
 change (diff) + description
            │
            ▼
   ┌─────────────────┐
   │  Review engine   │  builds one prompt, fans out to N judges in parallel
   └─────────────────┘
      │      │      │
      ▼      ▼      ▼
   judge A judge B judge C      (OpenRouter models, streamed)
      │      │      │
      ▼      ▼      ▼
   verdict verdict verdict      (structured JSON, validated)
            │
            ▼
   ┌─────────────────┐
   │   Aggregator     │  applies the scoring rule → final PASS / FAIL
   └─────────────────┘
            │
     ┌──────┴───────┐
     ▼              ▼
   TUI          GitHub PR review
```

### Judge verdict format

Each judge must reply with JSON in this shape (we ask for it with OpenRouter's structured output support where the model has it, and validate it either way):

```json
{
  "verdict": "pass",
  "confidence": 0.8,
  "summary": "Implements the retry logic described, one edge case missed.",
  "criteria": [
    { "criterion": "Retries failed requests up to 3 times", "met": true,  "evidence": "src/client.rs:42" }
  ],
  "findings": [
    { "file": "src/client.rs", "line": 57, "severity": "warning", "comment": "Backoff never resets after success." }
  ]
}
```

The engine first pulls a list of **criteria** out of the description, so every judge marks the same checklist. That makes their verdicts comparable.

### Scoring rules

Set in config, and changeable per run:

| Rule | Final verdict is PASS when |
|---|---|
| `unanimous` (default) | every judge passes |
| `majority` | more than half pass |
| `weighted` | the sum of weight × confidence for passing judges clears a threshold |
| `any` | at least one judge passes (useful when trying out models) |

Every run also records tokens, cost and latency for each judge, so you can compare models on price as well as accuracy.

## 3. The TUI

Chat-style, like Claude Code: a scrolling log, an input box at the bottom, and a status line showing the active models and the running cost.

Slash commands (first set):

| Command | Does |
|---|---|
| `/review [base]` | review the local diff against `base` (default: the repo's default branch, `master`) |
| `/pr <number or url>` | load a GitHub PR as the change and description |
| `/models` | pick which configured models act as judges for this session |
| `/rule <name>` | set the scoring rule |
| `/mode tui\|pr` | report in the TUI, or post to the PR |
| `/config` | open the settings screen (models, keys, defaults) |
| `/cost` | show token use and spend for this session and today |
| `/limits` | show or change spending limits for this session |
| `/help`, `/quit` | |

Anything that is not a slash command is a follow-up question, which goes to the judges with the review so far as context.

It also runs without the TUI, for scripts and CI:

```
arbit8r review --base master --models default
arbit8r pr 42 --post
```

## 4. Configuration

One file, `~/.config/arbit8r/config.toml`, with an optional `.arbit8r.toml` in a repo to override it for that repo.

```toml
default_mode = "tui"          # or "pr"
scoring_rule = "unanimous"

[limits]                      # see section 5
per_review_usd = 0.50
per_session_usd = 2.00
daily_usd = 5.00
monthly_usd = 20.00
on_limit = "block"            # or "ask" to confirm before going over

[openrouter]
api_key_env = "OPENROUTER_API_KEY"   # read the key from this env var...
# or store it in the macOS Keychain with `/config` (never in this file)

[github]
token_env = "GITHUB_TOKEN"           # falls back to `gh auth token`

[[models]]
name = "cheap"
id = "deepseek/deepseek-chat"        # any OpenRouter model id
weight = 1.0

[[models]]
name = "strong"
id = "anthropic/claude-sonnet-5.5"
weight = 2.0

[model_sets]
default = ["cheap"]
thorough = ["cheap", "strong"]
```

API keys never go in the config file. They come from an environment variable or the OS keychain (the `keyring` crate). The model ids above are examples; `/config` will offer the live list from OpenRouter's models endpoint.

## 5. Spending limits

Every API call costs money, so arbit8r enforces limits from the first model call (M3) onward.

**Limits you can set** (in `[limits]`, all in US dollars, any can be left out):

| Limit | Caps |
|---|---|
| `per_review_usd` | one review across all its judges |
| `per_session_usd` | one TUI session or headless run |
| `daily_usd` / `monthly_usd` | rolling totals across all runs |
| `max_output_tokens` (per model) | how long any one reply can get |

**How they are enforced**

1. **Before a call**: arbit8r estimates the cost from the prompt's token count and the model's price (from OpenRouter's models endpoint), assuming the maximum output. If that would break a limit, it blocks the call, or asks you first when `on_limit = "ask"`.
2. **During a call**: streamed replies are counted as they arrive and cut off if they hit the limit.
3. **After a call**: the real cost OpenRouter reports is written to a local spend ledger (`~/.local/share/arbit8r/spend.jsonl`), which the daily and monthly totals are read from.

**In the TUI**: the status line shows spend for the session and today against your limits, and turns amber at 80%. `/cost` shows the breakdown by model, and `/limits` shows or changes the limits for the session.

**A second safety net**: OpenRouter lets you set a credit limit on the API key itself. arbit8r's own limits are the first line, and we recommend a key limit as a backstop. `arbit8r config check` shows the key's remaining credit.

## 6. Docker: why and when

Docker is not for deploying arbit8r. It is a safe box for **running untrusted code**.

Judges that only read the diff do not run anything, so the first milestones do not need Docker at all. It becomes useful later, when we want evidence beyond reading: for example, running the PR's test suite and handing the results to the judges ("tests fail on line 57" is stronger than "this looks wrong"). Code from a PR, or code a model suggests, could do anything to your Mac if run directly. Inside a container with no network, a read-only copy of the repo, and CPU, memory and time limits, it cannot.

So Docker is an optional, later milestone (M7), behind a `--run-tests` flag, using the `bollard` crate to drive Docker.

## 7. Architecture

One Cargo workspace, split into crates so each piece can be built and tested on its own:

| Crate | Role |
|---|---|
| `arbit8r` (bin) | entry point, CLI parsing, starts the TUI or headless run |
| `arbit8r-config` | load, merge and validate config; keychain access |
| `arbit8r-openrouter` | OpenRouter client: chat completions, streaming, model list, cost |
| `arbit8r-review` | criteria extraction, judge prompts, parallel fan-out, verdict parsing, aggregation |
| `arbit8r-github` | fetch PR diff and body, post reviews and inline comments |
| `arbit8r-tui` | ratatui app: log, input, slash commands, settings screen |
| `arbit8r-sandbox` (later) | Docker-backed test runner |

Main dependencies (current stable versions at time of writing):

- `tokio` 1.54: async runtime, runs judges in parallel
- `reqwest` 0.13: HTTP for OpenRouter, with server-sent events for streaming
- `ratatui` 0.30 + `crossterm` 0.29: the TUI
- `clap` 4.6: command-line flags and subcommands
- `serde`, `serde_json`, `toml`: config and verdict parsing
- `octocrab` 0.55: GitHub API
- `keyring` 4.2: OS keychain for API keys
- `bollard` 0.22: Docker (M7 only)
- `thiserror` / `anyhow`, `tracing`: errors and logging
- Tests: `wiremock` to fake OpenRouter and GitHub, `insta` for snapshot tests of prompts and TUI frames

## 8. Ways of working

- `master` is the default branch and is protected: no direct pushes, every change lands through a PR.
- Branches are named `<type>/<short-topic>`, such as `feat/openrouter-client` or `docs/plan`.
- Each PR is small, has a description saying what it does and how to try it, and passes CI before merge.
- CI on GitHub Actions runs `cargo fmt --check`, `cargo clippy -- -D warnings` and `cargo test` on every PR.
- Tests never call real APIs. Real-model runs are manual and use cheap models.
- Once M5 works, arbit8r reviews its own PRs, alongside your own review.

## 9. Milestones, as a series of PRs

Each milestone is one PR (occasionally two). The first working model review lands at M5.

| # | PR | What you can do after it merges |
|---|---|---|
| M0 | **This plan** + README, licence | read and agree the plan |
| M1 | **Workspace skeleton + CI**: Cargo workspace, empty crates, `arbit8r --version`, GitHub Actions | see CI pass on a PR |
| M2 | **Config**: config file, model list, model sets, spending limits, keys from env or keychain, `arbit8r config check` | set up models, keys and limits |
| M3 | **OpenRouter client + spend guard**: streaming chat, model list, cost estimates, limit checks, spend ledger, `arbit8r ask "<prompt>" --model cheap` | talk to any configured model from the terminal |
| M4 | **TUI shell**: chat layout, input, streaming replies, spend in status line, `/models`, `/config`, `/cost`, `/limits`, `/help` | chat with chosen models inside the TUI |
| M5 | **First model review**: criteria extraction, judge prompt, verdict parsing, aggregation, `/review` on a local diff | get a PASS/FAIL with findings in the TUI |
| M6 | **PR mode**: `/pr`, fetch PR diff and body, post summary and inline review comments | have arbit8r comment on a GitHub PR |
| M7 | **Docker test runner** (optional): run tests in a locked-down container, feed results to judges | judges back up their verdicts with test results |
| M8 | **Headless + GitHub Action**: run on every PR in CI | automatic reviews on every PR |

## 10. Open questions

1. **Name**: the folder is `arbitr8r`, the project is `arbit8r`. This plan uses `arbit8r` for the repo, crates and binary.
2. **Who posts PR comments**: your GitHub account (via `gh auth token`) to start, or a dedicated GitHub App or bot account later so comments are clearly from arbit8r?
3. **Default models**: which models should the example config ship with? Cheap ones keep test runs affordable.
4. **Large diffs**: send the whole diff, or split it per file and review in chunks? The plan starts with whole-diff and a size limit.
