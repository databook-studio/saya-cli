# Saya documentation

Saya is your everyday AI agent in the terminal, with your databases built in. These pages cover installing it, using it, what it can do, and the exact reference.

## Getting started

- [Getting started](getting-started.md): install, set up a provider, first task, first database question, resume.
- [Installation](installation.md): binaries, Homebrew, Cargo, building from source, updates.

## Using Saya

- [Sessions](using/sessions.md): resume, notes, rotating a long session, undoing file edits.
- [Attaching a document](using/attachments.md): what is read, the limits, what is refused and what can be missed.
- [Making a document](using/documents.md): a new Word, Excel or PowerPoint file from what you ask for.
- [Approvals and modes](using/approvals-and-modes.md): how Saya asks before it acts, the permission modes, saved rules.
- [Coding work](using/coding.md): reading, editing and running commands in a project; jobs overview.
- [Analysis work](using/analysis.md): databases, data files, charts and exports.
- [Saved investigations](using/investigations.md): named, parameterised questions you can re-run.
- [Run Saya in CI](using/ci.md): the GitHub Action, a plain-shell recipe, exit codes, safety defaults.
- [Run Saya on a schedule](using/scheduling.md): cron, launchd, systemd timers and Windows Task Scheduler, keys, logs, exit codes.

## Capabilities

- [Capabilities](capabilities/README.md): the plugin model and a table of what Saya can load.
- [Databases](capabilities/databases.md) and [database connections](capabilities/databases-connections.md): engines, read-only layers, bounds, profiles.
- [Files and shell](capabilities/files-and-shell.md): the file tools, the shell tool, working in place, rewinding.
- [Web](capabilities/web.md): fetching pages and searching.
- [MCP](capabilities/mcp.md): loading MCP servers and serving Saya over MCP.
- [Editors](capabilities/editors.md): `saya acp`, Saya as the agent in an editor.
- [Hooks](capabilities/hooks.md): your own commands around tool calls.
- [Helpers and jobs](capabilities/helpers-and-jobs.md) and [running a job to completion](capabilities/jobs-lifecycle.md).
- [Skills](capabilities/skills.md): folders of instructions the model loads only when needed.
- [Packages](capabilities/packages.md): slash commands and skills installed from Git, pinned to a commit.
- [Memory](capabilities/memory.md): what Saya remembers, and the trust model behind it.

## Providers and models

- [Providers](providers.md): supported providers, presets, local models, API keys.

## Reference

- [Reference index](reference/README.md)
- [Command line](reference/cli.md), [setup and diagnostics](reference/cli-setup.md), [headless use](reference/cli-headless.md)
- [Slash commands](reference/slash-commands.md) and [keys](reference/keys.md)
- [Configuration](reference/configuration.md)
- [Diagnostic retention](reference/diagnostic-retention.md)

## Design

Design notes and decision records, for contributors. See [design/](design/adr/adr-0001-release-architecture.md).

- [ADR 0001: release architecture](design/adr/adr-0001-release-architecture.md)
- [ADR 0002: memory and contract trust model](design/adr/adr-0002-memory-and-contract-trust-model.md)
- [Sandbox spike](design/sandbox-spike.md), [credential isolation report](design/credential-isolation-report.md)
- [TUI style guide](design/ui-style-guide.md), [memory announcement draft](design/announcement-memory.md)
- [CI](ci.md) and the [brand guide](brand/README.md)
