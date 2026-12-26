#[path = "child_composition_parts.rs"]
mod parts;

use super::{CodingError, CodingTask, NativeCodingJob, approval::ChildIssuanceApproval};
use crate::agent::tools::child::{CheckoutProof, ChildComposeRequest, compose_child};
use parts::{follow_up_context, same_checkout};
use saya_harness::coding::{
    context::{ChildBrief, ChildProjectionOptions},
    coordinator::ScheduledChild,
    policy::{ChildAuthorityRequest, RootDelegationInput, RootDelegationScope},
    worktree::{OwnershipInput, verify_in_place_root, verify_owned_checkout},
};

use saya_types::{Capabilities, InvocationId, ManagedCheckoutId, Sha256Digest};
use std::{num::NonZeroU64, sync::Arc};

impl NativeCodingJob {
    /// Composes a child from its verified checkout and returns it with the digest
    /// of the scope it was composed for. A new child's scope is bound separately,
    /// once its whole delegation has composed.
    pub(super) async fn compose_owned_child(
        &self,
        task: CodingTask,
        checkout: ManagedCheckoutId,
        invocation: InvocationId,
        instruction: Option<&str>,
        expected_scope: Option<&Sha256Digest>,
        previous_completion: Option<(&InvocationId, NonZeroU64, &Sha256Digest)>,
    ) -> Result<(ScheduledChild, Sha256Digest), CodingError> {
        let host = &self.application;
        // An in-place job's helpers share the user's own folder; every other
        // job's helpers share its managed checkout. Either way the proof is
        // re-verified at use time, before and after the delegation is bound.
        let in_place_record = if host.is_in_place() {
            Some(self.in_place_record()?)
        } else {
            None
        };
        let proof = match &in_place_record {
            Some(record) => CheckoutProof::InPlace(self.in_place_input(record)),
            None => CheckoutProof::Managed(OwnershipInput {
                store: &host.store,
                service: &host.service,
                repository: host.git_repository("helper")?,
                artifacts: &host.artifacts,
                job_id: self.job_id(),
                checkout_id: &checkout,
            }),
        };
        let before = match &proof {
            CheckoutProof::Managed(ownership) => {
                verify_owned_checkout(ownership, &self.cancellation).await
            }
            CheckoutProof::InPlace(input) => verify_in_place_root(input),
        }
        .map_err(CodingError::owner)?;
        // The helper's type decides its shape: a read-only type is an Analyst
        // the harness narrows to a read-only view of the shared working
        // checkout, a writing one is a write-capable Implementer (the
        // grant is a role fact, not a path list). The shape comes from the
        // job's registry, but the authority below is still narrowed per child
        // from the job's own scope, so a type can only narrow it.
        let shape = super::helper_shape::helper_shape(
            self.helper_agents(),
            &crate::agent::endpoint_ai::helper_ai(&self.application.runtime.resolved),
            &task.subagent_type,
        )?;
        let mut capabilities = Capabilities::default();
        capabilities.workspace_write = shape.write;
        let input = RootDelegationInput {
            job_id: self.job_id().clone(),
            agent_id: task.agent_id.clone(),
            invocation_id: invocation.clone(),
            repository_id: self.repository_id.clone(),
            snapshot_id: self.plan.snapshot_id().clone(),
            managed_checkout_id: Some(checkout.clone()),
            policy_digest: self.policy_digest.clone(),
            revocation_epoch: self.epoch,
            capabilities: capabilities.clone(),
            database_profiles: self.request.database_identities.values().cloned().collect(),
        };
        let approval = ChildIssuanceApproval {
            expected: input.approval_request(),
        };
        let root = RootDelegationScope::approve(input, &approval)
            .await
            .map_err(CodingError::owner)?;
        let after = match &proof {
            CheckoutProof::Managed(ownership) => {
                verify_owned_checkout(ownership, &self.cancellation).await
            }
            CheckoutProof::InPlace(input) => verify_in_place_root(input),
        }
        .map_err(CodingError::owner)?;
        if !same_checkout(&before, &after) {
            return Err(CodingError::NotOwned);
        }
        let config = &host.runtime.resolved;
        // The route the call chose: its profile's endpoint, else the build
        // role's, else the job's own. A type's model names what answers on it;
        // a call's profile brings its own model.
        let extras = self.handles.choices().of(task.agent_id.as_str());
        let endpoint = self.helper_endpoint(&extras)?;
        let options = ChildProjectionOptions {
            model: self.helper_model(&extras, &endpoint, shape.model.clone()),
            profile_names: self.request.database_profiles.clone(),
            agent_limits: super::limits::agent_limits(config),
            answering_limits: super::limits::answering_limits(config),
            request_preflight: None,
        };
        let follow_up_context = follow_up_context(instruction, previous_completion);
        let shell = self.helper_shell_lane(&shape);
        let web = self.helper_web_lane();
        // The helper's MCP lane follows the job's mode, like its shell: the
        // servers start for this helper, under the helper's own caller line,
        // and are closed when the helper ends. A job with no server
        // configured — or a mode that reaches none — composes no lane.
        let mcp = crate::agent::tools::coding::build_for_helper(self, task.agent_id.clone()).await;
        let mut composition = compose_child(ChildComposeRequest {
            proof,
            job_id: self.job_id(),
            cancellation: &self.cancellation,
            // Only an in-place helper has no apply gate to fall back on; a
            // managed child is bounded by its own checkout and authority view.
            write_scope: if host.is_in_place() {
                self.request.assigned_paths()?
            } else {
                None
            },
            root: &root,
            authority: ChildAuthorityRequest::new(
                shape.role,
                capabilities,
                self.request.database_identities.values().cloned().collect(),
            )
            .map_err(CodingError::owner)?,
            project: &self.project,
            brief: ChildBrief {
                // The root's own prompt is this text unredacted; the child gets the same bytes.
                operator_request: Some(self.request.task.clone()),
                task: task.task.clone(),
                dependencies: vec![],
                artifacts: vec![],
            },
            options,
            runtime: &host.runtime,
            program_dir: &host.program_dir,
            shell,
            web,
            mcp,
            endpoint: &endpoint,
            payer: self
                .payer(crate::spending::SpendCall::Helper)
                .for_worker(self.job_id().as_str(), task.agent_id.as_str()),
        })
        .await
        .map_err(CodingError::owner)?;
        // A background worker holds the team's tools and ends its report with
        // what it leaves open.
        let team_link = self.handles.team().link_for(task.agent_id.as_str());
        let instructions = match (shape.instructions.clone(), team_link.is_some()) {
            (Some(own), true) => Some(format!("{own}\n\n{}", super::team::OPEN_ISSUES_INSTRUCTION)),
            (None, true) => Some(super::team::OPEN_ISSUES_INSTRUCTION.to_owned()),
            (own, false) => own,
        };
        if let Some(block) = instructions {
            composition.spec = composition
                .spec
                .with_helper_instructions(block)
                .map_err(CodingError::owner)?;
        }
        if let Some(block) = self.skill_block(&extras.skills)? {
            composition.spec = composition
                .spec
                .with_helper_skills(block)
                .map_err(CodingError::owner)?;
        }
        if let Some(context) = follow_up_context {
            composition.spec = composition
                .spec
                .with_untrusted_follow_up_context(context)
                .map_err(CodingError::owner)?;
        }
        composition.spec =
            composition
                .spec
                .with_actor_correlation(super::create::actor_correlation_digest(&[
                    "child",
                    self.job_id().as_str(),
                    task.agent_id.as_str(),
                    invocation.as_str(),
                ]));
        let provider = endpoint.provider.as_str().to_owned();
        let view = composition.spec.authority();
        let scope = super::create::digest(
            &serde_json::to_vec(&serde_json::json!({
                "task":&task,"job_id":view.job_id(),"agent_id":view.agent_id(),
                "repository_id":view.repository_id(),"snapshot_id":view.snapshot_id(),
                "checkout_id":view.managed_checkout_id(),
                "workspace_write":view.workspace_write(),
                "capabilities":view.capabilities(),"database_profiles":view.database_profiles()
            }))
            .map_err(CodingError::owner)?,
        )?;
        if let Some(expected) = expected_scope
            && expected != &scope
        {
            return Err(CodingError::NotOwned);
        }
        // The coding operations are attached in both modes: they carry the
        // `delete` tool and the private search prefixes, which an in-place
        // helper needs over the shared folder as much as a managed checkout.
        // The job's write ask rides the same factory: a write-shaped call this
        // helper makes is resolved by the job's one mode cell and put to the
        // job's operator under a line that names this helper. A job with no
        // operator has nobody to ask, so it composes none.
        let helper_workspace = std::path::Path::new(before.path().as_str());
        let write_ask =
            crate::agent::tools::write_ask::for_helper(self, &task.agent_id, helper_workspace);
        let factory = composition
            .factory
            .with_team(team_link)
            .with_write_ask(write_ask)
            .with_data_guard(
                Arc::clone(self.data_hold()),
                host.runtime.resolved.ai.clone(),
            )
            .with_tools(self.tools.for_helper())
            .with_coding(Arc::new(super::checks::ChildCodingOperations {
                application: Arc::clone(host),
                job: self.job_id().clone(),
                checkout,
                authority: composition.spec.authority().clone(),
                ledger: self.ledger.clone(),
                records: self.records.clone(),
                before_images: self.before_images(),
                owner_failure: Arc::new(super::NativeOwnerFailureState::default()),
                failed: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            }));
        // The helper's data surface rides the same factory: the profiles the
        // job selected, and the ask when an operator can answer it.
        #[cfg(feature = "databases")]
        let factory =
            factory.with_databases(crate::commands::coding::database::CodingDatabaseTools::new(
                host.runtime.clone(),
                host.store.clone(),
                self.request.database_identities.clone(),
                self.operator_present(),
            ));
        let node = ScheduledChild::new(
            composition.spec,
            if instruction.is_some() {
                vec![]
            } else {
                task.dependencies
            },
            provider,
            Arc::new(factory),
        )
        .map_err(CodingError::owner)?;
        // The helper's own tool calls join the parent run's stream, stamped with
        // its id, when the surface running this turn draws a helper's work by
        // its caller (`02` §3.6). A surface that stated no stream — every job
        // surface — keeps the child's events on its own progress channel.
        let node = match self.helper_forward() {
            Some(sink) => node.forwarding(sink),
            None => node,
        };
        Ok((node, scope))
    }
}
