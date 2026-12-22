//! The fields each kind of host connection may carry: exactly the
//! `connections.toml` fields of that profile kind. A host's connection is
//! checked against this table, not by deserializing it, because a
//! deserializer's type errors quote the value it refused and a secret may be
//! what it was refused for.

/// What a field holds.
#[derive(Clone, Copy)]
pub(super) enum Ty {
    Text,
    /// A TCP port, 1 to 65535.
    Port,
    Flag,
    /// A whole number of at least zero.
    Count,
    /// A secret: a reference (`{env|file|keyring}`) or an inline value.
    Secret,
    /// An absolute path.
    Path,
    /// One of a fixed set of words.
    Choice(&'static [&'static str]),
    /// A flag the host may only leave at `true`: no write mode over the host.
    ReadOnly,
}

pub(super) struct Field {
    pub(super) name: &'static str,
    pub(super) ty: Ty,
    pub(super) required: bool,
}

const fn field(name: &'static str, ty: Ty, required: bool) -> Field {
    Field { name, ty, required }
}

/// The kinds a host may name, as `connections.toml` spells them.
pub(in crate::front::acp) const KINDS: [&str; 6] = [
    "postgresql",
    "mysql",
    "sqlite",
    "snowflake",
    "clickhouse",
    "bigquery",
];

/// The profile kind a host's `kind` names. `postgres` is read as `postgresql`.
pub(super) fn kind(name: &str) -> Option<&'static str> {
    if name == "postgres" {
        return Some(KINDS[0]);
    }
    KINDS.iter().copied().find(|known| *known == name)
}

const POSTGRES_TLS: &[&str] = &["disable", "prefer", "require", "verify-ca", "verify-full"];
const MYSQL_TLS: &[&str] = &[
    "disable",
    "prefer",
    "require",
    "verify-ca",
    "verify-identity",
];
/// Browser sign-in needs a person at a browser: not offered over a host.
const SNOWFLAKE_AUTH: &[&str] = &["keypair", "userpass"];

const POSTGRES: &[Field] = &[
    field("host", Ty::Text, true),
    field("port", Ty::Port, false),
    field("database", Ty::Text, true),
    field("user", Ty::Text, true),
    field("sslmode", Ty::Choice(POSTGRES_TLS), false),
    field("password", Ty::Secret, false),
];
const MYSQL: &[Field] = &[
    field("host", Ty::Text, true),
    field("port", Ty::Port, false),
    field("database", Ty::Text, true),
    field("user", Ty::Text, true),
    field("sslmode", Ty::Choice(MYSQL_TLS), false),
    field("ssl_ca", Ty::Secret, false),
    field("password", Ty::Secret, false),
];
const SQLITE: &[Field] = &[
    field("path", Ty::Path, true),
    field("read_only", Ty::ReadOnly, false),
];
const SNOWFLAKE: &[Field] = &[
    field("account", Ty::Text, true),
    field("user", Ty::Text, true),
    field("auth_type", Ty::Choice(SNOWFLAKE_AUTH), true),
    field("private_key", Ty::Secret, false),
    field("password", Ty::Secret, false),
    field("passphrase", Ty::Secret, false),
    field("warehouse", Ty::Text, false),
    field("database", Ty::Text, false),
    field("schema", Ty::Text, false),
    field("role", Ty::Text, false),
];
const CLICKHOUSE: &[Field] = &[
    field("host", Ty::Text, true),
    field("port", Ty::Port, false),
    field("database", Ty::Text, false),
    field("user", Ty::Text, false),
    field("password", Ty::Secret, false),
    field("secure", Ty::Flag, false),
];
const BIGQUERY: &[Field] = &[
    field("project", Ty::Text, true),
    field("dataset", Ty::Text, false),
    field("location", Ty::Text, false),
    field("max_bytes_billed", Ty::Count, false),
    field("service_account_key", Ty::Secret, true),
];

/// The fields of `kind`, one of [`KINDS`].
pub(super) fn of(kind: &str) -> &'static [Field] {
    match kind {
        "postgresql" => POSTGRES,
        "mysql" => MYSQL,
        "sqlite" => SQLITE,
        "snowflake" => SNOWFLAKE,
        "clickhouse" => CLICKHOUSE,
        _ => BIGQUERY,
    }
}
