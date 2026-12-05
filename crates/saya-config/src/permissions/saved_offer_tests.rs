//! Offer time: every shape that earns a saved rule, with the exact prefixes it
//! states, and every shape that is refused with its reason.

use super::{AlwaysRefusal, always_allow_prefixes, is_offerable_prefix};
use crate::{CommandRule, CommandRules};

type Offer = Result<Vec<String>, AlwaysRefusal>;

fn offer(command: &str) -> Offer {
    always_allow_prefixes(command, &CommandRules::default(), None)
}

fn offer_with(allowed: &[&str], command: &str) -> Offer {
    let rules = CommandRules {
        allow: allowed
            .iter()
            .map(|rule| CommandRule::parse(rule).expect("a valid test rule"))
            .collect(),
        ..Default::default()
    };
    always_allow_prefixes(command, &rules, None)
}

fn ok(prefixes: &[&str]) -> Offer {
    Ok(prefixes.iter().map(|prefix| (*prefix).to_owned()).collect())
}

fn check(table: &[(&str, Offer)]) {
    for (command, expected) in table {
        assert_eq!(&offer(command), expected, "{command:?}");
    }
}

/// Item 1: output plumbing never stops the offer.
#[test]
fn output_plumbing_is_offered_for_the_main_command() {
    check(&[
        ("cargo test 2>&1", ok(&["cargo test"])),
        ("cargo test 1>&2", ok(&["cargo test"])),
        ("cargo test >/dev/null", ok(&["cargo test"])),
        ("cargo test 2>/dev/null", ok(&["cargo test"])),
        ("cargo test 2>&1 | tail -20", ok(&["cargo test"])),
        ("cargo test | grep -v ok | wc -l", ok(&["cargo test"])),
        ("cargo test | head -5 | sort -u", ok(&["cargo test"])),
        ("cargo test | grep \"test result\"", ok(&["cargo test"])),
        ("cargo test | rg -n fail | cut -d: -f1", ok(&["cargo test"])),
    ]);
}

/// Item 1, the refusals: anything past plumbing is named.
#[test]
fn anything_past_plumbing_is_refused_with_its_reason() {
    use AlwaysRefusal::*;
    check(&[
        ("cargo test > out.txt", Err(Redirection)),
        ("cargo test >> out.txt", Err(Redirection)),
        ("cargo test 2> err.txt", Err(Redirection)),
        ("cargo test < in.txt", Err(Redirection)),
        ("cargo test | tee x", Err(PipeTarget)),
        ("cargo test | sh", Err(PipeTarget)),
        ("cargo test | less", Err(PipeTarget)),
        ("cargo test | more", Err(PipeTarget)),
        ("cargo test | tail -f", Err(PipeTarget)),
        ("cargo test | tail -F log", Err(PipeTarget)),
        ("cargo test | sort -o out", Err(PipeTarget)),
        ("cargo test | grep -f pats", Err(PipeTarget)),
        ("cargo test | grep a file.txt", Err(PipeTarget)),
        ("cargo test | rg --pre ./x a", Err(PipeTarget)),
        ("cargo test | xargs rm", Err(PipeTarget)),
    ]);
}

/// Item 2: one rule per segment that needs one.
#[test]
fn a_compound_command_is_offered_one_rule_per_segment() {
    check(&[
        (
            "cargo build && cargo test",
            ok(&["cargo build", "cargo test"]),
        ),
        (
            "cargo build; cargo test",
            ok(&["cargo build", "cargo test"]),
        ),
        (
            "cargo build || cargo test",
            ok(&["cargo build", "cargo test"]),
        ),
        ("cd sub && cargo test", ok(&["cargo test"])),
        (
            "cd sub && cargo build && cargo test",
            ok(&["cargo build", "cargo test"]),
        ),
        (
            "cargo build 2>&1 | tail -3 && cargo test",
            ok(&["cargo build", "cargo test"]),
        ),
        ("cargo build && cargo build", ok(&["cargo build"])),
    ]);
    assert_eq!(
        offer_with(&["cargo build"], "cargo build && cargo test"),
        ok(&["cargo test"])
    );
    assert_eq!(
        offer_with(&["cargo build", "cargo test"], "cargo build && cargo test"),
        Err(AlwaysRefusal::AlreadyAllowed)
    );
}

/// Item 2: one segment that is not offerable offers none, and the count is
/// bounded.
#[test]
fn one_unofferable_segment_offers_nothing() {
    use AlwaysRefusal::*;
    check(&[
        ("cargo test && rm -rf x", Err(Destructive)),
        ("cargo test ; sh -c x", Err(Interpreter)),
        ("cargo test || sudo ls", Err(Launcher)),
        ("cd ../x && cargo test", Err(NotPlain)),
        ("cargo test &", Err(Compound)),
        ("cargo test\nrm x", Err(Compound)),
        ("cargo test &&", Err(Compound)),
        ("cargo test ; ; cargo build", Err(Compound)),
        (
            "cargo a && cargo b && cargo c && cargo d && cargo e",
            Err(TooManyCommands),
        ),
    ]);
    assert_eq!(
        offer("cargo a && cargo b && cargo c && cargo d"),
        ok(&["cargo a", "cargo b", "cargo c", "cargo d"])
    );
}

/// A deny rule still keeps every new shape from being offered.
#[test]
fn a_deny_rule_still_wins_over_every_new_shape() {
    let rules = CommandRules {
        deny: ["find", "pytest", "python -m"]
            .iter()
            .map(|rule| CommandRule::parse(rule).unwrap())
            .collect(),
        ..Default::default()
    };
    for command in [
        "find . -name x",
        "pytest -x",
        "cargo test && pytest",
        "python -m x",
    ] {
        assert_eq!(
            always_allow_prefixes(command, &rules, None),
            Err(AlwaysRefusal::Denied),
            "{command}"
        );
    }
}

/// A stored rule is re-validated: every new shape is accepted, and what the
/// offer would not state is not.
#[test]
fn stored_prefixes_are_revalidated_against_the_new_grammar() {
    for prefix in [
        "make",
        "ls",
        "find",
        "cp a",
        "python -m pytest",
        "bun test",
        "bun run build",
        "deno task dev",
        "node --test",
        "./gradlew build",
        "./scripts/test.sh",
        "cargo +nightly test",
        "git config",
        "cargo test",
    ] {
        assert!(is_offerable_prefix(prefix), "{prefix}");
    }
    for prefix in [
        "git",
        "rm",
        "ls -la",
        "cargo test 2>&1",
        "cargo test && cargo build",
        "cargo test | tail",
        "python x.py",
        "python -m",
        "node x.js",
        "npx cowsay",
        "../x/test.sh",
        "/bin/ls",
        "find . -delete",
        "git config a b",
        "git push",
    ] {
        assert!(!is_offerable_prefix(prefix), "{prefix}");
    }
}
