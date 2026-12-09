use super::*;

pub(crate) fn resolve(file: Option<&CloudFile>) -> Result<Option<ResolvedCloud>, ConfigError> {
    let Some(file) = file else {
        return Ok(None);
    };
    let identifier = |field, value: &Option<String>| check(field, value, is_identifier_char);
    identifier("region", &file.region)?;
    identifier("profile", &file.profile)?;
    identifier("project", &file.project)?;
    identifier("location", &file.location)?;
    identifier("api_version", &file.api_version)?;
    identifier("tenant_id", &file.tenant_id)?;
    identifier("client_id", &file.client_id)?;
    check("scope", &file.scope, |c| {
        !c.is_whitespace() && !c.is_control()
    })?;
    if let Some(host) = file.authority_host.as_deref() {
        check("authority_host", &file.authority_host, |c| !c.is_control())?;
        require_authority(host)?;
    }
    for (field, reference) in [
        ("credentials", file.credentials.as_ref()),
        ("client_secret", file.client_secret.as_ref()),
    ] {
        if let Some(reference) = reference {
            let name = match reference {
                SecretRef::Env { env } => env,
                SecretRef::File { file } => file,
                SecretRef::Keyring { keyring } => keyring,
            };
            check(field, &Some(name.clone()), |c| !c.is_control())?;
        }
    }
    Ok(Some(ResolvedCloud {
        region: file.region.clone(),
        profile: file.profile.clone(),
        project: file.project.clone(),
        location: file.location.clone(),
        api_version: file.api_version.clone(),
        auth: file.auth,
        credentials: file.credentials.clone(),
        tenant_id: file.tenant_id.clone(),
        client_id: file.client_id.clone(),
        client_secret: file.client_secret.clone(),
        authority_host: file.authority_host.clone(),
        scope: file.scope.clone(),
    }))
}

fn is_identifier_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '-')
}

/// Non-empty, within the shared string bound, and made only of `allowed`
/// characters. The error names the field, never the value.
fn check(
    field: &'static str,
    value: &Option<String>,
    allowed: impl Fn(char) -> bool,
) -> Result<(), ConfigError> {
    let Some(value) = value else {
        return Ok(());
    };
    let reason = if value.trim().is_empty() {
        "is empty; remove it or give it a value"
    } else if value.chars().count() > MAX_ENDPOINT_STRING_CHARS {
        "is longer than the 2048-character limit"
    } else if !value.chars().all(allowed) {
        "has characters this setting does not accept (identifiers use letters, digits and . _ : -)"
    } else {
        return Ok(());
    };
    Err(ConfigError::InvalidCloudSetting { field, reason })
}

/// The token authority is where a client secret is sent: `https`, or plain
/// `http` only to a loopback address; no embedded credentials, query or
/// fragment.
fn require_authority(value: &str) -> Result<(), ConfigError> {
    let invalid = |reason| ConfigError::InvalidCloudSetting {
        field: "authority_host",
        reason,
    };
    let url = url::Url::parse(value).map_err(|_| invalid("is not a URL; use https://host"))?;
    let loopback = match url.host() {
        Some(url::Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => return Err(invalid("has no host")),
    };
    match url.scheme() {
        "https" => {}
        "http" if loopback => {}
        _ => return Err(invalid("must be https (http only to a loopback address)")),
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(invalid("must not carry credentials"));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(invalid("must not carry a query or a fragment"));
    }
    Ok(())
}
