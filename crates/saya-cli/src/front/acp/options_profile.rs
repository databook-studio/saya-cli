//! The `profile` config option.

use serde_json::Value;

use super::super::session::Session;

pub(super) fn option(_session: &Session) -> Option<Value> {
    None
}

impl Session {
    pub(super) async fn set_profile(&self, _value: &str) -> Result<(), String> {
        Err("profile is not offered".to_owned())
    }
}
