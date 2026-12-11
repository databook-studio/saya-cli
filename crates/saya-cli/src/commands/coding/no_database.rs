//! The job's data surface in a build without the `databases` feature: absent.
//!
//! A job carries an optional data surface; without the feature it never
//! exists, so [`CodingDatabaseTools`] has no value and no name routes to it.

use saya_agent::{ToolDefinition, ToolError, ToolExecutionContext};
use saya_harness::coding::policy::ChildAuthorityView;
use serde_json::Value;

/// Whether `name` is served by the job's data surface: never.
pub(crate) fn routes_here(_name: &str) -> bool {
    false
}

/// The job's data surface. Uninhabited: no job in this build has one.
pub(crate) enum CodingDatabaseTools {}

impl CodingDatabaseTools {
    pub(crate) fn definitions(&self, _view: Option<&ChildAuthorityView>) -> Vec<ToolDefinition> {
        match *self {}
    }

    pub(crate) fn ask_result(&self) -> Option<Value> {
        match *self {}
    }

    pub(crate) async fn execute(
        &self,
        _view: Option<&ChildAuthorityView>,
        _name: &str,
        _arguments: Value,
        _context: ToolExecutionContext,
    ) -> Result<Value, ToolError> {
        match *self {}
    }
}

impl super::NativeCodingJob {
    /// The job's data surface: none in this build.
    pub(crate) fn databases(&self) -> Option<CodingDatabaseTools> {
        None
    }
}

use super::{CodingApplication, CodingError, CodingJobRequest};
use crate::config::runtime::RuntimeConfig;
use saya_types::ProfileIdentity;
use std::collections::BTreeMap;

/// No profile has a local path to bind: nothing to do.
pub(in crate::commands::coding) fn bind_local_profiles(
    _runtime: &mut RuntimeConfig,
) -> Result<(), CodingError> {
    Ok(())
}

impl CodingApplication {
    /// A job selects no database in this build; a request that names one is
    /// invalid.
    pub(in crate::commands::coding) fn database_selection(
        &self,
        request: &CodingJobRequest,
    ) -> Result<BTreeMap<String, ProfileIdentity>, CodingError> {
        if request.database_profiles.is_empty() {
            Ok(BTreeMap::new())
        } else {
            Err(CodingError::InvalidRequest)
        }
    }
}
