// P4: installed packages as the third source of commands.

/// A package's `commands/` folder, as the store would hold it.
struct PackageDir {
    root: CommandsDir,
}

impl PackageDir {
    fn new(tag: &str) -> Self {
        let root = CommandsDir::new(tag);
        std::fs::create_dir_all(root.0.join("commands")).expect("commands folder");
        Self { root }
    }

    fn write(&self, name: &str, body: &str) -> PathBuf {
        self.root.write(&format!("commands/{name}"), body)
    }

    fn provided(&self, origin: &str, project: bool) -> crate::plugins::packages::provided::Provided {
        crate::plugins::packages::provided::Provided {
            origin: origin.into(),
            project,
            commands_dir: self.root.0.join("commands"),
            skills_dir: self.root.0.join("skills"),
        }
    }
}

fn set_of(provided: Vec<crate::plugins::packages::provided::Provided>) -> PackageSet {
    PackageSet {
        provided,
        notices: Vec::new(),
    }
}

#[test]
fn a_package_command_loads_and_expands_like_any_other() {
    let package = PackageDir::new("pkg-basic");
    package.write("audit.md", "---\ndescription: Audit it\n---\nAudit $ARGUMENTS\n");
    let commands = load_with(&missing_dir("u1"), None, &set_of(vec![package.provided("team@0123456", false)]));
    let command = commands.get("audit").expect("loaded");
    assert_eq!(command.source, CommandSource::Package);
    assert_eq!(command.origin.as_deref(), Some("team@0123456"));
    assert_eq!(
        commands.route("/audit the diff"),
        UserLine::Prompt("Audit the diff".into())
    );
    assert!(commands.notices().is_empty(), "{:?}", commands.notices());
}

#[test]
fn a_user_or_project_command_keeps_its_name_and_the_notice_names_both() {
    let package = PackageDir::new("pkg-collide");
    package.write("mine.md", "package version\n");
    package.write("repo.md", "package version\n");
    package.write("other.md", "package other\n");
    let user = CommandsDir::new("collide-user");
    user.write("mine.md", "user version\n");
    let project = CommandsDir::new("collide-project");
    project.write("repo.md", "project version\n");
    let commands = load_with(&user.0, Some(&project.0), &set_of(vec![package.provided("team@0123456", false)]));
    assert_eq!(commands.get("mine").unwrap().body, "user version");
    assert_eq!(commands.get("repo").unwrap().body, "project version");
    assert_eq!(commands.get("other").unwrap().body, "package other");
    let notes = commands.notices();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes.iter().all(|n| n.contains("package team@0123456")), "{notes:?}");
    assert!(notes.iter().any(|n| n.contains("the user command")), "{notes:?}");
    assert!(notes.iter().any(|n| n.contains("the project command")), "{notes:?}");
}

#[test]
fn the_first_package_wins_a_name_between_packages() {
    let one = PackageDir::new("pkg-one");
    one.write("dup.md", "one\n");
    let two = PackageDir::new("pkg-two");
    two.write("dup.md", "two\n");
    let commands = load_with(
        &missing_dir("u2"),
        None,
        &set_of(vec![one.provided("one@1111111", false), two.provided("two@2222222", false)]),
    );
    let command = commands.get("dup").unwrap();
    assert_eq!(command.body, "one");
    assert_eq!(command.origin.as_deref(), Some("one@1111111"));
    assert!(commands.notices().iter().any(|n| n.contains("two@2222222") && n.contains("one@1111111")));
}

#[cfg(feature = "databases")]
#[test]
fn a_package_may_replace_a_shipped_default_but_never_a_real_built_in() {
    let package = PackageDir::new("pkg-builtin");
    package.write("commit.md", "package commit\n");
    package.write("help.md", "package help\n");
    package.write("sql.md", "package sql\n");
    let commands = load_with(&missing_dir("u3"), None, &set_of(vec![package.provided("team@0123456", false)]));
    assert_eq!(commands.get("commit").unwrap().origin.as_deref(), Some("team@0123456"));
    assert!(commands.get("help").is_none() && commands.get("sql").is_none());
    let notes = commands.notices();
    assert!(notes.iter().any(|n| n.contains("replaces the built-in")), "{notes:?}");
    assert!(notes.iter().filter(|n| n.contains("is a built-in command")).count() == 2, "{notes:?}");
}

#[test]
fn the_global_command_cap_is_shared_with_packages() {
    let package = PackageDir::new("pkg-cap");
    let user = CommandsDir::new("cap-user");
    let seeded = UserCommands::default().ready().count();
    for n in 0..(MAX_COMMAND_FILES - seeded - 1) {
        user.write(&format!("u{n:02}.md"), "body\n");
    }
    package.write("pa.md", "a\n");
    package.write("pb.md", "b\n");
    let commands = load_with(&user.0, None, &set_of(vec![package.provided("team@0123456", false)]));
    assert!(commands.get("pa").is_some() && commands.get("pb").is_none());
    assert!(commands.notices().iter().any(|n| n.contains("at most")), "{:?}", commands.notices());
    assert!(commands.ready().count() <= MAX_COMMAND_FILES);
}

#[cfg(unix)]
#[test]
fn a_symlinked_or_oversize_package_command_is_refused() {
    let package = PackageDir::new("pkg-bad");
    let outside = package.root.write("outside.md", "secret\n");
    std::os::unix::fs::symlink(&outside, package.root.0.join("commands/linked.md")).unwrap();
    package.write("big.md", &"x".repeat(MAX_COMMAND_FILE_BYTES + 1));
    let commands = load_with(&missing_dir("u4"), None, &set_of(vec![package.provided("team@0123456", false)]));
    assert!(commands.get("linked").is_none() && commands.get("big").is_none());
    assert_eq!(commands.notices().len(), 2, "{:?}", commands.notices());
}

#[test]
fn help_names_the_package_and_commit() {
    let package = PackageDir::new("pkg-help");
    package.write("audit.md", "---\ndescription: Audit it\n---\nbody\n");
    let commands = load_with(&missing_dir("u5"), None, &set_of(vec![package.provided("team@0123456", false)]));
    let text = user_command_help(commands.get("audit").unwrap());
    assert!(text.contains("package team@0123456"), "{text}");
    assert!(user_commands_section(&commands).contains("/audit — Audit it"));
}

#[test]
fn with_no_package_the_commands_are_exactly_what_they_were() {
    let user = CommandsDir::new("parity");
    user.write("mine.md", "---\ndescription: d\n---\nbody\n");
    let plain = load(&user.0, None);
    assert_eq!(plain, load_with(&user.0, None, &PackageSet::default()));
    let empty_package = PackageDir::new("pkg-empty");
    let with_empty = load_with(&user.0, None, &set_of(vec![empty_package.provided("team@0123456", false)]));
    assert_eq!(plain, with_empty);
    assert_eq!(user_commands_section(&plain), user_commands_section(&with_empty));
}

#[test]
fn resolver_notices_are_kept() {
    let packages = PackageSet {
        provided: Vec::new(),
        notices: vec!["package x: skipped, not trusted".into()],
    };
    let commands = load_with(&missing_dir("u6"), None, &packages);
    assert_eq!(commands.notices(), ["package x: skipped, not trusted"]);
}
