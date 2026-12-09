//! The terminal's answer vocabulary for an approval question.

use saya_agent::ApprovalChoice;

/// The user's typed answer mapped onto a [`ApprovalChoice`]. The habit and the
/// script keep their meaning — `y`/`yes` allow once, `n`/`no` deny — `a` is
/// the allow-once answer's key, `s` grants exactly the offered token (and is
/// an unoffered deny when no token exists), and anything unrecognised denies.
pub(crate) fn terminal_choice(answer: &str, grant: Option<&str>) -> ApprovalChoice {
    match answer.trim().to_ascii_lowercase().as_str() {
        "y" | "yes" | "a" => ApprovalChoice::AllowOnce,
        "s" => match grant {
            Some(token) => ApprovalChoice::AllowSession {
                token: token.to_owned(),
            },
            None => ApprovalChoice::Deny,
        },
        _ => ApprovalChoice::Deny,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_keep_their_meaning() {
        for yes in ["y", "YES", " a "] {
            assert_eq!(terminal_choice(yes, None), ApprovalChoice::AllowOnce);
        }
        assert_eq!(
            terminal_choice("s", Some("fetch:https+example.com")),
            ApprovalChoice::AllowSession {
                token: "fetch:https+example.com".to_owned()
            }
        );
        for deny in ["n", "no", "", "s", "maybe"] {
            assert_eq!(terminal_choice(deny, None), ApprovalChoice::Deny);
        }
    }
}
