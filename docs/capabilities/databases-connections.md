# Database connections

Setting up connection profiles and supplying their secrets.

## Initialise a project

```bash
cargo build --release --locked -p saya-cli
./target/release/saya config init
```
This creates credential-free `config.toml` and `connections.toml` in your user
config directory without overwriting existing files (`--project` writes the
repo's `.saya/` pair instead). Keep private secrets in a local env file,
such as `.env.postgres`, and add `.env.*` to `.gitignore`. Copy and adapt
[`examples/connections.toml`](../../examples/connections.toml) for a full template.
For local Docker database services, use
[`examples/connections.docker.toml`](../../examples/connections.docker.toml) with
[`examples/.env.docker.example`](../../examples/.env.docker.example).

## Configure named profiles

Put all named connections in `.saya/connections.toml`. Credentials must be
references, never literal values. `file` paths must be absolute: `~` and `$VARS`
are not expanded.
```toml
[profiles.analytics]
type = "postgresql"
host = "postgres.internal.example"
port = 5432
database = "analytics"
user = "saya_readonly"
password = { env = "SAYA_ANALYTICS_PASSWORD" }
sslmode = "verify-full"

[profiles.mysql]
type = "mysql"
host = "mysql.internal.example"
port = 3306
database = "orders"
user = "saya_readonly"
password = { env = "SAYA_MYSQL_PASSWORD" }
sslmode = "verify-identity"
ssl_ca = { file = "/etc/ssl/certs/company-mysql-ca.pem" }

[profiles.snowflake_prod]
type = "snowflake"
account = "org-account.us-east-1.aws"
user = "saya_reader"
auth_type = "keypair"
private_key = { file = "/absolute/path/to/snowflake-reader.p8" }
passphrase = { env = "SAYA_SNOWFLAKE_PASSPHRASE" }
warehouse = "ANALYTICS"
database = "PROD"
schema = "PUBLIC"
role = "SAYA_READONLY"
```
Use a database role that is read-only. Saya rejects writes, DDL, transactions,
and multiple statements at the AST layer, and also enforces read-only at the
database session level (PostgreSQL `default_transaction_read_only`, MySQL
`SESSION transaction_read_only`, SQLite `PRAGMA query_only`) — but cannot prove every database function is harmless.
Prefer PostgreSQL `verify-full` and MySQL `verify-identity`; use `disable` only
for a deliberately local development server.
## Provide secrets explicitly

Saya never loads `.env` automatically. Pass `--env-file`; precedence is CLI
flags, process environment, explicit env file, project TOML, user TOML, then
defaults. Copy these tracked templates to private files:
```dotenv
# .env.postgres — examples/.env.postgres.example
SAYA_PROFILE=analytics
SAYA_ANALYTICS_PASSWORD=replace-with-a-read-only-password

# .env.mysql — examples/.env.mysql.example
SAYA_PROFILE=mysql
SAYA_MYSQL_PASSWORD=replace-with-a-read-only-password

# .env.snowflake — examples/.env.snowflake-userpass.example
SAYA_PROFILE=snowflake_userpass
SAYA_SNOWFLAKE_PASSWORD=replace-with-a-read-only-password
```
Keep Snowflake private keys in a protected file reference, not a dotenv file:
dotenv values are line-oriented and literal `\\n` is not converted to newlines.
The user/password example matches the `snowflake_userpass` profile in the
connection template. `externalbrowser` requires an interactive TTY, so it
cannot run with `--non-interactive`.
For a one-off or CI-only connection, omit `connections.toml` and set the
`SAYA_DB_*` fields in [`examples/.env.example`](../../examples/.env.example), or
use [`examples/.env.sqlite.example`](../../examples/.env.sqlite.example). Set
`SAYA_PROFILE=env-only` so commands can name that environment-only profile.

## Connection profiles

Put profiles in `connections.toml` under `[profiles.<name>]`. Values that are
credentials must be references:

```bash
saya config init
```

This creates `config.toml` and `connections.toml` in your user config
directory — the layer saya trusts — only when neither exists. Pass `--project`
to write the `.saya/` pair in the current directory instead, for settings a repo
shares; that layer is untrusted, so security-critical settings in it are ignored
unless you pass `--trust-project-config`.

It is safe to rerun after editing because it refuses to overwrite, and it makes
a best-effort rollback of the first file after an ordinary second-file creation
error; it is not crash-atomic. The generated analytics profile is a PostgreSQL
SecretRef template; set its referenced environment variable before connecting.

```toml
[profiles.analytics]
type = "postgresql"
host = "db.example.test"
port = 5432
database = "warehouse"
user = "saya_readonly"
password = { env = "SAYA_ANALYTICS_PASSWORD" }
sslmode = "require"
```

Saya supports `postgresql`, `mysql`, `sqlite`, `snowflake`,
`clickhouse`, and `bigquery`. PostgreSQL supports `disable`, `prefer`, `require`, `verify-ca`,
and `verify-full`; MySQL supports `disable`, `prefer`, `require`, `verify-ca`,
and `verify-identity`.

When `sslmode` is omitted, PostgreSQL defaults to `require` and MySQL to
`verify-identity`. Neither defaults to `prefer`: `prefer` lets an active
attacker answer the SSL request with a refusal and collect the credentials in
plaintext, and a default must not be downgradable.

`require` encrypts the connection but does not verify the server certificate,
so it stops a passive eavesdropper and a downgrade but not an attacker who can
present a certificate. Use `verify-ca` or `verify-full` where the server's
identity matters.

A server that does not offer TLS is now refused rather than silently
downgraded. For a local development database that genuinely has no TLS — a
Docker Postgres, for instance — say so explicitly:

```toml
[profiles.local]
type = "postgresql"
host = "localhost"
database = "pagila"
user = "postgres"
sslmode = "disable"
```

Use `sslmode = "disable"` only for that case, never as a production default.

Passwords and CA certificates use SecretRefs. An environment CA reference
contains PEM content; use a `{ file = "/path/to/ca.pem" }` reference when the
CA is stored on disk.

```toml
[profiles.mysql]
type = "mysql"
host = "localhost"
port = 3306
database = "warehouse"
user = "saya_readonly"
password = { env = "SAYA_MYSQL_PASSWORD" }
sslmode = "verify-identity"
ssl_ca = { file = "/etc/ssl/certs/mysql-ca.pem" }
```

SQLite needs no network credential. Connect to SQLite database files using
`type = "sqlite"` with `path` and optional `read_only` (which defaults to `true`). `:memory:` is unsupported; use a
file path. Saya enforces read-only SQL regardless of the flag. For
environment-only configurations, set `SAYA_DB_TYPE=sqlite` and `SAYA_DB_PATH=...`,
with optional `SAYA_DB_READ_ONLY`.

```toml
[profiles.local_sqlite]
type = "sqlite"
path = "./data/warehouse.sqlite3"
read_only = true
```

### Snowflake profiles

Snowflake profiles require `account`, `user`, and `auth_type`. Account values
are identifiers such as `xy12345` or `org-account.us-east-1.aws`, not URLs.
The auth-specific secret is required for `keypair` and `userpass`; browser SSO
requires no secret. `saya setup` offers all three paths — keypair (a private
key file path plus an optional passphrase env name, recommended), browser
SSO, or a password taken only as an environment-variable name — and its
browser-SSO probe opens the browser only after explicit consent:

```toml
[profiles.snowflake_keypair]
type = "snowflake"
account = "org-account.us-east-1.aws"
user = "jane"
auth_type = "keypair"
private_key = { file = "/absolute/path/to/rsa_key.p8" }
passphrase = { env = "SAYA_SNOWFLAKE_PASSPHRASE" }
warehouse = "ANALYTICS"
database = "PROD"
schema = "PUBLIC"
role = "ANALYST"

[profiles.snowflake_userpass]
type = "snowflake"
account = "org-account.us-east-1.aws"
user = "jane"
auth_type = "userpass"
password = { env = "SAYA_SNOWFLAKE_PASSWORD" }

[profiles.snowflake_browser]
type = "snowflake"
account = "org-account.us-east-1.aws"
user = "jane"
auth_type = "externalbrowser"
```

Secret values must not be inline in TOML or committed. File SecretRef paths
are literal; `~` and `$VARS` are not expanded. `env` and `file` references are
supported. A `{ keyring = "..." }` reference reads the OS key store (see
[Keys in the OS keyring](../reference/configuration.md#keys-in-the-os-keyring)). For explicit env files, set `SAYA_DB_TYPE`,
`SAYA_DB_ACCOUNT`, `SAYA_DB_USER`, and `SAYA_DB_AUTH_TYPE`, plus
`SAYA_DB_PRIVATE_KEY` for keypair or `SAYA_DB_PASSWORD` for userpass. These
environment values become `SecretRef::Env` references and are not retained in
the typed profile; process environment wins over `--env-file`.
`SAYA_DB_PRIVATE_KEY` is raw PEM content; the line-oriented env-file parser does
not turn literal `\n` into newlines. Prefer a connections.toml file SecretRef
such as `{ file = "/absolute/path/to/rsa_key.p8" }`, or provide raw multiline
PEM through a process environment that preserves newlines.

`externalbrowser` starts a 127.0.0.1 ephemeral callback and exchanges the
browser result for an in-memory legacy session token. It requires a real
interactive TTY; `--non-interactive` and piped input fail before binding,
network, or browser launch. The browser flow has a 120-second overall timeout.

Use these commands to test, inspect, query, or ask against a selected profile:

```bash
saya connection test analytics --connections examples/connections.toml
saya connection schema analytics --connections examples/connections.toml
saya query --profile analytics --sql "SELECT current_database()"
saya --profile local --approval-mode read-only ask "summarize the local schema"
```

Snowflake entry paths are:

```bash
# Keypair from connections.toml (file SecretRef; safe for automation).
saya --non-interactive connection test snowflake_keypair \
  --connections ./connections.toml
saya --non-interactive connection schema snowflake_keypair \
  --connections ./connections.toml

# User/password from an explicit env file (never commit this file).
saya --non-interactive --env-file ./.env.snowflake \
  --profile snowflake_userpass connection test snowflake_userpass

# Browser SSO must run from an interactive TTY.
saya --profile snowflake_browser connection test snowflake_browser
saya --profile snowflake_browser connection schema snowflake_browser

# Bounded SQL and an agent question use the same selected profile.
saya --non-interactive --profile snowflake_keypair query \
  --sql "SELECT CURRENT_DATABASE()"
saya --profile snowflake_browser --approval-mode read-only ask \
  "summarize the selected schema"
```

`--non-interactive` is valid for keypair and userpass profiles. It is not valid
for `externalbrowser`; non-interactive or piped input fails before the browser,
localhost callback, or Snowflake network request is started.

Snowflake schema discovery pages through `INFORMATION_SCHEMA` rather than
truncating silently, and enforces a hard cap on total columns; a schema larger
than the cap fails with an explicit "too large to enumerate" error asking you to
narrow the database/schema, instead of returning a partial schema.

### ClickHouse profiles

ClickHouse profiles can be configured by `saya setup` (it asks for host,
TLS, port, database, user, and a password as an environment-variable name)
or by hand in `connections.toml`. `host` is
required; `port` defaults to 8123 over plain HTTP or 8443 over TLS, and
`secure = true` selects TLS:

```toml
[profiles.click]
type = "clickhouse"
host = "clickhouse.internal.example"
secure = true
database = "warehouse"
user = "saya_readonly"
password = { env = "SAYA_CLICKHOUSE_PASSWORD" }
```

A password over plain HTTP to any host other than the loopback interface is
refused: a remote profile must set `secure = true`; a local (loopback)
server may stay plain HTTP. SQL crosses the same read-only safety gate as
every other engine; grant ClickHouse a read-only user.

### BigQuery profiles

BigQuery profiles can be configured by `saya setup` (it asks for the GCP
project, optional dataset/location/max-bytes-billed, and the service-account
JSON key as a **file path** — never its value) or by hand in
`connections.toml`. `project`
(the GCP project whose datasets the connector reads) and
`service_account_key` — a secret reference to the service-account JSON,
never a literal — are required:

```toml
[profiles.bq]
type = "bigquery"
project = "my-gcp-project"
dataset = "warehouse"
service_account_key = { file = "/absolute/path/to/service-account.json" }
```

`dataset` is the default dataset for discovery and unqualified names,
`location` pins the job location, and `max_bytes_billed` caps the bytes any
one query may scan (default 1 TiB — BigQuery bills by bytes scanned).
Read-only is enforced by the SQL safety layer and by the service account's
IAM role, not by narrowing the token: run queries with a role scoped to
`bigquery.readonly`. Schema discovery reads a dataset's `INFORMATION_SCHEMA`
from the project that owns it — a dataset may be written as
`project.dataset`, which is how a public dataset the paying project does not
own is browsed.

A primary execution profile is selected for a command with `--profile`.
`--include-profile` (and interactive `/include`) connect additional read-only
databases, and the agent navigates between all connected databases by passing an
optional `connection` argument to its schema and query tools; the primary is the
default. Fully offline agent use is unavailable even when the database connector
is local.

All six engines use the same command surface. `query` permits one parsed
read-only statement, caps returned rows, and reports truncation. Read-only is
enforced in two layers: the AST safety parser, and — governed by `[run].read_only`
/ `SAYA_READ_ONLY` — the database session itself (PostgreSQL
`default_transaction_read_only`, MySQL `SESSION transaction_read_only = 1`,
SQLite `PRAGMA query_only = ON`). Results are additionally
bounded by byte budgets — a 1 MiB per-cell cap and a 16 MiB total-result cap —
and marked `truncated` when a row or byte limit is reached. Never put
a raw password, private key, API key, or connection URL with embedded
credentials in a committed file. Grant Saya a database role that is itself
read-only: AST validation cannot establish whether an arbitrary database
function has side effects, and Snowflake has no equivalent session switch.
