//! Host-provided connections: what `parse` accepts, what it refuses (naming
//! the field and never the value), and how a secret is held.

use serde_json::{Value, json};

use super::connections::{HostConnections, MAX_CONNECTIONS, parse};

const SENTINEL: &str = "SENTINEL-secret-7c1f";

fn names(host: &HostConnections) -> Vec<&str> {
    host.profiles
        .iter()
        .map(|(name, _)| name.as_str())
        .collect()
}

fn params(connections: Value) -> Value {
    json!({"cwd": "/", "_meta": {"saya": {"connections": connections}}})
}

/// An absolute path on this platform (a drive-less `/a` is relative on Windows).
const ABS: &str = if cfg!(windows) { "C:/a" } else { "/a" };

fn sqlite(name: &str) -> Value {
    json!({"name": name, "kind": "sqlite", "path": ABS})
}

/// The refusal for `connections`, which must not echo any of `values`.
fn refused(connections: Value, values: &[&str]) -> String {
    let message = match parse(&params(connections)) {
        Ok(_) => panic!("accepted"),
        Err(message) => message,
    };
    for value in values {
        assert!(!message.contains(value), "echoed {value}: {message}");
    }
    message
}

#[test]
fn no_meta_means_no_host_connections() {
    assert!(parse(&json!({"cwd": "/"})).unwrap().is_none());
    assert!(parse(&json!({"_meta": {"saya": {}}})).unwrap().is_none());
    assert!(
        parse(&json!({"_meta": {"other": {"connections": 3}}}))
            .unwrap()
            .is_none()
    );
}

#[test]
fn every_kind_with_its_fields_is_accepted() {
    let all = json!([
        {"name": "pg", "kind": "postgresql", "host": "h", "port": 5432, "database": "d",
         "user": "u", "sslmode": "require", "password": {"env": "PGPASS"}},
        {"name": "pg2", "kind": "postgres", "host": "h", "database": "d", "user": "u",
         "password": {"keyring": "pg2"}},
        {"name": "my", "kind": "mysql", "host": "h", "database": "d", "user": "u",
         "sslmode": "verify-identity", "ssl_ca": {"file": "/ca.pem"}, "password": SENTINEL},
        sqlite("lite"),
        {"name": "sf", "kind": "snowflake", "account": "a", "user": "u",
         "auth_type": "keypair", "private_key": {"file": "/k.p8"}, "warehouse": "w"},
        {"name": "ch", "kind": "clickhouse", "host": "h", "secure": true},
        {"name": "bq", "kind": "bigquery", "project": "p", "max_bytes_billed": 1000,
         "service_account_key": {"keyring": "bq"}},
    ]);
    let host = parse(&params(all)).unwrap().expect("connections");
    assert_eq!(names(&host), ["pg", "pg2", "my", "lite", "sf", "ch", "bq"]);
}

#[test]
fn an_inline_secret_is_held_apart_from_its_profile() {
    let one = json!([{"name": "my", "kind": "mysql", "host": "h", "database": "d",
        "user": "u", "password": SENTINEL}]);
    let host = parse(&params(one)).unwrap().unwrap();
    assert!(!format!("{:?}", host.profiles).contains(SENTINEL));
    assert_eq!(host.secrets.len(), 1);
}

#[test]
fn malformed_connections_are_refused_naming_the_field() {
    let secret = SENTINEL;
    let cases: Vec<(Value, &str)> = vec![
        (json!("nope"), "_meta.saya.connections"),
        (json!([3]), "connections[0]"),
        (
            json!([{"kind": "sqlite", "path": ABS}]),
            "connections[0].name",
        ),
        (
            json!([{"name": "bad name!", "kind": "sqlite", "path": ABS}]),
            "connections[0].name",
        ),
        (json!([{"name": "x"}]), "connections[0].kind"),
        (
            json!([{"name": "x", "kind": "oracle"}]),
            "connections[0].kind",
        ),
        (
            json!([{"name": "x", "kind": "duckdb", "path": ABS}]),
            "connections[0].kind",
        ),
        (
            json!([{"name": "x", "kind": "sqlite"}]),
            "connections[0].path",
        ),
        (
            json!([{"name": "x", "kind": "sqlite", "path": "rel.db"}]),
            "connections[0].path",
        ),
        (
            json!([{"name": "x", "kind": "sqlite", "path": ABS, "colour": "red"}]),
            "connections[0].colour",
        ),
        (
            json!([{"name": "x", "kind": "sqlite", "path": ABS, "read_only": false}]),
            "connections[0].read_only",
        ),
        (
            json!([{"name": "x", "kind": "mysql", "host": "h", "database": "d", "user": "u",
            "port": secret}]),
            "connections[0].port",
        ),
        (
            json!([{"name": "x", "kind": "mysql", "host": "h", "database": "d", "user": "u",
            "port": 70000}]),
            "connections[0].port",
        ),
        (
            json!([{"name": "x", "kind": "mysql", "host": "h", "database": "d", "user": "u",
            "password": 123456789}]),
            "connections[0].password",
        ),
        (
            json!([{"name": "x", "kind": "mysql", "host": "h", "database": "d", "user": "u",
            "password": {"env": 7}}]),
            "connections[0].password",
        ),
        (
            json!([{"name": "x", "kind": "mysql", "host": "h", "database": "d", "user": "u",
            "password": {"vault": secret}}]),
            "connections[0].password",
        ),
        (
            json!([{"name": "x", "kind": "mysql", "host": "h", "database": "d", "user": "u",
            "sslmode": secret}]),
            "connections[0].sslmode",
        ),
        (
            json!([{"name": "x", "kind": "mysql", "host": "h", "user": "u"}]),
            "connections[0].database",
        ),
        (
            json!([{"name": "x", "kind": "snowflake", "account": "a", "user": "u",
            "auth_type": "externalbrowser"}]),
            "connections[0].auth_type",
        ),
        (json!([sqlite("a"), sqlite("a")]), "connections[1].name"),
    ];
    for (connections, field) in cases {
        let message = refused(
            connections.clone(),
            &[secret, "123456789", "70000", "rel.db"],
        );
        assert!(message.contains(field), "{connections}: {message}");
    }
}

#[test]
fn too_many_connections_are_refused() {
    let many: Vec<Value> = (0..=MAX_CONNECTIONS)
        .map(|n| sqlite(&format!("c{n}")))
        .collect();
    let message = refused(Value::Array(many), &[]);
    assert!(message.contains("16"), "{message}");
    let fits: Vec<Value> = (0..MAX_CONNECTIONS)
        .map(|n| sqlite(&format!("c{n}")))
        .collect();
    assert!(parse(&params(Value::Array(fits))).unwrap().is_some());
}

#[test]
fn an_empty_list_is_the_hosts_own_empty_set() {
    let host = parse(&params(json!([])))
        .unwrap()
        .expect("an empty set is still a set");
    assert!(host.profiles.is_empty());
}

#[test]
fn applied_connections_replace_the_users_and_resolve_their_secret() {
    use super::super::fixture::Rig;
    use super::super::session_open::line_session;
    use super::support::fresh;
    use saya_config::SecretResolver;

    let rig = Rig::new(&fresh("hc-apply"), vec![]);
    let settings = super::support::settings(&rig, true);
    let mut parts = line_session(&settings, "s1", &rig.folder).unwrap();
    std::sync::Arc::make_mut(&mut parts.runtime)
        .connections
        .profiles
        .insert(
            "saved".into(),
            saya_types::DatabaseProfile::Sqlite {
                path: "/x".into(),
                read_only: true,
            },
        );
    let wire = json!([
        {"name": "my", "kind": "mysql", "host": "h", "database": "d", "user": "u", "password": SENTINEL},
        sqlite("lite"),
    ]);
    super::connections::apply(&mut parts, parse(&params(wire)).unwrap().as_ref());
    let runtime = &parts.runtime;
    let held: Vec<&str> = runtime
        .connections
        .profiles
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        held,
        ["lite", "my"],
        "the user's saved profile is not reachable"
    );
    assert_eq!(parts.overrides.profile.as_deref(), Some("my"));
    assert_eq!(parts.overrides.included_profiles, ["lite"]);
    let saya_types::DatabaseProfile::Mysql {
        password: Some(reference),
        ..
    } = &runtime.connections.profiles["my"]
    else {
        panic!("a mysql profile with a password reference");
    };
    let resolved = runtime.secret_resolver().resolve(reference).unwrap();
    assert_eq!(resolved.expose(), SENTINEL, "the connector can read it");
    assert!(!format!("{runtime:?}").contains(SENTINEL));
    assert!(!format!("{:?}", runtime.connections).contains(SENTINEL));
}

#[tokio::test]
async fn a_connection_failure_never_quotes_the_inline_secret() {
    use saya_config::MapSecretResolver;
    use saya_connectors::{ConnectorOptions, build_connector_with_prompt};

    let one = json!([{"name": "w", "kind": "postgresql", "host": "127.0.0.1", "port": 1,
        "database": "d", "user": "u", "password": SENTINEL}]);
    let host = parse(&params(one)).unwrap().unwrap();
    let resolver = MapSecretResolver::new(host.secrets.clone());
    let options = ConnectorOptions {
        query_timeout_seconds: 1,
        ..Default::default()
    };
    let built = build_connector_with_prompt(&host.profiles[0].1, &resolver, options, false).await;
    let said = match built {
        Err(error) => error.to_string(),
        Ok(connector) => connector.connect().await.unwrap_err().to_string(),
    };
    assert!(!said.contains(SENTINEL), "{said}");
}
