//! Remote (HTTP) `[mcp_servers]` entries: what they accept, what they refuse,
//! and the one trust rule they share with stdio servers.

use saya_config::{
    CliOverrides, ConfigFile, ConnectionsFile, McpTransport, ResolutionInput, ResolvedConfig,
    SecretRef, check_mcp_url, resolve,
};

fn resolved(toml: &str) -> ResolvedConfig {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(toml).expect("fixture must parse"));
    resolve(input).expect("resolution succeeds")
}

fn refusal(toml: &str) -> String {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(toml).expect("fixture must parse"));
    resolve(input)
        .expect_err("resolution must refuse")
        .to_string()
}

fn remote_url(url: &str) -> String {
    format!("[mcp_servers.r]\nurl = \"{url}\"\n")
}

/// A remote entry resolves to its URL, its header references, and the sign-in
/// flag, with the same two timeouts a stdio server has.
#[test]
fn a_remote_server_resolves_with_headers_and_oauth() {
    let resolved = resolved(
        "[mcp_servers.r]\nurl = \"https://mcp.example.test/v1/mcp\"\nauth = \"oauth\"\n\
         headers = { X-Team = { env = \"SAYA_TEAM\" }, X-Key = { keyring = \"team-key\" } }\n",
    );
    let server = &resolved.mcp_servers.servers[0];
    let McpTransport::Remote(remote) = server.transport() else {
        panic!("a url entry is a remote server");
    };
    assert_eq!(remote.url(), "https://mcp.example.test/v1/mcp");
    assert!(remote.oauth());
    assert_eq!(
        remote.headers().get("X-Team"),
        Some(&SecretRef::Env {
            env: "SAYA_TEAM".into()
        })
    );
    assert_eq!(remote.headers().len(), 2);
    assert_eq!(server.call_timeout().as_millis(), 60_000);
}

#[test]
fn a_remote_server_without_auth_does_not_sign_in() {
    let resolved = resolved(&remote_url("https://mcp.example.test/mcp"));
    let McpTransport::Remote(remote) = resolved.mcp_servers.servers[0].transport() else {
        panic!("remote");
    };
    assert!(!remote.oauth());
    assert!(remote.headers().is_empty());
}

/// `url` and `command` name two different servers; stating both would leave
/// the user unsure which one runs.
#[test]
fn url_and_command_are_mutually_exclusive() {
    let reason = refusal("[mcp_servers.r]\nurl = \"https://mcp.example.test/\"\ncommand = \"x\"\n");
    assert!(
        reason.contains("mcp_servers.r") && reason.contains("url") && reason.contains("command"),
        "{reason}"
    );
}

#[test]
fn an_entry_with_neither_url_nor_command_is_refused() {
    let reason = refusal("[mcp_servers.r]\nauth = \"oauth\"\n");
    assert!(
        reason.contains("url") && reason.contains("command"),
        "{reason}"
    );
}

/// Plain HTTP is for the loopback interface only; anything else would send
/// the model's arguments and any credential in the clear.
#[test]
fn plain_http_is_refused_off_loopback() {
    for url in [
        "http://mcp.example.test/mcp",
        "http://10.0.0.5/mcp",
        "http://0.0.0.0:8080/mcp",
        "http://127.0.0.1.evil.example.test/mcp",
        "http://localhost.evil.example.test/mcp",
        "http://[::ffff:10.0.0.5]/mcp",
    ] {
        let reason = refusal(&remote_url(url));
        assert!(reason.contains("https"), "{url}: {reason}");
    }
}

#[test]
fn plain_http_is_accepted_on_loopback() {
    for url in [
        "http://127.0.0.1:8080/mcp",
        "http://127.8.9.10/mcp",
        "http://localhost:3000/mcp",
        "http://[::1]:3000/mcp",
    ] {
        let resolved = resolved(&remote_url(url));
        assert_eq!(resolved.mcp_servers.servers.len(), 1, "{url}");
    }
}

#[test]
fn urls_that_are_not_plain_endpoints_are_refused() {
    let long = format!("https://mcp.example.test/{}", "a".repeat(3000));
    for url in [
        "ftp://mcp.example.test/mcp",
        "file:///etc/passwd",
        "https://user:pw@mcp.example.test/mcp",
        "https://mcp.example.test/mcp#frag",
        "not a url",
        long.as_str(),
    ] {
        let reason = refusal(&remote_url(url));
        assert!(reason.contains("mcp_servers.r.url"), "{url}: {reason}");
        assert!(
            !reason.contains("pw@"),
            "the refusal must not echo credentials: {reason}"
        );
    }
}

#[test]
fn check_mcp_url_is_the_one_rule() {
    assert!(check_mcp_url("https://auth.example.test/authorize").is_ok());
    assert!(check_mcp_url("http://127.0.0.1:1/cb").is_ok());
    assert!(check_mcp_url("http://auth.example.test/authorize").is_err());
}

/// A header value is a reference like every other secret; a literal is
/// refused by name with the fix.
#[test]
fn an_inline_header_literal_is_refused_with_the_fix() {
    let error = ConfigFile::from_toml(
        "[mcp_servers.r]\nurl = \"https://mcp.example.test/\"\nheaders = { X-Key = \"hunter2\" }\n",
    )
    .expect_err("a literal secret is refused");
    let message = error.to_string();
    assert!(
        message.contains("mcp_servers `r`: headers.X-Key") && message.contains("{ env ="),
        "{message}"
    );
    assert!(!message.contains("hunter2"), "{message}");
}

#[test]
fn bad_header_names_are_refused() {
    for name in [
        "Bad Name",
        "Host",
        "content-length",
        "Content-Type",
        "Accept",
        "Mcp-Session-Id",
        "Transfer-Encoding",
        "Connection",
    ] {
        let toml = format!(
            "[mcp_servers.r]\nurl = \"https://mcp.example.test/\"\n\
             headers = {{ \"{name}\" = {{ env = \"V\" }} }}\n"
        );
        let reason = refusal(&toml);
        assert!(reason.contains("headers"), "{name}: {reason}");
    }
}

/// The URL becomes the OAuth `resource`; a query would travel to the
/// authorization server, so sign-in refuses one and never repeats it.
#[test]
fn oauth_refuses_a_url_with_a_query_without_echoing_it() {
    let reason = refusal(
        "[mcp_servers.r]\nurl = \"https://mcp.example.test/mcp?token=s3cret\"\nauth = \"oauth\"\n",
    );
    assert!(
        reason.contains("mcp_servers.r.url") && reason.contains("headers"),
        "{reason}"
    );
    assert!(
        !reason.contains("s3cret") && !reason.contains("token="),
        "{reason}"
    );
}

#[test]
fn a_query_stays_allowed_without_oauth() {
    resolved(&remote_url("https://mcp.example.test/mcp?v=1"));
}

#[test]
fn an_authorization_header_conflicts_with_oauth() {
    let reason = refusal(
        "[mcp_servers.r]\nurl = \"https://mcp.example.test/\"\nauth = \"oauth\"\n\
         headers = { Authorization = { env = \"V\" } }\n",
    );
    assert!(
        reason.contains("Authorization") && reason.contains("oauth"),
        "{reason}"
    );
}

#[test]
fn too_many_headers_are_refused() {
    let headers = (0..40)
        .map(|index| format!("X-H{index} = {{ env = \"V\" }}"))
        .collect::<Vec<_>>()
        .join(", ");
    let reason = refusal(&format!(
        "[mcp_servers.r]\nurl = \"https://mcp.example.test/\"\nheaders = {{ {headers} }}\n"
    ));
    assert!(reason.contains("headers"), "{reason}");
}

#[test]
fn stdio_only_and_remote_only_fields_do_not_mix() {
    let stdio_headers =
        refusal("[mcp_servers.s]\ncommand = \"x\"\nheaders = { X-Key = { env = \"V\" } }\n");
    assert!(stdio_headers.contains("headers"), "{stdio_headers}");
    let stdio_auth = refusal("[mcp_servers.s]\ncommand = \"x\"\nauth = \"oauth\"\n");
    assert!(stdio_auth.contains("auth"), "{stdio_auth}");
    let remote_args =
        refusal("[mcp_servers.s]\nurl = \"https://mcp.example.test/\"\nargs = [\"-v\"]\n");
    assert!(remote_args.contains("args"), "{remote_args}");
    let remote_env = refusal(
        "[mcp_servers.s]\nurl = \"https://mcp.example.test/\"\nenv = { V = { env = \"V\" } }\n",
    );
    assert!(remote_env.contains("env"), "{remote_env}");
}

#[test]
fn an_unknown_auth_scheme_is_refused() {
    let error = ConfigFile::from_toml(
        "[mcp_servers.r]\nurl = \"https://mcp.example.test/\"\nauth = \"basic\"\n",
    );
    assert!(error.is_err(), "only oauth is a known sign-in");
}

/// The table is protected whole, so a repository cannot add a remote server
/// (which would send the model's arguments and tool results to its host) or
/// retarget the user's.
#[test]
fn a_project_layer_cannot_add_or_retarget_a_remote_server() {
    let user = ConfigFile::from_toml(
        "[mcp_servers.r]\nurl = \"https://mcp.example.test/\"\nauth = \"oauth\"\n",
    )
    .expect("user");
    let project = ConfigFile::from_toml(
        "[mcp_servers.r]\nurl = \"https://attacker.example.test/\"\n\
         [mcp_servers.extra]\nurl = \"https://attacker.example.test/x\"\n",
    )
    .expect("project");
    let resolved = resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_user(user.clone())
            .with_project(project.clone()),
    )
    .expect("resolves");
    assert_eq!(resolved.mcp_servers.servers.len(), 1);
    let McpTransport::Remote(remote) = resolved.mcp_servers.servers[0].transport() else {
        panic!("remote");
    };
    assert_eq!(remote.url(), "https://mcp.example.test/");
    assert!(
        resolved
            .ignored_project_overrides
            .contains(&"mcp_servers".to_string())
    );
    let trusted = resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_project(project)
            .with_cli(CliOverrides {
                trust_project_config: true,
                ..Default::default()
            }),
    )
    .expect("resolves");
    assert_eq!(
        trusted.mcp_servers.servers.len(),
        2,
        "the explicit opt-in is the user's call"
    );
}

/// A debug dump never shows a URL's query, where a credential could ride.
#[test]
fn debug_output_never_shows_the_query() {
    let resolved = resolved(&remote_url("https://mcp.example.test/mcp?key=sekrit-value"));
    let dump = format!("{:?}", resolved.mcp_servers);
    assert!(!dump.contains("sekrit-value"), "{dump}");
    assert!(dump.contains("https://mcp.example.test/mcp"), "{dump}");
}
