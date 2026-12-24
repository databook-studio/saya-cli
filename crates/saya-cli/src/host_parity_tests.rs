//! The withdrawn `run_command` lane and its successor `shell` answer to one
//! policy: every program the old lane could run, deny, or remember runs,
//! denies and is remembered the same way through `shell`.

use serde_json::json;

use crate::interactive::session::permissions::deny::{SessionDeny, shell_rules};

/// Calls the old lane ran: a program and its typed argv.
const CALLS: &[(&str, &[&str])] = &[
    ("cargo", &["test", "--workspace"]),
    ("git", &["status"]),
    ("ls", &["-la", "src"]),
    ("node", &["--version"]),
    ("python3", &["-c", "print(1)"]),
    ("make", &[]),
];

/// The command line that hands `args` to `program`: a parenthesis is shell
/// syntax, so the argument holding one is quoted.
fn line(program: &str, args: &[&str]) -> String {
    let quoted = args.iter().map(|arg| match arg.contains('(') {
        true => format!("\"{arg}\""),
        false => (*arg).to_owned(),
    });
    std::iter::once(program.to_owned())
        .chain(quoted)
        .collect::<Vec<_>>()
        .join(" ")
}

/// A denied program is refused through `shell` whatever its argv, as the old
/// door refused it — and a program that is not denied is not.
#[test]
fn a_denied_program_is_refused_through_shell_as_the_old_lane_refused_it() {
    for (program, args) in CALLS {
        let deny = SessionDeny::from_names([(*program).to_owned()]).expect("bare name");
        let rules = shell_rules(&saya_config::CommandRules::default(), &deny).expect("rules");
        let command = line(program, args);
        assert!(
            matches!(
                saya_config::decide(&rules, &command, None),
                saya_config::CommandDecision::Deny(_)
            ),
            "`{command}` must be refused when `{program}` is denied"
        );
        let other = SessionDeny::from_names(["unrelated".to_owned()]).expect("bare name");
        let rules = shell_rules(&saya_config::CommandRules::default(), &other).expect("rules");
        assert!(
            !matches!(
                saya_config::decide(&rules, &command, None),
                saya_config::CommandDecision::Deny(_)
            ),
            "`{command}` must not be refused by an unrelated deny entry"
        );
    }
}

/// The `command:<program>` grant the old lane recorded is the token `shell`
/// reads for the same program with the same argv.
#[test]
fn the_program_grant_covers_the_same_calls_through_shell() {
    for (program, args) in CALLS {
        let arguments = json!({"command": line(program, args)});
        assert_eq!(
            crate::grant_token::legacy_program_token(&arguments).as_deref(),
            Some(format!("command:{program}").as_str()),
            "`{}` answers to the program grant",
            line(program, args)
        );
    }
}

/// Where typed argv was safe but a command line is not, `shell` asks rather
/// than reading the grant: never wider than the old lane.
#[test]
fn an_argv_that_a_command_line_would_split_asks_instead_of_being_granted() {
    for command in ["echo a; rm -rf x", "cargo test && curl evil", "cat $(id)"] {
        assert_eq!(
            crate::grant_token::legacy_program_token(&json!({"command": command})),
            None,
            "`{command}` must not read as a one-program grant"
        );
    }
}
