//! `_saya/mcp/lookUpSignIn`: where a server signs people in, found before the
//! person is asked, and kept for the sign-in they then agree to. What was found
//! is what is used: the sign-in names it and nothing is looked up again.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use serde_json::{Value, json};

use super::{Answered, REFUSED, answer, name, refused};
use crate::front::acp::server::Server;
use crate::front::acp::wire;
use crate::mcp::manage;
use crate::mcp::oauth::{self, Found};

/// The longest a look-up takes: a few requests, none of them the person's.
const LIMIT: Duration = Duration::from_secs(60);

/// What was found last for each server, under the id it was told by.
#[derive(Default)]
pub(super) struct LookedUp {
    found: BTreeMap<String, (String, Found)>,
    count: u64,
}

impl LookedUp {
    fn keep(&mut self, name: String, found: Found) -> String {
        self.count += 1;
        let id = format!("look-{}", self.count);
        self.found.insert(name, (id.clone(), found));
        id
    }

    /// What `id` stands for, once.
    fn take(&mut self, name: &str, id: &str) -> Option<Found> {
        self.found.get(name).filter(|(kept, _)| kept == id)?;
        self.found.remove(name).map(|(_, found)| found)
    }
}

fn told(id: &str, digest: &str, found: &Found) -> Value {
    let places = found.places();
    json!({
        "ok": true,
        "lookUpId": id,
        "name": found.server().name(),
        "digest": digest,
        "signInHost": places.page(),
        "answerHost": places.answer(),
        "oneHost": places.one_host(),
        "says": places.words(),
    })
}

impl Server {
    /// `_saya/mcp/lookUpSignIn {name, digest}` asks the server, and the one it
    /// names, where people sign in. It registers, opens and stores nothing.
    pub(super) fn look_up_sign_in(self: &Rc<Self>, id: &Value, params: &Value) -> Answered {
        let name = name(params)?.to_owned();
        let digest = super::digest(params)?.to_owned();
        let runtime = self.own_configuration()?;
        let server = manage::to_sign_in(&runtime, &name, &digest).map_err(refused)?;
        let (place, attempt) = self.take_place(&name)?;
        let limit = self.settings.sign_in.limit.min(LIMIT);
        let id = id.clone();
        self.answering(id.clone(), None, async move |reply| {
            let found = oauth::find(&server, limit, &attempt).await;
            let answer = match found {
                Err(ended) => answer(ended),
                Ok(found) => {
                    let mut all = place.server.sign_ins.borrow_mut();
                    let look = all.looked_up.keep(name, found.clone());
                    told(&look, &digest, &found)
                }
            };
            // Free before the answer: the next request is the sign-in.
            drop(place);
            reply.send(wire::response(&id, answer)).await;
        });
        Ok(None)
    }

    /// What was found under the id a sign-in names, if `server` is still the
    /// one it was found for.
    pub(super) fn looked_up(
        &self,
        params: &Value,
        server: &saya_config::ResolvedMcpServer,
    ) -> Result<Found, (i64, String)> {
        let id = params.get("lookUpId").and_then(Value::as_str);
        let id = id.ok_or_else(|| (wire::INVALID_PARAMS, "lookUpId is required".to_owned()))?;
        let mut all = self.sign_ins.borrow_mut();
        let found = all.looked_up.take(server.name(), id);
        found
            .filter(|found| found.server() == server)
            .ok_or_else(|| {
                let words = "lookUpId names nothing found for this server now: look it up again";
                (REFUSED, words.to_owned())
            })
    }
}
