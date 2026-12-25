//! How the scripted client answers what the server asks of it: permission
//! requests, `_saya/insertText` and `_saya/askUser`, each per its policy.

use serde_json::{Value, json};

use super::{Ask, Client, Insert, Perm, Remind};

impl Client {
    /// Answers a request the server made of this client, per the policy.
    pub(in crate::front::acp) async fn answer_server_request(&mut self, frame: &Value) {
        let id = frame["id"].clone();
        if frame["method"] == "_saya/insertText" {
            self.inserted.push(frame.clone());
            let reply = match self.inserts.pop_front().unwrap_or(Insert::Applied(true)) {
                Insert::Applied(applied) => json!({"result": {"applied": applied}}),
                Insert::Error => json!({"error": {"code": -32000, "message": "no editor"}}),
                Insert::Malformed => json!({"result": {"ok": 1}}),
            };
            let mut frame = json!({"jsonrpc": "2.0", "id": id});
            frame
                .as_object_mut()
                .unwrap()
                .extend(reply.as_object().unwrap().clone());
            self.send(frame).await;
            return;
        }
        if frame["method"] == "_saya/askUser" {
            self.questions.push(frame.clone());
            let reply = match self.answers.pop_front().unwrap_or(Ask::Cancelled) {
                Ask::Answer(words) => json!({"result": {"answer": words}}),
                Ask::Cancelled => json!({"result": {"cancelled": true}}),
                Ask::Error => json!({"error": {"code": -32000, "message": "no one here"}}),
                Ask::Malformed => json!({"result": {"ok": 1}}),
                Ask::Hold => return,
            };
            let mut frame = json!({"jsonrpc": "2.0", "id": id});
            frame
                .as_object_mut()
                .unwrap()
                .extend(reply.as_object().unwrap().clone());
            self.send(frame).await;
            return;
        }
        if frame["method"] == "_saya/reminder" {
            self.asked_reminders.push(frame.clone());
            let reply = match self.reminders.pop_front().unwrap_or(Remind::Error) {
                Remind::Result(result) => json!({"result": result}),
                Remind::Error => {
                    json!({"error": {"code": -32000, "message": "no reminders here"}})
                }
                Remind::Hold => return,
            };
            let mut frame = json!({"jsonrpc": "2.0", "id": id});
            frame
                .as_object_mut()
                .unwrap()
                .extend(reply.as_object().unwrap().clone());
            self.send(frame).await;
            return;
        }
        if frame["method"] != "session/request_permission" {
            let error = json!({"code": -32601, "message": "not supported"});
            self.send(json!({"jsonrpc": "2.0", "id": id, "error": error}))
                .await;
            return;
        }
        self.asked.push(frame.clone());
        let reply = match self
            .policy
            .pop_front()
            .unwrap_or(Perm::Select("reject_once"))
        {
            Perm::Select(option) => json!({"outcome": {"outcome": "selected", "optionId": option}}),
            Perm::Cancelled => json!({"outcome": {"outcome": "cancelled"}}),
            Perm::Error(code) => {
                let error = json!({"code": code, "message": "no"});
                self.send(json!({"jsonrpc": "2.0", "id": id, "error": error}))
                    .await;
                return;
            }
            Perm::Hold => return,
        };
        self.send(json!({"jsonrpc": "2.0", "id": id, "result": reply}))
            .await;
    }
}
