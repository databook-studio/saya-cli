//! The model's arguments, checked into the request the host receives.

use chrono::NaiveDateTime;
use saya_agent::ToolError;
use serde_json::{Map, Value};

use crate::agent::tools::shell_policy::is_invisible_format;

pub(super) const MIN_SECONDS: u64 = 5;
pub(super) const MAX_SECONDS: u64 = 86_400;
pub(super) const MAX_TEXT_CHARS: usize = 200;
pub(super) const MAX_ID_CHARS: usize = 64;
pub(super) const REPEATS: [&str; 4] = ["daily", "weekdays", "weekly", "monthly"];
/// The local time the model states: minutes, and no offset.
pub(super) const AT: &str = "%Y-%m-%dT%H:%M";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Action {
    Set,
    List,
    Cancel,
}

/// One plain line: line breaks and tabs become spaces, control and invisible
/// format characters are removed (the emoji joiner is kept).
pub(super) fn plain(text: &str) -> String {
    let kept = text.chars().filter_map(|character| match character {
        '\n' | '\r' | '\t' | '\u{2028}' | '\u{2029}' => Some(' '),
        '\u{200D}' => Some(character),
        other if other.is_control() || is_invisible_format(other) => None,
        other => Some(other),
    });
    kept.collect::<String>().trim().to_owned()
}

/// A real date and time written exactly in `format`.
pub(super) fn is_local(value: &str, format: &str) -> bool {
    NaiveDateTime::parse_from_str(value, format)
        .is_ok_and(|parsed| parsed.format(format).to_string() == value)
}

fn refuse(why: &str) -> ToolError {
    ToolError::Runner(why.to_owned())
}

pub(super) fn parse(arguments: &Value) -> Result<(Action, Map<String, Value>), ToolError> {
    let stated = arguments.as_object().ok_or(ToolError::ArgumentsNotObject)?;
    // A null is a field left out, as some providers send every property.
    let given = |key: &str| stated.get(key).filter(|value| !value.is_null());
    let text = |key: &str| match given(key) {
        None => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.as_str())),
        Some(_) => Err(refuse(&format!("`{key}` must be a string"))),
    };
    let (action, allowed): (Action, &[&str]) = match text("action")? {
        Some("set") => (Action::Set, &["text", "in_seconds", "at", "repeat"]),
        Some("list") => (Action::List, &[]),
        Some("cancel") => (Action::Cancel, &["id"]),
        _ => return Err(refuse("`action` is one of set, list, cancel")),
    };
    let unknown =
        |key: &String| key != "action" && given(key).is_some() && !allowed.contains(&key.as_str());
    if stated.keys().any(unknown) {
        return Err(ToolError::UnsupportedProperty);
    }
    let mut request = Map::new();
    let name = match action {
        Action::Set => "set",
        Action::List => "list",
        Action::Cancel => "cancel",
    };
    request.insert("action".into(), name.into());
    if action == Action::Cancel {
        let id = text("id")?.ok_or_else(|| refuse("cancel needs `id`"))?;
        if id.is_empty() || id.chars().count() > MAX_ID_CHARS {
            return Err(refuse("`id` is one that `list` showed"));
        }
        request.insert("id".into(), id.into());
    }
    if action != Action::Set {
        return Ok((action, request));
    }
    let words = text("text")?.map(plain);
    if let Some(words) = &words {
        let length = words.chars().count();
        if length == 0 || length > MAX_TEXT_CHARS {
            return Err(refuse("`text` is 1 to 200 characters"));
        }
        request.insert("text".into(), words.clone().into());
    }
    let repeat = text("repeat")?;
    match (given("in_seconds"), text("at")?) {
        (Some(seconds), None) => {
            let seconds = seconds
                .as_u64()
                .filter(|seconds| (MIN_SECONDS..=MAX_SECONDS).contains(seconds))
                .ok_or_else(|| refuse("`in_seconds` is a whole number from 5 to 86400"))?;
            if repeat.is_some() {
                return Err(refuse("`repeat` goes with `at`, not with a timer"));
            }
            request.insert("inSeconds".into(), seconds.into());
        }
        (None, Some(at)) => {
            if !is_local(at, AT) {
                return Err(refuse(
                    "`at` is a local time as YYYY-MM-DDTHH:MM, no offset",
                ));
            }
            if words.is_none() {
                return Err(refuse("a reminder `at` a time needs `text`"));
            }
            request.insert("at".into(), at.into());
            if let Some(repeat) = repeat {
                if !REPEATS.contains(&repeat) {
                    return Err(refuse("`repeat` is daily, weekdays, weekly or monthly"));
                }
                request.insert("repeat".into(), repeat.into());
            }
        }
        _ => return Err(refuse("set needs exactly one of `in_seconds` or `at`")),
    }
    Ok((action, request))
}
