//! P1: every refusal the pure validator makes, and the acceptance it must not
//! lose.

use super::super::refusal::Refusal;
use super::super::tree::{Kind, Meta, check_listing, digest, validate};
use super::fixtures::{COMMAND, MANIFEST, SAYA, file, good, kind, with};

fn refusal(files: Vec<super::super::tree::File>) -> Refusal {
    validate(files, SAYA).expect_err("the tree must be refused")
}

#[test]
fn a_well_formed_package_is_accepted_and_described() {
    let package = validate(good(), SAYA).expect("valid");
    assert_eq!(package.manifest.name, "team-prompts");
    assert_eq!(package.commands[0].name, "review");
    assert_eq!(package.commands[0].description, "Review a diff");
    assert_eq!(package.skills[0].name, "review");
    assert_eq!(package.digest.len(), 64);
    assert_eq!(package.files.len(), 3);
}

#[test]
fn the_digest_follows_content_and_path_not_order() {
    let a = validate(good(), SAYA).unwrap().digest;
    let mut reversed = good();
    reversed.reverse();
    assert_eq!(a, validate(reversed, SAYA).unwrap().digest);
    let mut edited = good();
    edited[1] = file("commands/review.md", &format!("{COMMAND}more\n"));
    assert_ne!(a, validate(edited, SAYA).unwrap().digest);
    let mut renamed = good();
    renamed[1] = file("commands/audit.md", COMMAND);
    assert_ne!(a, validate(renamed, SAYA).unwrap().digest);
    assert_eq!(digest(&good()), a);
}

#[test]
fn a_symlink_is_refused() {
    assert!(matches!(
        refusal(with(kind("commands/link.md", Kind::Symlink))),
        Refusal::Symlink { .. }
    ));
}

#[test]
fn a_submodule_is_refused() {
    assert!(matches!(
        refusal(with(kind("skills/vendor/SKILL.md", Kind::Submodule))),
        Refusal::Submodule { .. }
    ));
}

#[test]
fn an_executable_bit_is_refused() {
    assert!(matches!(
        refusal(with(kind("commands/run.md", Kind::Executable))),
        Refusal::Executable { .. }
    ));
}

#[test]
fn a_non_regular_entry_is_refused() {
    assert!(matches!(
        refusal(with(kind("commands/odd.md", Kind::Other))),
        Refusal::NotRegular { .. }
    ));
}

#[test]
fn an_extension_outside_the_list_is_refused() {
    for path in [
        "skills/review/run.sh",
        "skills/review/tool.py",
        "skills/review/noext",
        "skills/review/x.md.exe",
    ] {
        assert!(
            matches!(refusal(with(file(path, "x"))), Refusal::Extension { .. }),
            "{path}"
        );
    }
    for path in ["md", "txt", "json", "toml", "yaml", "yml", "csv"] {
        let file = file(&format!("skills/review/notes.{path}"), "x");
        assert!(validate(with(file), SAYA).is_ok(), "{path}");
    }
}

#[test]
fn a_file_over_its_cap_is_refused() {
    let big = "a".repeat(64 * 1024 + 1);
    assert!(matches!(
        refusal(with(file("skills/review/big.md", &big))),
        Refusal::FileTooLarge { .. }
    ));
    let command = format!("---\ndescription: d\n---\n{}", "a".repeat(8 * 1024));
    assert!(matches!(
        refusal(with(file("commands/long.md", &command))),
        Refusal::FileTooLarge { max: 8192, .. }
    ));
}

#[test]
fn a_file_exactly_at_the_cap_is_accepted() {
    let exact = "a".repeat(64 * 1024);
    assert!(validate(with(file("skills/review/exact.md", &exact)), SAYA).is_ok());
}

#[test]
fn the_total_size_is_bounded() {
    let mut files = good();
    for n in 0..40 {
        files.push(file(
            &format!("skills/review/part{n}.md"),
            &"b".repeat(60 * 1024),
        ));
    }
    assert!(matches!(refusal(files), Refusal::TotalTooLarge(_)));
}

#[test]
fn the_file_count_is_bounded() {
    let mut files = good();
    for n in 0..254 {
        files.push(file(&format!("skills/review/f{n}.md"), "x"));
    }
    assert!(matches!(refusal(files), Refusal::TooManyFiles(257)));
}

#[test]
fn the_count_is_checked_before_any_bytes_exist() {
    let metas: Vec<Meta> = (0..257)
        .map(|n| Meta {
            path: format!("skills/a/f{n}.md"),
            kind: Kind::File,
            size: 1,
        })
        .collect();
    assert!(matches!(
        check_listing(&metas),
        Err(Refusal::TooManyFiles(257))
    ));
    let big = [Meta {
        path: "skills/a/x.md".into(),
        kind: Kind::File,
        size: 70_000,
    }];
    assert!(matches!(
        check_listing(&big),
        Err(Refusal::FileTooLarge { .. })
    ));
}

#[test]
fn the_manifest_is_required_and_strict() {
    let mut files = good();
    files.remove(0);
    assert_eq!(refusal(files), Refusal::MissingManifest);
    for extra in [
        "hooks = \"x\"\n",
        "[mcp_servers.a]\ncommand = \"x\"\n",
        "profile = \"p\"\n",
    ] {
        let mut files = good();
        files[0] = file("package.toml", &format!("{MANIFEST}{extra}"));
        assert!(matches!(refusal(files), Refusal::Manifest(_)), "{extra}");
    }
}

#[test]
fn manifest_fields_are_checked() {
    let bad = [
        "name = \"Bad Name\"\nversion = \"1.0.0\"\ndescription = \"d\"\n",
        "name = \"ok\"\nversion = \"one\"\ndescription = \"d\"\n",
        "name = \"ok\"\nversion = \"1.0.0\"\ndescription = \"\"\n",
        "name = \"ok\"\nversion = \"1.0.0\"\ndescription = \"two\\nlines\"\n",
        "name = \"ok\"\nversion = \"1.0.0\"\ndescription = \"d\"\nsaya_min = \"soon\"\n",
        "name = \"ok\"\nversion = \"1.0.0\"\n",
        "not toml at all",
    ];
    for text in bad {
        let mut files = good();
        files[0] = file("package.toml", text);
        assert!(matches!(refusal(files), Refusal::Manifest(_)), "{text}");
    }
}

#[test]
fn a_package_needing_a_newer_saya_is_refused() {
    let mut files = good();
    files[0] = file("package.toml", &MANIFEST.replace("0.5.0", "0.6.0"));
    assert_eq!(
        refusal(files.clone()),
        Refusal::NeedsNewerSaya("0.6.0".into())
    );
    assert!(validate(files, "0.6.0").is_ok());
}

#[test]
fn commands_and_skills_must_be_well_formed() {
    let cases = [
        file("commands/empty.md", "---\ndescription: d\n---\n"),
        file("commands/open.md", "---\ndescription: never closes\nbody\n"),
        file(
            "skills/nameless/SKILL.md",
            "---\ndescription: d\n---\nbody\n",
        ),
        file(
            "skills/mismatch/SKILL.md",
            "---\nname: other\ndescription: d\n---\nbody\n",
        ),
    ];
    for case in cases {
        assert!(
            matches!(refusal(with(case.clone())), Refusal::Content { .. }),
            "{}",
            case.path
        );
    }
    let mut binary = file("commands/bin.md", "");
    binary.bytes = vec![0xff, 0xfe, 0x00];
    assert!(matches!(refusal(with(binary)), Refusal::Content { .. }));
    let nul = file("skills/review/data.txt", "a\0b");
    assert!(matches!(refusal(with(nul)), Refusal::Content { .. }));
}

#[test]
fn a_skill_folder_needs_its_skill_file() {
    let files = with(file("skills/orphan/notes.md", "x"));
    assert!(matches!(refusal(files), Refusal::SkillWithoutFile(_)));
}

#[test]
fn commands_and_skills_are_counted() {
    let mut files = vec![file("package.toml", MANIFEST)];
    for n in 0..33 {
        files.push(file(&format!("commands/c{n}.md"), COMMAND));
    }
    assert_eq!(refusal(files), Refusal::TooManyCommands);
    let mut files = vec![file("package.toml", MANIFEST)];
    for n in 0..21 {
        let text = format!("---\nname: s{n}\ndescription: d\n---\nbody\n");
        files.push(file(&format!("skills/s{n}/SKILL.md"), &text));
    }
    assert_eq!(refusal(files), Refusal::TooManySkills);
}

#[test]
fn a_package_with_nothing_to_offer_is_refused() {
    assert_eq!(
        refusal(vec![file("package.toml", MANIFEST)]),
        Refusal::Empty
    );
}
