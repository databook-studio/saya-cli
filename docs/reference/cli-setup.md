# Setup, diagnostics and saved state from the command line

`saya setup`, `saya demo`, shell completions, readiness checks, saved sessions and project preferences.

## Shell completions: `saya completions`

`saya completions --shell <shell>` prints a completion script for subcommands
and flags to stdout; `<shell>` is `bash`, `zsh`, `fish` or `powershell`. Install
it once and restart the shell:

```sh
# bash
saya completions --shell bash > ~/.local/share/bash-completion/completions/saya

# zsh (the directory must be on $fpath, before compinit runs)
mkdir -p ~/.zfunc && saya completions --shell zsh > ~/.zfunc/_saya

# fish
saya completions --shell fish > ~/.config/fish/completions/saya.fish
```

```powershell
# PowerShell: load it from your profile
saya completions --shell powershell | Out-String | Invoke-Expression
```

To make PowerShell load it in every session, add that line to the file named by
`$PROFILE`. Regenerate the script after upgrading saya so new subcommands
complete.

## Try it: `saya demo`

`saya demo` builds a deterministic synthetic SQLite database — 240
customers, 560 orders, and 123 customer_contacts rows — and opens it
read-only in an interactive session. No AI provider is needed for schema
browsing and `/sql`; asking questions in plain language needs a configured
provider.

The fixture is designed to exercise tricky SQL: nulls in emails and amounts,
a `customer_contacts` table that multiplies rows when joined, order dates
straddling the year boundary (2025-12-31 against 2026-01-01), and statuses
(`active`, `inactive`, `churned`) that disagree with recent-order activity
for some customers — so "active customer" has two defensible meanings:
`customers.status = 'active'`, or ordered in the last 90 days of the data.

```bash
saya demo            # build (or reuse) the fixture, then open the TUI
saya demo --reset    # rebuild the fixture even when one exists on disk
```

The database lives under the platform data directory at `saya/demo/`
(`demo.sqlite3` plus a generated `connections.toml` with a `demo` profile);
set `SAYA_DEMO_DIR` to place it elsewhere. Without a terminal (or with
`--non-interactive`) the command launches nothing: it prints the database
and connections paths, the launch command (`saya --connections … --profile
demo`), and example SQL to try.

## Guided setup: `saya setup`

`saya setup` is an interactive flow: choose an AI provider and a database
profile, review the exact file changes, probe, then confirm. Nothing is
written until you confirm, and no prompt ever asks for a secret value — the
API key is requested only as an environment-variable **name**, and its
presence (never its value) is reported.

- **AI provider** — the five protocol choices first: ollama (local,
  default base URL, no key), openai, openai_compatible (asks for its base
  URL), anthropic, and gemini; then every hosted provider with a preset (see
  [providers](../providers.md)); then `skip` and `use a local model`, which
  looks for runtimes on this machine and lists what it finds.
- **Database** — the six engines: sqlite, postgresql, mysql,
  snowflake, clickhouse, and bigquery; plus skip. Snowflake offers its three auth paths — keypair (a private
  key file path plus an optional passphrase env name, recommended), browser
  SSO (no secret), or a password taken only as an environment-variable name
  — and the browser-SSO probe opens the browser **only after explicit
  consent** ("This opens your browser to sign in to Snowflake. Continue?");
  declining skips that probe entirely. Warehouse fields not needed by the
  chosen auth (warehouse, database, schema, role) are asked with blank
  skipping each.
- **Review** — the exact TOML that will be written, before anything is
  written. An existing `connections.toml` is appended to: the existing bytes
  are kept as an exact prefix and a new profile block is added (a profile
  name that already exists is refused). An existing `config.toml` is never
  modified — setup prints the `[ai]` snippet for you to apply yourself.
- **Probes** — one at a time, 15 seconds each. The database probe checks the
  connection; the provider probe runs only with explicit consent, states
  that a request will be sent, and sends only the word "ping" — no schema,
  no rows. A failed probe does not block writing; it says so and leaves the
  choice with you.
- **Commit** — files are backed up privately (`.setup-backup/`) before
  replacing, writes go through private temp files and atomic renames, and a
  reload check verifies the result loads. A failed reload restores the
  originals. An interruption mid-commit leaves a recovery marker that later
  startups warn about (stderr); the next `saya setup` offers to restore or
  finish the interrupted write. A restore step that fails says which file it
  could not restore, keeps the recovery marker, and exits `2` — setup never
  reports success it did not achieve.

`saya setup` needs a terminal. With `--non-interactive` or no TTY it prompts
for nothing, writes nothing, and exits `2` with guidance to
`saya config init` (starter templates) or `saya demo` (sample database).
A cancelled flow changes nothing and exits `0`.

The first screen names the ways to start: coding in the project, guided
setup of AI and a database through the in-session `/setup`, the sample
database with `saya demo`, and `/provider`/`/model` for the AI commands;
once a schema is cached, the empty state shows up to three starter questions
derived from it.

## Readiness: `saya config doctor`

`saya config doctor` prints the flat diagnosis and exits 0 when a database
profile is selected and its secrets resolve, else 3. Nothing changes without
`--task`.

With `--task <query|ai|coding>` it reports **one** task's readiness as
structured checks, computed from the resolved configuration only — no network
calls, no database connection, no provider call, and no secret value is ever
printed. Exit 0 when the task is ready, 3 when it is not, so a script can
tell:

- `query` — can this config run a database query? Checks `profile` (a profile
  is selected) and `secrets` (every secret reference of the selected profile
  resolves). Ready iff both pass — the same decision the flagless doctor's
  exit code makes.
- `ai` — can this config answer? Checks `provider` (a provider and model are
  configured), `credentials` (a cloud provider's `api_key` reference resolves;
  local providers need none), and `endpoint` (the configured endpoint
  `host:port`, a warning when none can be stated). Ready when no check fails.
- `coding` — can this directory support jobs? The `ai` checks plus
  `workspace` (the launch directory sits inside a git worktree). The database
  is NOT consulted: a ready AI provider with zero profiles is job-ready.

The check names are stable. Text output is one summary line per task plus one
line per check (`✓` pass, `!` warning, `✗` failure); a failing or warning
check that knows what to edit adds a `fix:` line naming the setting or file —
never a secret value:

```
task ai: NOT ready
✓ provider: openai, model gpt-4o
✗ credentials: no api_key reference configured — requests to openai will be unauthenticated
   fix: Set [ai] api_key = { env = "NAME" } in /home/me/.config/saya/config.toml (or export SAYA_AI_API_KEY).
```

For `--task ai`, one extra `quirk` line appears for each provider-specific
request behaviour that applies to the configured provider, endpoint and model
(for example, how OpenRouter takes reasoning effort), each with its reason. At
most eight are shown, and nothing is printed when none apply. The behaviours
come from one table in `saya-agent` that the request builders also read.

With `--format json` or `--format ndjson` the readiness is one `doctor_task`
event on stdout:

```json
{"event":"doctor_task","task":"coding","ready":true,"checks":[{"name":"workspace","status":"ok","detail":"/home/me/project"},{"name":"credentials","status":"ok","detail":"no credentials required for ollama"}]}
```

A check with an edit hint carries it as a string `hint` field; checks that
pass carry no `hint` key at all.

## Which layer supplied a setting: `saya config show --explain`

`saya config show --explain` prints the same effective settings as
`saya config show`, each annotated with the layer that supplied it. Values
stay redacted exactly as without the flag — a secret is still its
`env:NAME`-style reference label, and an environment-sourced setting names
the variable, never the value:

```
ai.model                              gpt-4o  ← user config file (/home/me/.config/saya/config.toml)
run.max_rows                          1000  ← built-in default
ai.api_key                            env:SAYA_AI_API_KEY  ← environment (SAYA_AI_API_KEY)
```

The source vocabulary: `built-in default`, `user config file`,
`project config file`, `env file (VAR)`, `environment (VAR)`, and
`command line (--flag)`; the file layers also name the file path the layer
was read from. Two shapes are worth knowing. `--no-color` resolves through
the ordinary configuration: with the flag, the `output.color` row reads
`output.color never ← command line (--no-color)`. And each `[job]`,
`[limits.job]` and `[agents]` setting appears under its own dotted key —
`job.program_dir`, `limits.job.logical_requests`, `agents.max_children` among
them — annotated with the origin of the layer that supplied it. When the project layer tried to set security-critical
settings, they are listed after a blank line with the reason each was
ignored:

```
Ignored from the project file:
  the project file cannot set ai.base_url: it is security-critical; set it in your user config file or pass --trust-project-config
```

With `--format json` or `--format ndjson` the explanation is one JSON object
with `settings` and `ignored_project_overrides`. Without `--explain`,
`config show` prints exactly what it always printed.

## Project preferences: `saya preferences`

`saya preferences` manages explicit, per-worktree guidance you confirmed
yourself: short text notes scoped to the current git worktree, stored in
saya's state database separately from typed database knowledge
(`saya contracts`) and from saved sessions. **"Project preferences are
explicit guidance you confirmed for this worktree. They never grant
permissions and are stored separately from database knowledge
(`saya contracts`)."** Nothing is created automatically — never by the
model — and a preference carries no execution authority.

```bash
saya preferences list                   # what this worktree holds
saya preferences add "prefer tabs"      # confirm one preference
saya preferences edit <id> "new text"   # replace one preference's text
saya preferences forget <id>            # remove one
saya preferences forget-all             # remove every preference in this worktree
```

Ids are `pp-…`, printed by `list`. The text must be 1–1024 bytes of plain
text with no control characters, and secret-shaped text (keys, tokens,
passwords, credentials in URLs) is refused, never stored. A worktree holds
at most 64 preferences with a 16 KiB aggregate. The identity is the
canonical worktree root, so a run from a subdirectory of the same worktree
sees the same preferences, and a sibling worktree sees none of them.
`forget` of an id this worktree does not hold is a refusal that changes
nothing. The command never prompts and never reads stdin. Preferences are
sent with each request in this worktree as untrusted guidance, up to 16 KiB;
`/context` is unchanged.

Exit codes follow the global scheme: `0` on success; `2` for every refusal
— no project worktree, refused text, an unknown or malformed id, either
bound, or a store error.

In an interactive session the same operations are slash commands with the
same behaviour and the same words: `/preferences` and `/preferences list`
print the same listing, `/preferences add <text>` confirms one, `/preferences
edit <id> <text>` replaces one, `/preferences forget <id>` removes one, and
`/preferences forget-all` removes every preference in this worktree. The
worktree is the session's bound workspace root — never the launch directory —
and a session with no bound root refuses every form with the same worktree
remedy. The preference text keeps its interior spacing exactly as typed. The
forms never prompt and are never a model-callable tool; nothing here grants
a permission.
