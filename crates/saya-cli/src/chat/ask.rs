//! The user a front can put a question to in words: the host's own dialog, on
//! a surface that has one (`saya acp`, when the client advertised the
//! capability).
//!
//! A port, not an effect: asking runs nothing, writes no file and grants no
//! permission, and the answer is only text the model reads. A front without a
//! user to ask returns none, and the run then carries no tool for it.

use async_trait::async_trait;

/// The longest question, in characters.
pub(crate) const MAX_QUESTION_CHARS: usize = 1_000;
/// The most options one question offers.
pub(crate) const MAX_OPTIONS: usize = 6;

/// One option the user may pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AskOption {
    pub(crate) label: String,
    pub(crate) description: String,
}

/// One question for the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UserQuestion {
    pub(crate) question: String,
    pub(crate) options: Vec<AskOption>,
    /// Whether the user may answer in words of their own rather than pick.
    pub(crate) allow_free_text: bool,
}

/// How the user answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answered {
    /// A chosen option's label, or the user's own words.
    Text(String),
    /// The user dismissed the question.
    Cancelled,
}

#[async_trait]
pub(crate) trait AskHost: Send + Sync {
    /// Puts the question to the user and waits. An error sentence when the
    /// host could not ask or answered badly.
    async fn ask(&self, question: UserQuestion) -> Result<Answered, String>;
}
