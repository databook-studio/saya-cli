use super::*;

impl CloudRoute {
    pub const fn display(self) -> &'static str {
        match self {
            Self::Azure => "Azure OpenAI",
        }
    }

    /// What is still missing for this route to send a request, as lines for
    /// `saya config doctor`. Names settings, never values.
    pub fn problems(self, base_url: Option<&str>, cloud: Option<&ResolvedCloud>) -> Vec<String> {
        let mut problems = Vec::new();
        if base_url.is_none_or(|url| url.trim().is_empty()) {
            problems.push(
                "ai.base_url is not set: use your Azure OpenAI resource root, \
                 https://<resource>.openai.azure.com"
                    .to_owned(),
            );
        }
        let cloud = cloud.cloned().unwrap_or_default();
        match cloud.auth.unwrap_or(CloudAuth::Key) {
            CloudAuth::Key => {}
            CloudAuth::Entra if cloud.credentials.is_some() => {}
            CloudAuth::Entra => {
                let missing: Vec<&str> = [
                    ("ai.cloud.tenant_id", cloud.tenant_id.is_some()),
                    ("ai.cloud.client_id", cloud.client_id.is_some()),
                    ("ai.cloud.client_secret", cloud.client_secret.is_some()),
                ]
                .into_iter()
                .filter_map(|(name, present)| (!present).then_some(name))
                .collect();
                if missing.len() == 3 {
                    problems.push(
                        "auth = \"entra\" needs ai.cloud.credentials (a ready access token) or \
                         ai.cloud.tenant_id, ai.cloud.client_id and ai.cloud.client_secret"
                            .to_owned(),
                    );
                } else if !missing.is_empty() {
                    problems.push(format!(
                        "auth = \"entra\" is missing {}",
                        missing.join(", ")
                    ));
                }
            }
            other => problems.push(format!(
                "auth = \"{}\" is not an Azure OpenAI setting; use \"key\" or \"entra\"",
                other.as_str()
            )),
        }
        problems
    }

    /// Where each credential comes from, by redacted reference label.
    pub fn credential_lines(
        self,
        api_key: Option<&SecretRef>,
        cloud: Option<&ResolvedCloud>,
    ) -> Vec<String> {
        let cloud = cloud.cloned().unwrap_or_default();
        let auth = cloud.auth.unwrap_or(CloudAuth::Key);
        let mut sources = Vec::new();
        match auth {
            CloudAuth::Key => sources.push(match api_key {
                Some(key) => format!("API key from {}", key.redacted_label()),
                None => "no API key reference is set".to_owned(),
            }),
            _ => {
                if let Some(token) = cloud.credentials.as_ref() {
                    sources.push(format!("ready token from {}", token.redacted_label()));
                }
                if let Some(secret) = cloud.client_secret.as_ref() {
                    sources.push(format!("client secret from {}", secret.redacted_label()));
                }
            }
        }
        vec![format!(
            "ai cloud: {} auth {}{}{}",
            self.display(),
            auth.as_str(),
            if sources.is_empty() { "" } else { ", " },
            sources.join(", ")
        )]
    }
}
