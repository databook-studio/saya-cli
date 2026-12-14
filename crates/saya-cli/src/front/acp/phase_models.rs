//! Models per phase over the protocol: the phases' placements, the switch a
//! mode change makes (said to the host), and the per-chat choice of a phase's
//! endpoint. The state moves in `interactive::session::phase`; this is how a
//! host sees and asks for it.

use std::rc::Rc;

use saya_agent::PermissionMode;
use serde_json::{Value, json};

use crate::front::acp::server::Server;
use crate::front::acp::session::Session;
use crate::front::acp::setup_plan_v2::Refusal;
use crate::front::acp::updates::one_line;
use crate::front::acp::wire::{self, BUSY, INVALID_PARAMS, RESOURCE_NOT_FOUND};
use crate::interactive::session::phase::{self, Phase, PhaseSwitch, PhaseView, Placement};

fn placement(place: &Placement) -> Value {
    json!({"profile": place.profile, "provider": place.provider,
           "model": place.model, "overridden": place.overridden})
}

fn answer(view: &PhaseView) -> Value {
    let mut answer = json!({"active": view.active.as_str(),
        "plan": placement(&view.plan), "build": placement(&view.build)});
    if let Some(side) = &view.side {
        answer["side"] = placement(side);
    }
    answer
}

/// The `session_info_update` that says a switch: the phase now in force and
/// the model it runs on, and why a role could not be applied.
fn update(switch: &PhaseSwitch, problem: Option<&str>) -> Value {
    let mut model = json!({"phase": switch.phase.as_str(), "profile": switch.profile,
        "provider": switch.provider, "model": switch.model});
    if let Some(problem) = problem {
        model["problem"] = json!(one_line(problem));
    }
    json!({"sessionUpdate": "session_info_update", "_meta": {"saya": {"phaseModel": model}}})
}

impl Session {
    pub(in crate::front::acp) fn phase_answer(&self) -> Value {
        answer(&phase::view(
            &self.record.borrow().state,
            &self.runtime.resolved,
        ))
    }

    /// A mode switch was stated: its effect on the phase is applied by
    /// [`Self::settle_phase`], when the run is not mid-turn.
    pub(in crate::front::acp) fn want_phase(&self, mode: PermissionMode) {
        self.phase_want.set(Some(mode));
    }

    /// Takes the session for a phase switch a handler is about to settle:
    /// false while a turn runs, which settles the switch when the next prompt
    /// starts instead. The caller releases `busy` after [`Self::settle_phase`].
    pub(in crate::front::acp) fn hold_for_phase(&self) -> bool {
        !self.busy.replace(true)
    }

    /// Applies a stated mode's phase: the state moves to the phase's endpoint,
    /// the run is restated on it, and the host is told. Only while no turn
    /// runs on the run it restates (the caller holds `busy`, or is the turn).
    pub(in crate::front::acp) async fn settle_phase(&self) {
        let Some(mode) = self.phase_want.take() else {
            return;
        };
        let switch = {
            let mut record = self.record.borrow_mut();
            phase::on_mode(&mut record.state, mode, &self.runtime)
        };
        let Some(switch) = switch else {
            return;
        };
        let mut problem = switch.problem.clone();
        let overrides = self.record.borrow().state.prompt_overrides();
        if let Err(words) = self.restate(overrides).await {
            problem = Some(words);
        }
        self.front
            .set_window(crate::chat::window_tokens(&self.runtime, &switch.model));
        self.chunks()
            .send(update(&switch, problem.as_deref()))
            .await;
        let options = crate::front::acp::options::config_options(self);
        self.chunks()
            .send(json!({"sessionUpdate": "config_option_update", "configOptions": options}))
            .await;
    }

    /// States the user's own choice for a phase, over the configured role:
    /// `profile` names a declared one, `None` goes back to the role.
    async fn choose_phase_model(&self, phase: &str, profile: Option<&str>) -> Result<(), Refusal> {
        let resolved = &self.runtime.resolved;
        let endpoint = match profile {
            Some(name) => {
                let endpoint = resolved.endpoints.get(name).ok_or_else(|| {
                    let shown: String = name.chars().take(64).collect();
                    (
                        RESOURCE_NOT_FOUND,
                        format!("profile {shown:?} is not declared"),
                    )
                })?;
                let resolver = self.runtime.secret_resolver();
                if let Some(problem) = phase::unusable(resolved, &resolver, endpoint) {
                    return Err((RESOURCE_NOT_FOUND, one_line(&problem)));
                }
                Some(endpoint)
            }
            None => None,
        };
        {
            let mut record = self.record.borrow_mut();
            match phase {
                "plan" => phase::choose(&mut record.state, Phase::Plan, endpoint, resolved),
                "build" => phase::choose(&mut record.state, Phase::Build, endpoint, resolved),
                _ => phase::choose_side(&mut record.state, profile, resolved),
            }
        }
        let overrides = self.record.borrow().state.prompt_overrides();
        self.restate(overrides)
            .await
            .map_err(|words| (RESOURCE_NOT_FOUND, one_line(&words)))
    }
}

impl Server {
    pub(in crate::front::acp) fn phase_models(
        self: &Rc<Self>,
        id: &Value,
        params: &Value,
    ) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        Some(wire::response(id, session.phase_answer()))
    }

    pub(in crate::front::acp) fn set_phase_model(
        self: &Rc<Self>,
        id: &Value,
        params: &Value,
    ) -> Option<String> {
        let invalid = |message: &str| Some(wire::error(id, INVALID_PARAMS, message));
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let Some(phase) = params
            .get("phase")
            .and_then(Value::as_str)
            .filter(|phase| matches!(*phase, "plan" | "build" | "side"))
        else {
            return invalid("phase is plan, build or side");
        };
        let profile = match params.get("profile") {
            None | Some(Value::Null) => None,
            Some(Value::String(name)) => Some(name.clone()),
            _ => return invalid("profile is a name or null"),
        };
        // A choice restates the run, which a turn in flight is using.
        if session.busy.replace(true) {
            return Some(wire::error(
                id,
                BUSY,
                "a prompt is running on this session: choose when it ends",
            ));
        }
        let (server, id, phase) = (Rc::clone(self), id.clone(), phase.to_owned());
        self.tasks.borrow_mut().spawn_local(async move {
            let done = session.choose_phase_model(&phase, profile.as_deref()).await;
            session.busy.set(false);
            let changed = done.is_ok();
            let frame = match done {
                Ok(()) => wire::response(&id, session.phase_answer()),
                Err((code, words)) => wire::error(&id, code, &words),
            };
            server.out.send(frame).await;
            if changed {
                let options = crate::front::acp::options::config_options(&session);
                let update =
                    json!({"sessionUpdate": "config_option_update", "configOptions": options});
                session.chunks().send(update).await;
            }
        });
        None
    }
}
