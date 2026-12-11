# Getting started

This walkthrough takes you from an installed `saya` to a first task in a project, a first database question, and a resumed session. Each step links to the page that covers it in full.

## 1. Install

Install a release build with the one-line script, Homebrew, Cargo or a downloaded archive. [Installation](installation.md) lists every route and the checksum checks.

```bash
saya --version
```

## 2. Connect a model provider

Run the guided setup. It needs a terminal.

```bash
saya setup
```

`saya setup` asks which AI provider to use. The menu starts with `ollama`, `openai`, `openai_compatible`, `anthropic` and `gemini`, then lists every hosted provider Saya has a preset for (for example `openrouter`, `deepseek` or `groq`), then `skip` and `use a local model`, then the cloud routes `azure`, `bedrock` and `vertex` (each asks its own fields and writes `[ai.cloud]`). The [provider list](providers.md) shows each preset's key variable and default model.

For a hosted provider it asks for an environment-variable name for the API key, or the word `keyring` to type the key once and store it in the OS keyring. It never asks you to type a key into a config file, and it shows the exact file changes before it writes anything.

Check the result at any time:

```bash
saya config doctor
```

## 3. Run a first task in a project

```bash
cd my-project
saya
```

Inside a git worktree, Saya binds the worktree top as the session's workspace, so it can read, search and edit files there and run commands through its `shell` tool. Describe a task in plain language, for example "find where the config file is parsed and explain it".

Saya asks before it acts, according to the session's permission mode; `Shift+Tab` or `/mode` changes the mode. See [approvals and modes](using/approvals-and-modes.md) and [coding work](using/coding.md).

## 4. Connect a database

To try a database without setting one up, use the built-in sample:

```bash
saya demo
```

`saya demo` builds a small synthetic SQLite database and opens it read-only in a session.

For your own database, add a connection profile (`saya setup` can write one, or see [database connections](capabilities/databases-connections.md)) and select it, either at launch or inside a session:

```bash
saya --profile analytics
```

Inside a running session, `/connect <profile>` switches the active profile and `/include <profile>` adds another read-only database to query alongside it.

## 5. Ask a first database question

Ask in plain language, or run SQL yourself with `/sql`. With the sample database, a good first question is "How many active customers do we have?", because the sample data gives "active" two defensible meanings: a status column, or recent orders.

Saya discovers the schema first, then runs bounded, read-only SQL. A result carries an evidence line naming the connection, row count and execution id. See [databases](capabilities/databases.md) for the safety layers and bounds, and [analysis work](using/analysis.md) for charts, exports and saved investigations.

## 6. Save and resume

Every session is saved. To pick up where you left off:

```bash
saya --continue          # the most recent session
saya sessions list       # saved sessions and their ids
saya --resume <id>       # a specific one
```

Inside a session, `/sessions` opens a picker and `/resume` resumes by id. See [sessions](using/sessions.md).

## Next

- [Using Saya](README.md#using-saya): sessions, approvals, coding, analysis.
- [Capabilities](capabilities/README.md): databases, files and shell, web, MCP, hooks, jobs, memory.
- [Reference](reference/README.md): commands, slash commands, keys, configuration.
