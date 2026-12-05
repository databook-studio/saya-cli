//! Offer time, continued: flags and bare programs, interpreter forms,
//! workspace scripts, guarded families, deny rules and stored-rule validation.

use std::path::{Path, PathBuf};

use super::{AlwaysRefusal, always_allow_prefixes};
use crate::CommandRules;

type Offer = Result<Vec<String>, AlwaysRefusal>;

fn offer(command: &str) -> Offer {
    always_allow_prefixes(command, &CommandRules::default(), None)
}

fn ok(prefixes: &[&str]) -> Offer {
    Ok(prefixes.iter().map(|prefix| (*prefix).to_owned()).collect())
}

fn workspace(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("tmp-offer-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(dir.join("scripts")).expect("scratch workspace");
    std::fs::write(dir.join("scripts/test.sh"), "#!/bin/sh\n").unwrap();
    std::fs::write(dir.join("gradlew"), "#!/bin/sh\n").unwrap();
    dir.canonicalize().unwrap()
}

fn check(table: &[(&str, Offer)]) {
    for (command, expected) in table {
        assert_eq!(&offer(command), expected, "{command:?}");
    }
}

/// Item 3: bare programs and program-then-flag.
#[test]
fn a_bare_program_or_a_flag_first_offers_the_program() {
    check(&[
        ("make", ok(&["make"])),
        ("pytest", ok(&["pytest"])),
        ("tsc", ok(&["tsc"])),
        ("ls", ok(&["ls"])),
        ("pytest -x", ok(&["pytest"])),
        ("ls -la", ok(&["ls"])),
        ("cargo --version", ok(&["cargo"])),
        ("make -j4 build", ok(&["make"])),
        ("cargo +nightly test -p x", ok(&["cargo +nightly test"])),
        ("make build", ok(&["make build"])),
    ]);
}

#[test]
fn a_program_whose_subcommand_a_flag_would_hide_is_refused() {
    use AlwaysRefusal::*;
    check(&[
        ("git", Err(ProgramOnly)),
        ("git -C x push", Err(FlagAfterProgram)),
        ("git -c core.pager=x log", Err(FlagAfterProgram)),
        ("cargo +nightly", Err(FlagAfterProgram)),
        ("cargo +nightly -V", Err(FlagAfterProgram)),
        ("rm -rf x", Err(Destructive)),
        ("rm", Err(Destructive)),
        ("sudo", Err(Launcher)),
        ("bash", Err(Interpreter)),
        ("ls -la | sh", Err(PipeTarget)),
    ]);
}

/// Item 4: interpreters, only in their named forms.
#[test]
fn interpreter_forms_that_name_a_module_script_or_test_run_are_offered() {
    check(&[
        ("python -m pytest -x", ok(&["python -m pytest"])),
        ("python3 -m http.server 80", ok(&["python3 -m http.server"])),
        ("python3.12 -m venv .venv", ok(&["python3.12 -m venv"])),
        ("bun test", ok(&["bun test"])),
        ("bun test --watch", ok(&["bun test"])),
        ("bun run build", ok(&["bun run build"])),
        ("bun run test:unit", ok(&["bun run test:unit"])),
        ("deno test", ok(&["deno test"])),
        ("deno task dev", ok(&["deno task dev"])),
        ("node --test", ok(&["node --test"])),
        ("node --test src", ok(&["node --test"])),
    ]);
}

#[test]
fn a_bare_interpreter_or_inline_code_is_refused() {
    use AlwaysRefusal::*;
    check(&[
        ("python x.py", Err(Interpreter)),
        ("python -c print(1)", Err(Interpreter)),
        ("python3 -m", Err(Interpreter)),
        ("python3 -m -x", Err(Interpreter)),
        ("python -u -m pytest", Err(Interpreter)),
        ("python", Err(Interpreter)),
        ("node x.js", Err(Interpreter)),
        ("node -e x", Err(Interpreter)),
        ("node", Err(Interpreter)),
        ("bun x.ts", Err(Interpreter)),
        ("bun run", Err(Interpreter)),
        ("bun run ./x.ts", Err(Interpreter)),
        ("bun run x/y", Err(Interpreter)),
        ("deno run x.ts", Err(Interpreter)),
        ("deno eval x", Err(Interpreter)),
        ("deno task", Err(Interpreter)),
        ("npx cowsay hi", Err(Launcher)),
        ("bunx cowsay", Err(Launcher)),
    ]);
}

/// Item 5: workspace-relative scripts.
#[test]
fn a_workspace_relative_script_is_offered_with_its_path() {
    let ws = workspace("scripts");
    let rules = CommandRules::default();
    for (command, expected) in [
        ("./gradlew build", ok(&["./gradlew build"])),
        ("./gradlew -q build", ok(&["./gradlew"])),
        ("./scripts/test.sh", ok(&["./scripts/test.sh"])),
        ("scripts/test.sh --fast", ok(&["scripts/test.sh"])),
        ("cd scripts && ./test.sh", ok(&["./test.sh"])),
    ] {
        let got = always_allow_prefixes(command, &rules, Some(&ws));
        assert_eq!(got, expected, "{command}");
    }
    for command in [
        "../x/scripts/test.sh",
        "./scripts/../gradlew",
        "./missing.sh",
        "./scripts",
        ".\\gradlew",
        "/bin/ls",
    ] {
        assert_eq!(
            always_allow_prefixes(command, &rules, Some(&ws)),
            Err(AlwaysRefusal::PathProgram),
            "{command}"
        );
    }
    // A Windows workspace canonicalises to `\\?\C:\...`, whose `?` is refused as
    // a glob before the path check; either refusal keeps the absolute path out.
    let absolute = format!("{}/scripts/test.sh", ws.display());
    let refused = always_allow_prefixes(&absolute, &rules, Some(&ws));
    assert!(
        matches!(
            refused,
            Err(AlwaysRefusal::PathProgram | AlwaysRefusal::Glob)
        ),
        "{refused:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_script_that_resolves_outside_the_workspace_is_refused() {
    let ws = workspace("link");
    let outside = workspace("outside");
    std::os::unix::fs::symlink(outside.join("scripts"), ws.join("linked")).unwrap();
    assert_eq!(
        always_allow_prefixes("./linked/test.sh", &CommandRules::default(), Some(&ws)),
        Err(AlwaysRefusal::PathProgram)
    );
}

/// Item 6: `find` is offered as the program, its dangerous forms never.
#[test]
fn find_is_offered_but_its_guarded_forms_are_not() {
    check(&[
        ("find . -name x", ok(&["find"])),
        ("find", ok(&["find"])),
        ("find src -type f | wc -l", ok(&["find"])),
        ("find . -delete", Err(AlwaysRefusal::Guarded)),
        ("find . -exec rm {} \\;", Err(AlwaysRefusal::Guarded)),
        ("find . -execdir rm {} +", Err(AlwaysRefusal::Guarded)),
        ("find . -ok rm {} \\;", Err(AlwaysRefusal::Guarded)),
        ("find . -fprint out", Err(AlwaysRefusal::Guarded)),
        ("find . -fls out", Err(AlwaysRefusal::Guarded)),
        ("git config user.name", ok(&["git config"])),
        ("git config --get user.name", ok(&["git config"])),
        ("git config user.name x", Err(AlwaysRefusal::Guarded)),
        ("git config --add a b", Err(AlwaysRefusal::Guarded)),
    ]);
}
