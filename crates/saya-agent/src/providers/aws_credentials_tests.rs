//! Credential resolution uses an injected environment lookup and explicit temp
//! files, so no test touches process-global state.

use super::aws_credentials::{
    AwsCredential, AwsCredentialError, AwsCredentialSource, MAX_CREDENTIALS_FILE_BYTES,
    resolve_aws_credentials,
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

static NEXT: AtomicU32 = AtomicU32::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "saya-aws-cred-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }

    fn file(&self, rel: &str, text: &str) -> PathBuf {
        let path = self.0.join(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("parent dir");
        fs::write(&path, text).expect("write");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |key| map.get(key).cloned()
}

fn path_str(path: &Path) -> &str {
    path.to_str().expect("utf-8 path")
}

const FILE: &str = "# comment\n[default]\naws_access_key_id = AKDEFAULT\naws_secret_access_key=SECRETDEFAULT\n\n\
; other\n[work]\r\naws_access_key_id=AKWORK\r\naws_secret_access_key = SECRETWORK\r\naws_session_token = TOKWORK\nregion=eu-west-1\n";

fn keys(resolved: &super::aws_credentials::ResolvedAwsCredentials) -> (&str, &str, Option<&str>) {
    match &resolved.credential {
        AwsCredential::Keys {
            access_key,
            secret_key,
            session_token,
        } => (
            access_key,
            secret_key.expose(),
            session_token.as_ref().map(|t| t.expose()),
        ),
        AwsCredential::BearerToken(_) => panic!("expected keys"),
    }
}

#[test]
fn bearer_token_wins_over_env_keys() {
    let got = resolve_aws_credentials(
        None,
        &env(&[
            ("AWS_BEARER_TOKEN_BEDROCK", "bearer-value"),
            ("AWS_ACCESS_KEY_ID", "AK"),
            ("AWS_SECRET_ACCESS_KEY", "SK"),
        ]),
    )
    .expect("resolves");
    assert_eq!(got.source, AwsCredentialSource::BedrockApiKeyEnv);
    assert!(
        matches!(&got.credential, AwsCredential::BearerToken(t) if t.expose() == "bearer-value")
    );
}

#[test]
fn env_keys_carry_session_token_and_beat_the_file() {
    let dir = TempDir::new();
    let file = dir.file("creds", FILE);
    let got = resolve_aws_credentials(
        None,
        &env(&[
            ("AWS_ACCESS_KEY_ID", "AKENV"),
            ("AWS_SECRET_ACCESS_KEY", "SKENV"),
            ("AWS_SESSION_TOKEN", "TOKENV"),
            ("AWS_SHARED_CREDENTIALS_FILE", path_str(&file)),
        ]),
    )
    .expect("resolves");
    assert_eq!(got.source, AwsCredentialSource::Env);
    assert_eq!(keys(&got), ("AKENV", "SKENV", Some("TOKENV")));
}

#[test]
fn empty_env_values_count_as_unset() {
    let err = resolve_aws_credentials(
        None,
        &env(&[
            ("AWS_BEARER_TOKEN_BEDROCK", ""),
            ("AWS_ACCESS_KEY_ID", ""),
            ("AWS_SECRET_ACCESS_KEY", ""),
        ]),
    )
    .expect_err("nothing set");
    assert!(matches!(err, AwsCredentialError::NotFound { .. }));
}

#[test]
fn half_set_env_names_the_missing_variable() {
    let err = resolve_aws_credentials(None, &env(&[("AWS_ACCESS_KEY_ID", "AKSECRETISH")]))
        .expect_err("incomplete");
    assert!(
        matches!(&err, AwsCredentialError::IncompleteEnv { missing } if *missing == "AWS_SECRET_ACCESS_KEY")
    );
    assert!(!err.to_string().contains("AKSECRETISH"));
}

#[test]
fn default_profile_from_explicit_file() {
    let dir = TempDir::new();
    let file = dir.file("creds", FILE);
    let got = resolve_aws_credentials(
        None,
        &env(&[("AWS_SHARED_CREDENTIALS_FILE", path_str(&file))]),
    )
    .expect("resolves");
    assert_eq!(keys(&got), ("AKDEFAULT", "SECRETDEFAULT", None));
    assert_eq!(
        got.source,
        AwsCredentialSource::SharedFile {
            path: file,
            profile: "default".into()
        }
    );
}

#[test]
fn named_profile_reads_only_its_section() {
    let dir = TempDir::new();
    let file = dir.file("creds", FILE);
    let got = resolve_aws_credentials(
        None,
        &env(&[
            ("AWS_SHARED_CREDENTIALS_FILE", path_str(&file)),
            ("AWS_PROFILE", "work"),
        ]),
    )
    .expect("resolves");
    assert_eq!(keys(&got), ("AKWORK", "SECRETWORK", Some("TOKWORK")));
}

#[test]
fn home_fallback_uses_dot_aws_credentials() {
    let dir = TempDir::new();
    dir.file(".aws/credentials", FILE);
    let got = resolve_aws_credentials(None, &env(&[("HOME", path_str(&dir.0))])).expect("resolves");
    assert_eq!(keys(&got).0, "AKDEFAULT");
    assert!(got.source.to_string().contains("credentials"));
}

#[test]
fn missing_profile_and_incomplete_profile_are_distinct_errors() {
    let dir = TempDir::new();
    let file = dir.file("creds", "[half]\naws_access_key_id=AKHALF\n");
    let at = |profile: &str| {
        resolve_aws_credentials(
            None,
            &env(&[
                ("AWS_SHARED_CREDENTIALS_FILE", path_str(&file)),
                ("AWS_PROFILE", profile),
            ]),
        )
        .expect_err("fails")
    };
    assert!(matches!(
        at("nope"),
        AwsCredentialError::ProfileNotFound { .. }
    ));
    let incomplete = at("half");
    assert!(
        matches!(&incomplete, AwsCredentialError::IncompleteProfile { missing, .. } if *missing == "aws_secret_access_key")
    );
}

#[test]
fn oversized_credentials_file_is_refused() {
    let dir = TempDir::new();
    let big = format!(
        "[default]\n{}",
        "# pad\n".repeat(MAX_CREDENTIALS_FILE_BYTES as usize / 6 + 8)
    );
    let file = dir.file("creds", &big);
    let err = resolve_aws_credentials(
        None,
        &env(&[("AWS_SHARED_CREDENTIALS_FILE", path_str(&file))]),
    )
    .expect_err("too big");
    assert!(matches!(err, AwsCredentialError::FileTooLarge { .. }));
}

#[test]
fn unreadable_explicit_file_is_a_read_error_and_no_sources_is_not_found() {
    let dir = TempDir::new();
    let missing = dir.0.join("absent");
    let err = resolve_aws_credentials(
        None,
        &env(&[("AWS_SHARED_CREDENTIALS_FILE", path_str(&missing))]),
    )
    .expect_err("absent");
    assert!(matches!(err, AwsCredentialError::FileRead { .. }));
    let none =
        resolve_aws_credentials(None, &env(&[("HOME", path_str(&dir.0))])).expect_err("none");
    let text = none.to_string();
    assert!(text.contains("AWS_BEARER_TOKEN_BEDROCK") && text.contains("AWS_ACCESS_KEY_ID"));
}

#[test]
fn debug_and_errors_never_print_secret_values() {
    let dir = TempDir::new();
    let file = dir.file("creds", FILE);
    let got = resolve_aws_credentials(
        None,
        &env(&[
            ("AWS_SHARED_CREDENTIALS_FILE", path_str(&file)),
            ("AWS_PROFILE", "work"),
        ]),
    )
    .expect("resolves");
    let shown = format!("{got:?}");
    for secret in ["SECRETWORK", "TOKWORK"] {
        assert!(!shown.contains(secret), "{shown}");
    }
    let bearer =
        resolve_aws_credentials(None, &env(&[("AWS_BEARER_TOKEN_BEDROCK", "bearer-value")]))
            .expect("ok");
    assert!(!format!("{bearer:?}").contains("bearer-value"));
}

#[test]
fn a_stated_profile_wins_over_the_environment_profile() {
    let dir = TempDir::new();
    let file = dir.file("creds", FILE);
    let got = resolve_aws_credentials(
        Some("default"),
        &env(&[
            ("AWS_SHARED_CREDENTIALS_FILE", path_str(&file)),
            ("AWS_PROFILE", "work"),
        ]),
    )
    .expect("resolves");
    assert_eq!(keys(&got).0, "AKDEFAULT");
    assert_eq!(
        got.source,
        AwsCredentialSource::SharedFile {
            path: file,
            profile: "default".into()
        }
    );
}
