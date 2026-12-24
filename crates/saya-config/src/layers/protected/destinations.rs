//! What decides which company a request goes to: the provider, the protocol
//! and the role bindings. The key follows the provider, so both come from the
//! same trust level.

use crate::{ConfigFile, OpenAiApi, ProviderName, RolesFile};

pub(super) struct ProtectedDestinations {
    provider: Option<ProviderName>,
    api: Option<OpenAiApi>,
    roles: RolesFile,
}

pub(super) fn snapshot(file: &ConfigFile) -> ProtectedDestinations {
    ProtectedDestinations {
        provider: file.ai.provider,
        api: file.ai.api,
        roles: file.ai.roles.clone(),
    }
}

pub(super) fn revert(file: &mut ConfigFile, before: &ProtectedDestinations) -> Vec<String> {
    let mut ignored = Vec::new();
    if file.ai.provider != before.provider {
        file.ai.provider = before.provider;
        ignored.push("ai.provider".into());
    }
    if file.ai.api != before.api {
        file.ai.api = before.api;
        ignored.push("ai.api".into());
    }
    if file.ai.roles != before.roles {
        file.ai.roles = before.roles.clone();
        ignored.push("ai.roles".into());
    }
    ignored
}
