//! P1: the path and layout rules, including the adversarial spellings.

use super::super::refusal::Refusal;
use super::super::tree::{File, validate};
use super::fixtures::{MANIFEST, SAYA, file, with};

fn refusal(files: Vec<File>) -> Refusal {
    validate(files, SAYA).expect_err("the tree must be refused")
}

#[test]
fn depth_is_bounded() {
    let ok = "skills/review/a/b/c/d.md";
    assert!(validate(with(file(ok, "x")), SAYA).is_ok());
    let deep = "skills/review/a/b/c/d/e.md";
    assert!(matches!(
        refusal(with(file(deep, "x"))),
        Refusal::TooDeep { .. }
    ));
}

#[test]
fn unsafe_names_are_refused() {
    let cases = [
        "skills/review/UPPER.md",
        "skills/review/has space.md",
        "skills/review/semi;colon.md",
        "skills/review/back\\slash.md",
        "skills/review/new\nline.md",
        "skills/review/nul\0.md",
        "skills/review//double.md",
        "skills/review/trail.md.",
        "skills/review/con.md",
        "skills/review/COM1.txt",
        "skills/review/nul.txt",
        "skills/review/e\u{301}.md",
        "skills/review/\u{e9}.md",
        "skills/review/\u{202e}evil.md",
        "skills/review/Skill.md",
    ];
    for path in cases {
        assert!(
            matches!(refusal(with(file(path, "x"))), Refusal::BadPath { .. }),
            "{path:?}"
        );
    }
}

#[test]
fn a_git_path_inside_the_tree_is_refused() {
    for path in [
        ".git/config",
        "skills/review/.git/config.toml",
        "skills/review/.gitattributes",
        ".gitmodules",
        "commands/.git.md",
        ".saya/skills/x/SKILL.md",
    ] {
        assert!(
            matches!(refusal(with(file(path, "x"))), Refusal::BadPath { .. }),
            "{path}"
        );
    }
}

#[test]
fn traversal_is_refused() {
    for path in [
        "../escape.md",
        "skills/../../etc.md",
        "skills/review/../x.md",
        "/abs.md",
        "./package.md",
        "skills/review/./x.md",
    ] {
        assert!(
            matches!(refusal(with(file(path, "x"))), Refusal::BadPath { .. }),
            "{path}"
        );
    }
}

#[test]
fn paths_that_fold_to_one_collide() {
    let first = file("skills/review/notes.md", "a");
    let second = file("skills/review/NOTES.md", "b");
    // `NOTES.md` is itself a bad path; the fold must still be caught for the
    // one uppercase name a package may carry.
    assert!(matches!(refusal(with(second)), Refusal::BadPath { .. }));
    let skill_upper = file("skills/review/SKILL.md", "dup");
    let skill_lower = file("skills/review/skill.md", "dup");
    let mut files = vec![file("package.toml", MANIFEST), skill_upper, skill_lower];
    files.push(first);
    assert!(matches!(refusal(files), Refusal::Collision { .. }));
}

#[test]
fn a_path_outside_the_layout_is_refused() {
    for path in [
        "docs/guide.md",
        "hooks/pre.md",
        "commands/sub/x.md",
        "commands/UP.md",
        "skills/review.md",
        "skills/Bad_Name/SKILL.md",
        "mcp.toml",
    ] {
        let error = refusal(with(file(path, "x")));
        assert!(
            matches!(error, Refusal::Layout { .. } | Refusal::BadPath { .. }),
            "{path}: {error:?}"
        );
    }
}

#[test]
fn a_huge_path_is_refused_without_echoing_it() {
    let path = format!("skills/review/{}.md", "a".repeat(5000));
    let error = refusal(with(file(&path, "x")));
    assert!(matches!(error, Refusal::BadPath { .. }));
    assert!(error.to_string().len() < 300, "{error}");
}

#[test]
fn readme_and_license_are_kept_but_never_loaded() {
    for name in ["README.md", "LICENSE", "LICENSE.md", "LICENSE.txt"] {
        let package = validate(with(file(name, "text")), SAYA).expect(name);
        assert!(package.files.iter().any(|f| f.path == name));
        assert!(
            package
                .commands
                .iter()
                .chain(&package.skills)
                .all(|i| i.name != name)
        );
    }
    for name in ["readme.md", "License", "docs/README.md", "README"] {
        assert!(validate(with(file(name, "x")), SAYA).is_err(), "{name}");
    }
}
