//! AWS credential resolution for Bedrock: API-key bearer, environment keys,
//! then a static-key profile in the shared credentials file. SSO, assume-role,
//! `credential_process`, and instance metadata are not read. The environment is
//! an injected lookup so callers (and tests) never depend on process state, and
//! no secret value reaches `Debug`, `Display`, or an error.

use std::{
    fmt,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};
use thiserror::Error;

/// The shared credentials file is small; anything larger is refused unread.
pub(crate) const MAX_CREDENTIALS_FILE_BYTES: u64 = 65_536;

const BEARER_VAR: &str = "AWS_BEARER_TOKEN_BEDROCK";
const ACCESS_VAR: &str = "AWS_ACCESS_KEY_ID";
const SECRET_VAR: &str = "AWS_SECRET_ACCESS_KEY";
const TOKEN_VAR: &str = "AWS_SESSION_TOKEN";

/// A secret string whose `Debug` is redacted.
pub(crate) struct Secret(String);

impl Secret {
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

#[derive(Debug)]
pub(crate) enum AwsCredential {
    /// Bedrock API key: sent as a bearer token, no signing.
    BearerToken(Secret),
    Keys {
        access_key: String,
        secret_key: Secret,
        session_token: Option<Secret>,
    },
}

/// Where a credential came from, for doctor output. Never holds a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AwsCredentialSource {
    BedrockApiKeyEnv,
    Env,
    SharedFile { path: PathBuf, profile: String },
}

impl fmt::Display for AwsCredentialSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BedrockApiKeyEnv => write!(f, "environment variable {BEARER_VAR}"),
            Self::Env => write!(f, "environment variables {ACCESS_VAR} and {SECRET_VAR}"),
            Self::SharedFile { path, profile } => {
                write!(f, "profile [{profile}] in {}", path.display())
            }
        }
    }
}

#[derive(Debug)]
pub(crate) struct ResolvedAwsCredentials {
    pub(crate) credential: AwsCredential,
    pub(crate) source: AwsCredentialSource,
}

#[derive(Debug, Error)]
pub(crate) enum AwsCredentialError {
    #[error(
        "no AWS credentials found; tried {BEARER_VAR}, {ACCESS_VAR}/{SECRET_VAR}, and {tried}. \
         For SSO or assume-role, export keys with `aws configure export-credentials --format env`"
    )]
    NotFound { tried: String },
    #[error("{missing} is not set but the other half of the AWS key pair is")]
    IncompleteEnv { missing: &'static str },
    #[error("cannot read AWS credentials file {}: {reason}", path.display())]
    FileRead { path: PathBuf, reason: String },
    #[error("AWS credentials file {} is larger than {MAX_CREDENTIALS_FILE_BYTES} bytes", path.display())]
    FileTooLarge { path: PathBuf },
    #[error("profile [{profile}] not found in {}", path.display())]
    ProfileNotFound { path: PathBuf, profile: String },
    #[error("profile [{profile}] in {} has no {missing}", path.display())]
    IncompleteProfile {
        path: PathBuf,
        profile: String,
        missing: &'static str,
    },
}

/// Resolve credentials in order: Bedrock bearer, env keys, shared file.
pub(crate) fn resolve_aws_credentials(
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<ResolvedAwsCredentials, AwsCredentialError> {
    let get = |key: &str| env(key).filter(|v| !v.trim().is_empty());
    if let Some(token) = get(BEARER_VAR) {
        return Ok(ResolvedAwsCredentials {
            credential: AwsCredential::BearerToken(Secret(token)),
            source: AwsCredentialSource::BedrockApiKeyEnv,
        });
    }
    match (get(ACCESS_VAR), get(SECRET_VAR)) {
        (Some(access_key), Some(secret)) => {
            return Ok(ResolvedAwsCredentials {
                credential: AwsCredential::Keys {
                    access_key,
                    secret_key: Secret(secret),
                    session_token: get(TOKEN_VAR).map(Secret),
                },
                source: AwsCredentialSource::Env,
            });
        }
        (Some(_), None) => {
            return Err(AwsCredentialError::IncompleteEnv {
                missing: SECRET_VAR,
            });
        }
        (None, Some(_)) => {
            return Err(AwsCredentialError::IncompleteEnv {
                missing: ACCESS_VAR,
            });
        }
        (None, None) => {}
    }
    let explicit = get("AWS_SHARED_CREDENTIALS_FILE").map(PathBuf::from);
    let path = explicit.clone().or_else(|| {
        let home = get("HOME").or_else(|| get("USERPROFILE"))?;
        Some(Path::new(&home).join(".aws").join("credentials"))
    });
    let tried = match &path {
        Some(p) => format!("the shared credentials file {}", p.display()),
        None => "the shared credentials file (no HOME)".to_owned(),
    };
    let Some(path) = path else {
        return Err(AwsCredentialError::NotFound { tried });
    };
    if explicit.is_none() && !path.exists() {
        return Err(AwsCredentialError::NotFound { tried });
    }
    let profile = get("AWS_PROFILE").unwrap_or_else(|| "default".to_owned());
    let text = read_bounded(&path)?;
    profile_keys(&text, &profile, &path)
}

fn read_bounded(path: &Path) -> Result<String, AwsCredentialError> {
    let read_err = |e: std::io::Error| AwsCredentialError::FileRead {
        path: path.to_owned(),
        reason: e.kind().to_string(),
    };
    let file = File::open(path).map_err(read_err)?;
    let mut bytes = Vec::new();
    file.take(MAX_CREDENTIALS_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(read_err)?;
    if bytes.len() as u64 > MAX_CREDENTIALS_FILE_BYTES {
        return Err(AwsCredentialError::FileTooLarge {
            path: path.to_owned(),
        });
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Minimal INI reader: `[section]`, `key = value`, `#`/`;` comments. Only the
/// requested section's three static-key entries are kept.
fn profile_keys(
    text: &str,
    profile: &str,
    path: &Path,
) -> Result<ResolvedAwsCredentials, AwsCredentialError> {
    let (mut found, mut in_section) = (false, false);
    let (mut access, mut secret, mut token) = (None, None, None);
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_section = name.trim() == profile;
            found |= in_section;
        } else if in_section && let Some((key, value)) = line.split_once('=') {
            let value = value.trim().to_owned();
            match key.trim() {
                "aws_access_key_id" => access = Some(value),
                "aws_secret_access_key" => secret = Some(value),
                "aws_session_token" => token = Some(value),
                _ => {}
            }
        }
    }
    let at = |missing| AwsCredentialError::IncompleteProfile {
        path: path.to_owned(),
        profile: profile.to_owned(),
        missing,
    };
    if !found {
        return Err(AwsCredentialError::ProfileNotFound {
            path: path.to_owned(),
            profile: profile.to_owned(),
        });
    }
    let access_key = access
        .filter(|v| !v.is_empty())
        .ok_or_else(|| at("aws_access_key_id"))?;
    let secret = secret
        .filter(|v| !v.is_empty())
        .ok_or_else(|| at("aws_secret_access_key"))?;
    Ok(ResolvedAwsCredentials {
        credential: AwsCredential::Keys {
            access_key,
            secret_key: Secret(secret),
            session_token: token.filter(|v| !v.is_empty()).map(Secret),
        },
        source: AwsCredentialSource::SharedFile {
            path: path.to_owned(),
            profile: profile.to_owned(),
        },
    })
}
