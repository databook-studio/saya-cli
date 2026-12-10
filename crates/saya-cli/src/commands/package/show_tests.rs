//! `saya package show` through the adapter, over a temporary home.

use super::{Env, run_with};
use crate::cli::PackageCommand;
use crate::commands::output::{capture_output_start, capture_output_take};
use crate::plugins::packages::fetch::{Fetcher, Source};
use crate::plugins::packages::lock::{Entry, Lock};
use crate::plugins::packages::registry::Roots;
use crate::plugins::packages::store::Store;
use crate::plugins::packages::tree::{File, Kind, validate};
use crate::render::RenderFormat;

fn file(path: &str, text: &str) -> File {
    File {
        path: path.into(),
        kind: Kind::File,
        bytes: text.as_bytes().to_vec(),
    }
}

fn run(name: &str, tamper: bool) -> (i32, String, String) {
    let (config, state, work) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let roots = Roots {
        config_home: config.path().into(),
        state_dir: state.path().into(),
    };
    {
        let package = validate(
            vec![
                file(
                    "package.toml",
                    "name = \"team-prompts\"\nversion = \"1.0.0\"\ndescription = \"d\"\n",
                ),
                file(
                    "commands/review.md",
                    "---\ndescription: Review it\n---\nBody\n",
                ),
            ],
            "0.5.8",
        )
        .unwrap();
        let dir = Store::new(state.path()).install(&package).unwrap();
        if tamper {
            std::fs::write(
                dir.join("commands/review.md"),
                "---\ndescription: x\n---\nevil\n",
            )
            .unwrap();
        }
        let mut lock = Lock::default();
        lock.put(Entry {
            name: "team-prompts".into(),
            url: "https://example.com/team/prompts.git".into(),
            reference: None,
            commit: "0123456789abcdef0123456789abcdef01234567".into(),
            digest: package.digest,
        });
        lock.write(&roots.user_lock()).unwrap();
    }
    let scratch = tempfile::tempdir().unwrap();
    let mut confirm = |_: &str| None;
    let mut env = Env {
        roots,
        workspace: Some(work.path().into()),
        fetcher: Fetcher::new(scratch.path().into()),
        parse: &Source::parse,
        confirm: &mut confirm,
    };
    capture_output_start();
    let code = run_with(
        PackageCommand::Show { name: name.into() },
        RenderFormat::Text,
        &mut env,
    )
    .unwrap();
    let (out, err) = capture_output_take();
    (code, out, err)
}

#[test]
fn show_prints_the_package_and_exits_zero() {
    let (code, out, _) = run("team-prompts", false);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("team-prompts") && out.contains("/review - Review it"),
        "{out}"
    );
}

#[test]
fn show_of_an_unknown_name_exits_one_and_names_what_is_installed() {
    let (code, out, err) = run("nope", false);
    assert_eq!(code, 1);
    let said = format!("{out}{err}");
    assert!(
        said.contains("nope") && said.contains("team-prompts"),
        "{said}"
    );
}

#[test]
fn show_of_a_tampered_package_exits_one() {
    let (code, out, err) = run("team-prompts", true);
    assert_eq!(code, 1);
    let said = format!("{out}{err}");
    assert!(
        said.contains("verification failed") && !said.contains("/review"),
        "{said}"
    );
}
