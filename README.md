<p align="center">
  <picture>
    <source srcset="docs/brand/saya-logo-transparent-dark.svg" media="(prefers-color-scheme: dark)">
    <img src="docs/brand/saya-logo-transparent.svg" alt="Saya CLI" width="360">
  </picture>
</p>

<h1 align="center">SAYA CLI</h1>

<p align="center"><em>Your everyday AI agent in the terminal, with your databases built in.</em></p>

<p align="center">
  <a href="https://crates.io/crates/saya-cli"><img alt="crates.io" src="https://img.shields.io/crates/v/saya-cli?style=flat-square&color=9d8bf5"></a>
  <a href="https://github.com/databook-studio/saya-cli/actions/workflows/ci.yml"><img alt="CI status" src="https://img.shields.io/github/actions/workflow/status/databook-studio/saya-cli/ci.yml?branch=main&style=flat-square&label=ci"></a>
  <a href="LICENSE"><img alt="license" src="https://img.shields.io/crates/l/saya-cli?style=flat-square"></a>
  <a href="https://crates.io/crates/saya-cli"><img alt="downloads" src="https://img.shields.io/crates/d/saya-cli?style=flat-square"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#try-it">Try it</a> ·
  <a href="#see-it-work">See it work</a> ·
  <a href="#safety">Safety</a> ·
  <a href="docs/README.md">Documentation</a>
</p>

<p align="center">
  <img src="docs/media/hero.gif" alt="Saya working on a task in the terminal" width="100%">
</p>

Saya is an AI agent that lives in your terminal and helps with everyday work:
it writes and runs code, analyses data, and carries out multi-step tasks while
you watch and approve. Its abilities are plugins, and databases are the first
and deepest one: Saya reads your schema, shows the SQL, and runs it read-only.
It runs on macOS, Linux, and Windows.

## Highlights

- **Everyday work.** Read, edit, run, and review files and commands in your project from one session.
- **You stay in control.** Approvals, four permission modes, `/diff` of what changed, and rewind to undo edits.
- **Any provider.** Name a provider (`provider = "groq"`) or run a local model; the status line shows tokens and cost.
- **Databases built in.** PostgreSQL, MySQL, SQLite, Snowflake, ClickHouse, and BigQuery: read-only, bounded, SQL always shown.
- **Extend it.** MCP servers, hooks, helpers, and background jobs.
- **Sessions that remember.** Resume where you left off, keep reviewed memory, save investigations, export results.
- **Cross-platform.** Prebuilt binaries for macOS, Linux, and Windows.

## Capabilities

| Capability | What it gives you |
| --- | --- |
| [Files and shell](docs/capabilities/files-and-shell.md) | read, search, edit, and run commands in your workspace |
| [Databases](docs/capabilities/databases.md) | schema discovery and bounded read-only SQL on six engines |
| [Web](docs/capabilities/web.md) | fetch a page or search the web, when you allow it |
| [MCP](docs/capabilities/mcp.md) | tools from your own MCP servers |
| [Hooks](docs/capabilities/hooks.md) | your commands around tool calls and turn ends |
| [Helpers and jobs](docs/capabilities/helpers-and-jobs.md) | delegated helpers and long or background jobs |
| [Skills](docs/capabilities/skills.md) | your own instruction folders, loaded only when needed |
| [Memory](docs/capabilities/memory.md) | facts you review, carried into later sessions |

## Install

```bash
curl -fsSL https://raw.githubusercontent.com/databook-studio/saya-cli/main/scripts/install.sh | sh   # macOS / Linux
irm https://raw.githubusercontent.com/databook-studio/saya-cli/main/scripts/install.ps1 | iex       # Windows (PowerShell)
brew install databook-studio/tap/saya   # macOS / Linux
cargo binstall saya-cli                 # prebuilt binary, no compile
cargo install saya-cli                  # from source
```

Run from `main`, the scripts install the latest release. They check the archive
against `SHA256SUMS` before unpacking, install to a user directory, and never
use `sudo`. `saya update` keeps a script-installed binary current. More in
[installation](docs/installation.md).

## Try it

```bash
saya setup                                  # pick a provider and, optionally, a database
cd your-project && saya                     # then ask: "find the slowest test and explain why"
saya demo                                   # the database side, with no setup
```

`saya setup` is guided and shows every file change before it writes. API keys
are never typed into config: use an environment variable name or the OS
keyring. `saya demo` opens a small synthetic SQLite database read-only; schema
browsing and `/sql` need no provider. Full walkthrough:
[getting started](docs/getting-started.md).

## See it work

| | |
| --- | --- |
| ![Coding](docs/media/clip-coding.gif)<br>Fix a bug, approve the edit, review the diff | ![Shell](docs/media/clip-shell.gif)<br>Run a command yourself with `!` and share its output |
| ![Database](docs/media/clip-database.gif)<br>Ask a question, see the SQL, chart the answer | ![Models](docs/media/clip-models.gif)<br>Pick a provider and model; tokens and cost in the status line |
| ![Jobs](docs/media/clip-jobs.gif)<br>Hand a task to a job with its own approvals | ![Sessions](docs/media/clip-sessions.gif)<br>Resume a session, save an investigation, export |

## Safety

- **You approve.** Writes and commands ask first under `ask`; `accept-edits`, `plan`, and `bypass` change that on purpose, and `bypass` needs `[permissions] allow_bypass = true`. See [approvals and modes](docs/using/approvals-and-modes.md).
- **SQL is read-only twice.** Every statement is parsed and rejected if it writes, and the database session itself is opened read-only where the engine supports it. Results are capped by rows and bytes and marked when truncated.
- **Use a least-privilege role.** Neither layer can prove an arbitrary database function is side-effect free, and Snowflake has no session read-only switch.
- **Secrets are references.** Keys live in your environment or keyring, never inline in config, and resolved secrets and raw result rows stay out of saved sessions.
- **Your data stays local by default.** Database values reach a model only when you set `allow_data_sharing = true`, or the endpoint is Ollama on loopback.

Details and vulnerability reporting: [SECURITY.md](SECURITY.md).

## Documentation

| Guide | Covers |
| --- | --- |
| [Documentation index](docs/README.md) | where everything lives |
| [Getting started](docs/getting-started.md) | install, setup, a first task, a first question |
| [Providers](docs/providers.md) | providers, presets, local models, the keyring |
| [Capabilities](docs/capabilities/README.md) | the plugin model and each capability |
| [Reference](docs/reference/README.md) | CLI, slash commands, keys, configuration |

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md). Report
vulnerabilities through [SECURITY.md](SECURITY.md). Saya is licensed under
[Apache-2.0](LICENSE).
