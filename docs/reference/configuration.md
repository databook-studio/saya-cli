# Configuration

Saya uses TOML for non-secret settings and connection profiles. The CLI layer
looks for project files in `.saya/` and user files in the platform config
directory (`$XDG_CONFIG_HOME/saya`, `$APPDATA/saya`, or `~/.config/saya`).
Explicit `--config` and `--connections` paths override discovered files.

The limits for a day and a month and your own prices per model are in a third user
file, `spending.toml`; see [Spending limits](config-limits.md#spending-limits).

Run `saya config init` to create a safe starting pair — `config.toml` and
`connections.toml` — in your user config directory, the layer saya trusts. Pass
`--project` to write the `.saya/` pair in the current directory instead, for
settings a repository shares. The command never overwrites
existing files, writes `0600` files in a newly created Unix `0700` directory,
and makes a best-effort rollback if ordinary creation of the second file fails;
it is not crash-atomic. Text, JSON, and
NDJSON success output is stable; diagnostics stay on stderr.

Value precedence, highest first:

1. CLI flags
2. process environment
3. values from an explicitly supplied `--env-file`
4. project TOML
5. user TOML
6. built-in defaults

The process environment wins over the explicit env-file. `.env` is not loaded
implicitly. This makes CI and scripts predictable:

```bash
saya --env-file .env.saya config show
```

Profile selection is `--profile`, `SAYA_PROFILE`, `default_profile`, a sole
profile, then an error when multiple profiles exist. Environment-only mode is
supported by `SAYA_DB_TYPE`, `SAYA_DB_HOST`, `SAYA_DB_PORT`, `SAYA_DB_NAME`,
`SAYA_DB_USER`, `SAYA_DB_PASSWORD`, and optional `SAYA_DB_SSLMODE`. For MySQL,
`SAYA_DB_SSL_CA` is a SecretRef to PEM content and `SAYA_DB_SSLMODE` accepts
`disable`, `prefer`, `require`, `verify-ca`, or `verify-identity`; the safe
default is `verify-identity`. Password and CA values are retained only as
environment references in the typed profile. Use `disable` only for a local
TLS-disabled development server.

Environment-only Snowflake uses `SAYA_DB_TYPE=snowflake`,
`SAYA_DB_ACCOUNT`, `SAYA_DB_USER`, and `SAYA_DB_AUTH_TYPE=keypair|userpass|externalbrowser`.
Keypair additionally requires `SAYA_DB_PRIVATE_KEY`; userpass requires
`SAYA_DB_PASSWORD`; externalbrowser needs no secret. Optional context fields
are `SAYA_DB_WAREHOUSE`, `SAYA_DB_NAME`, `SAYA_DB_SCHEMA`, and `SAYA_DB_ROLE`.
Secret environment values become `SecretRef::Env` references and are never
placed in the resolved typed profile. Use an explicit `--env-file` or process
environment; process environment has precedence. File SecretRef paths are
literal and do not expand `~` or `$VARS`. `env`, `file`, and `keyring` are
supported; see [Keys in the OS keyring](#keys-in-the-os-keyring).

### Keys in the OS keyring

`api_key = { keyring = "NAME" }` reads the key from the operating system's
credential store instead of an environment variable or a file. The service name
is fixed (`saya`); the account is `NAME`.

| Platform | Store |
| --- | --- |
| macOS | Keychain |
| Windows | Credential Manager |
| Linux | kernel keyutils (works on a headless host, no desktop service needed) |

The Linux kernel keyring lives in memory, so an entry does not survive a
reboot; store it again with `saya config key set`. Where no store is available
the reference fails with an error that suggests `{ env = "NAME" }` or
`{ file = "PATH" }`; Saya never falls back to either on its own.

Store or remove a key only when you ask to:

```bash
saya config key set openai      # reads the key from stdin, hidden on a terminal
saya config key delete openai
printf '%s' "$KEY" | saya config key set openai   # scripted
```

`saya setup` offers the same choice at the API key question: answer `keyring`
and it reads the key without echo, stores it after you confirm the write, and
saves only `api_key = { keyring = "NAME" }` in `config.toml`. The key is never
written to a file, printed, or logged. `saya config doctor --task ai` reports a
keyring reference as found, missing, or store unavailable, without showing the
value.

Environment-only SQLite uses `SAYA_DB_TYPE=sqlite` and `SAYA_DB_PATH`, with optional
`SAYA_DB_READ_ONLY` (defaults to `true`). `:memory:` is unsupported. Saya
enforces bounded read-only SQL regardless of the setting.

## What a project's files may set

The `.saya/config.toml` of the folder you open is not trusted. Anything that
decides where requests and keys go, what runs, or what may leave the machine is
ignored: the provider, `api`, `base_url`, keys and `[ai.roles]`, an endpoint's
`provider`, `api`, `base_url` and `api_key`, adding an endpoint, and the tool,
permission, hook, MCP, web search, job and limit tables. A project may still
name a model. Saya says how many settings it ignored, and `saya config doctor`
names them.
A file named with `--config` is treated the same way, except that one kept
outside the folder (and in no `.saya` directory) may choose the provider, `api`
and roles. `--trust-project-config` accepts them all.

## Configuration pages

| Page | Covers |
| --- | --- |
| [Providers and endpoints](config-providers.md) | choosing a provider, local models, named endpoints, keys in the OS keyring |
| [Model requests](config-model-requests.md) | request size, timeouts, retries, reasoning effort, compaction, context windows, prices |
| [Limits](config-limits.md) | `[limits]` for sessions, databases, runs and jobs, and the job root |
| [Tools, permissions and helpers](config-tools.md) | `[tools] allow`, `[permissions]`, saved rules, `[agents]` |
| [Interface, state and instruction files](config-interface-and-state.md) | `[ui]`, `[run]`, state paths, instruction files, settings removed in 0.5.0 |
| [MCP servers](../capabilities/mcp.md#loading-mcp-servers-mcp_servers) | `[mcp_servers]`: a stdio `command`, or a remote [`url`](../capabilities/mcp.md#remote-servers) with `headers` and `auth` |
| [Hooks](../capabilities/hooks.md) | `[hooks]` |
