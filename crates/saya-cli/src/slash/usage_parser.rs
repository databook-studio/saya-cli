/// The largest amount a `/usage` option takes, in US dollars: the same bound
/// the config's `[limits]` keys have, so a typo cannot become no limit at all.
const MAX_USAGE_LIMIT_USD: f64 = 1_000_000.0;

const USAGE_FORM: &str = "/usage [--limit <usd> | --day <usd|off> | --month <usd|off>]";

/// Parses the `/usage` tail: bare shows the panel, and one option also sets
/// that limit. Any other word is a usage error naming the forms.
fn parse_usage(tail: &str) -> Result<UsageRequest, SlashParseError> {
    let words: Vec<&str> = tail.split_whitespace().collect();
    match words.as_slice() {
        [] => Ok(UsageRequest::show()),
        ["--limit", value] => {
            usage_amount("--limit", value).map(|usd| UsageRequest::set(UsageLimit::Chat(usd)))
        }
        ["--day", value] => usage_amount_or_off("--day", value)
            .map(|usd| UsageRequest::set(UsageLimit::Day(usd))),
        ["--month", value] => usage_amount_or_off("--month", value)
            .map(|usd| UsageRequest::set(UsageLimit::Month(usd))),
        _ => Err(SlashParseError(format!(
            "usage takes no argument, or one limit: {USAGE_FORM}"
        ))),
    }
}

fn usage_amount_or_off(option: &str, value: &str) -> Result<Option<u64>, SlashParseError> {
    match value {
        "off" => Ok(None),
        value => usage_amount(option, value).map(Some),
    }
}

/// An amount in micro-USD.
fn usage_amount(option: &str, value: &str) -> Result<u64, SlashParseError> {
    let usd = value.parse::<f64>().ok();
    let usd = usd.filter(|usd| usd.is_finite() && *usd > 0.0 && *usd <= MAX_USAGE_LIMIT_USD);
    let Some(usd) = usd else {
        return Err(SlashParseError(format!(
            "usage {option} needs a positive number of US dollars up to {MAX_USAGE_LIMIT_USD:.0}, \
             got {value}: {USAGE_FORM}"
        )));
    };
    match (usd * 1_000_000.0).round() as u64 {
        0 => Err(SlashParseError(format!(
            "usage {option} is too small to measure, got {value}: {USAGE_FORM}"
        ))),
        micros => Ok(micros),
    }
}
