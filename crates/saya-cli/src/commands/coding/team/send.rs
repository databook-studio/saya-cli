//! Why a message was not sent, in the words the sender is told.

use std::sync::PoisonError;

use saya_agent::SteeringError;

use super::hub::{Inner, TeamHub};
use super::{LEAD, MAX_KEPT_MESSAGES, MAX_SENDS, MAX_TEXT_BYTES, Message, USER};

/// A refused send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SendError {
    TooLong,
    /// No such recipient: the name asked for, and the names that exist.
    Unknown(String, Vec<String>),
    ToSelf(String),
    Finished(String),
    SenderCap,
    RecipientCap(String),
    InboxFull(String),
}

impl std::fmt::Display for SendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLong => write!(f, "a team message is at most {MAX_TEXT_BYTES} bytes"),
            Self::Unknown(name, known) if known.is_empty() => {
                write!(f, "no worker named {name}: there are no workers")
            }
            Self::Unknown(name, known) => write!(
                f,
                "no worker named {name}; the workers are {}",
                known.join(", ")
            ),
            Self::ToSelf(name) => write!(f, "{name} cannot message itself"),
            Self::Finished(name) => {
                write!(f, "{name} has finished, so it cannot read a message")
            }
            Self::SenderCap => write!(
                f,
                "you have sent {MAX_SENDS} messages in this run, the most a worker may send"
            ),
            Self::RecipientCap(name) => write!(
                f,
                "{name} has already been sent {MAX_SENDS} messages in this run, the most it may be sent"
            ),
            Self::InboxFull(name) => write!(
                f,
                "{name}'s inbox is full: it reads what is queued first, so try again in a moment"
            ),
        }
    }
}

impl std::error::Error for SendError {}

impl TeamHub {
    /// One line for the person: worker `from` wrote to the lead.
    fn notice_lead_message(&self, from: &str) {
        let notice = self
            .notice
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let Some(notice) = notice else { return };
        let label = self
            .lock()
            .recs
            .iter()
            .find(|rec| rec.id == from)
            .map_or_else(|| from.to_owned(), |rec| rec.label.clone());
        notice(format!("{label} sent you a message"));
    }

    /// How `sender` is named in the recipient's transcript.
    fn named(inner: &Inner, sender: &str) -> String {
        match sender {
            LEAD => LEAD.to_owned(),
            USER => "the user".to_owned(),
            id => inner
                .recs
                .iter()
                .find(|rec| rec.id == id)
                .map_or_else(|| id.to_owned(), |rec| format!("{id} ({})", rec.label)),
        }
    }

    /// Sends `text` from `from` (the lead, the user or a worker id) to `to`
    /// (`lead` or a worker id), at the recipient's next step. Refused in a
    /// sentence, with nothing logged, when it cannot be delivered.
    pub(crate) fn send(&self, from: &str, to: &str, text: &str) -> Result<Message, SendError> {
        if text.len() > MAX_TEXT_BYTES {
            return Err(SendError::TooLong);
        }
        let text = saya_types::redact(text);
        let message = {
            let mut inner = self.lock();
            let sender = Self::named(&inner, from);
            let to_lead = to == LEAD && from != LEAD && from != USER;
            if !to_lead {
                let Some(target) = inner.recs.iter().find(|rec| rec.id == to) else {
                    let known = inner.recs.iter().map(|rec| rec.id.clone()).collect();
                    return Err(SendError::Unknown(to.to_owned(), known));
                };
                if target.id == from {
                    return Err(SendError::ToSelf(from.to_owned()));
                }
                if !target.status.is_live() {
                    return Err(SendError::Finished(to.to_owned()));
                }
            }
            if inner
                .recs
                .iter()
                .any(|rec| rec.id == from && rec.sent >= MAX_SENDS)
            {
                return Err(SendError::SenderCap);
            }
            if !to_lead {
                let target = inner.recs.iter().find(|rec| rec.id == to);
                if target.is_some_and(|rec| rec.received >= MAX_SENDS) {
                    return Err(SendError::RecipientCap(to.to_owned()));
                }
                let delivered = target.map(|rec| rec.mail.send_from(&sender, &text));
                match delivered {
                    Some(Err(SteeringError::Full)) => {
                        return Err(SendError::InboxFull(to.to_owned()));
                    }
                    Some(Err(_)) => return Err(SendError::Finished(to.to_owned())),
                    _ => {}
                }
            } else if let Some(results) = &*self.lead.lock().unwrap_or_else(PoisonError::into_inner)
            {
                results.push_note(format!("[team message] From {sender}: {text}"));
            }
            for rec in &mut inner.recs {
                if rec.id == from {
                    rec.sent += 1;
                }
                if rec.id == to {
                    rec.received += 1;
                }
            }
            inner.numbered += 1;
            let message = Message {
                id: format!("m{}", inner.numbered),
                from: from.to_owned(),
                to: to.to_owned(),
                text,
                at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            };
            if inner.messages.len() == MAX_KEPT_MESSAGES {
                inner.messages.pop_front();
            }
            inner.messages.push_back(message.clone());
            message
        };
        if let Some(listener) = self.heard() {
            listener.message(&message);
        }
        if to == LEAD && from != LEAD && from != USER {
            self.notice_lead_message(from);
        }
        Ok(message)
    }
}
