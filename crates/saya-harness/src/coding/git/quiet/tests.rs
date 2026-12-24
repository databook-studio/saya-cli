//! The probe against real repositories that name programs. Each program leaves
//! a marker, so a row also shows that answering ran nothing.

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use super::runs_no_repository_program;
use crate::coding::git::usable_git;

mod shapes;

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    base: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

impl Fixture {
    fn new(global: &str) -> Self {
        let base = std::env::temp_dir().join(format!(
            "saya-quiet-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let fixture = Self { base };
        for dir in ["home", "repo"] {
            std::fs::create_dir(fixture.path(dir)).unwrap();
        }
        std::fs::write(fixture.path("home/.gitconfig"), global).unwrap();
        let program = fixture.path("program.sh");
        std::fs::write(
            &program,
            format!(
                "#!/bin/sh\necho ran >> '{}'\ncat\n",
                fixture.path("ran").display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        fixture.git("repo", &["init", "-q"]);
        std::fs::write(fixture.path("repo/a.txt"), "a\n").unwrap();
        fixture.git("repo", &["add", "a.txt"]);
        fixture.git("repo", &["commit", "-qm", "a"]);
        fixture
    }

    fn path(&self, name: &str) -> PathBuf {
        self.base.canonicalize().unwrap().join(name)
    }

    fn env(&self) -> Vec<(OsString, OsString)> {
        vec![
            ("HOME".into(), self.path("home").into()),
            ("PATH".into(), std::env::var_os("PATH").unwrap()),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ]
    }

    fn git(&self, dir: &str, args: &[&str]) {
        let status = Command::new(usable_git().unwrap())
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .current_dir(self.path(dir))
            .env_clear()
            .envs(self.env())
            .output()
            .unwrap();
        assert!(status.status.success(), "git {args:?}: {status:?}");
    }

    /// Appends to the repository's own settings, `PROGRAM` standing for the
    /// script.
    fn configure(&self, text: &str) {
        let config = self.path("repo/.git/config");
        let mut content = std::fs::read_to_string(&config).unwrap();
        content.push_str(&text.replace("PROGRAM", self.path("program.sh").to_str().unwrap()));
        std::fs::write(config, content).unwrap();
    }

    fn quiet_in(&self, dir: &str) -> bool {
        let answer = runs_no_repository_program(
            usable_git().unwrap(),
            &self.path(dir),
            &self.path("repo"),
            &self.env(),
        );
        assert!(!self.path("ran").exists(), "answering ran a program");
        answer
    }

    fn quiet(&self) -> bool {
        self.quiet_in("repo")
    }
}

#[test]
fn an_ordinary_repository_is_quiet() {
    let fixture = Fixture::new("[user]\n\tname = t\n");
    fixture.configure(
        "[remote \"origin\"]\n\turl = https://example.invalid/r.git\n\
         \tfetch = +refs/heads/*:refs/remotes/origin/*\n\
         [branch \"release/v1.0\"]\n\tremote = origin\n\tmerge = refs/heads/release/v1.0\n\
         [lfs \"https://example.invalid/r.git/info/lfs\"]\n\taccess = basic\n\
         [lfs]\n\trepositoryformatversion = 0\n\
         [core]\n\tfsmonitor = true\n\thooksPath = .husky\n\
         [color \"status\"]\n\tadded = green\n\
         [advice]\n\tdetachedHead = false\n\
         [branch \"main\"]\n\tvscode-merge-base = origin/main\n\tgk-merge-target = origin/main\n\
         \tgithub-pr-owner-number = \"o#r#1\"\n\
         [remote \"origin\"]\n\tgh-resolved = base\n",
    );
    assert!(fixture.quiet());
}

/// The machine's own settings count too, however this `git` labels them: the
/// one Apple ships reports a scope of `unknown`.
#[test]
fn the_installations_own_settings_are_trusted() {
    let fixture = Fixture::new("");
    let mut env = fixture.env();
    env.retain(|(name, _)| name != "GIT_CONFIG_NOSYSTEM");
    let repo = fixture.path("repo");
    assert!(runs_no_repository_program(
        usable_git().unwrap(),
        &repo,
        &repo,
        &env
    ));
}

/// The user's own settings are trusted, `git lfs install` among them.
#[test]
fn programs_the_users_own_settings_name_are_trusted() {
    let fixture = Fixture::new(
        "[filter \"lfs\"]\n\tclean = git-lfs clean -- %f\n\tsmudge = git-lfs smudge -- %f\n\
         \tprocess = git-lfs filter-process\n\trequired = true\n\
         [core]\n\tpager = less\n[alias]\n\tst = status\n",
    );
    assert!(fixture.quiet());
}

#[test]
fn a_repository_that_names_a_program_is_not_quiet() {
    for setting in [
        "[core] fsmonitor = PROGRAM\n",
        "[core]\n\tfsmonitor = PROGRAM\n",
        "[core]\n\tpager = PROGRAM\n",
        "[core]\n\tsshCommand = PROGRAM\n",
        "[core]\n\teditor = PROGRAM\n",
        "[core]\n\tattributesFile = x\n",
        "[core]\n\tworktree = ../..\n",
        "[filter \"x\"]\n\tclean = PROGRAM\n",
        "[filter \"x\"] smudge = PROGRAM\n",
        "[filter \"x\"]\n\tprocess = PROGRAM\n",
        "[filter \"lfs\"]\n\tprocess = git-lfs filter-process\n",
        "[diff]\n\texternal = PROGRAM\n",
        "[diff \"x\"]\n\ttextconv = PROGRAM\n",
        "[diff \"x\"]\n\tcommand = PROGRAM\n",
        "[merge \"x\"]\n\tdriver = PROGRAM\n",
        "[log]\n\tshowSignature = true\n",
        "[gpg]\n\tprogram = PROGRAM\n",
        "[alias]\n\tst = !PROGRAM\n",
        "[sequence]\n\teditor = PROGRAM\n",
        "[credential]\n\thelper = !PROGRAM\n",
        "[pager]\n\tstatus = PROGRAM\n",
        "[lfs \"extension.x\"]\n\tclean = PROGRAM\n",
        "[lfs \"customtransfer.x\"]\n\tpath = PROGRAM\n",
        "[remote \"origin\"]\n\tpromisor = true\n",
        "[include]\n\tpath = extra\n",
        "[includeIf \"onbranch:none\"]\n\tpath = extra\n",
        "[something]\n\tnew = 1\n",
    ] {
        let fixture = Fixture::new("");
        fixture.configure(setting);
        assert!(!fixture.quiet(), "{setting:?}");
    }
}

/// The same keys, wherever the repository supplies them from.
#[test]
fn included_and_worktree_settings_are_the_repositorys() {
    let fixture = Fixture::new("");
    let extra = format!(
        "[core]\n\tpager = {}\n",
        fixture.path("program.sh").display()
    );
    std::fs::write(fixture.path("repo/.git/extra"), &extra).unwrap();
    fixture.configure("[include]\n\tpath = extra\n");
    assert!(!fixture.quiet());

    let fixture = Fixture::new("");
    fixture.git("repo", &["config", "extensions.worktreeConfig", "true"]);
    assert!(fixture.quiet());
    fixture.git("repo", &["config", "--worktree", "core.pager", "less"]);
    assert!(!fixture.quiet());
}

/// `git` goes into a submodule only when it is checked out, and one reached
/// through a link is another repository than the folder shows.
#[test]
fn a_submodule_is_judged_by_what_git_would_enter() {
    let fixture = Fixture::new("");
    let commit = "1111111111111111111111111111111111111111";
    let entry = format!("160000,{commit},inner");
    fixture.git("repo", &["update-index", "--add", "--cacheinfo", &entry]);
    assert!(fixture.quiet(), "nothing is checked out");
    std::fs::create_dir(fixture.path("elsewhere")).unwrap();
    fixture.git("elsewhere", &["init", "-q"]);
    std::os::unix::fs::symlink(fixture.path("elsewhere"), fixture.path("repo/inner")).unwrap();
    assert!(!fixture.quiet());
}

#[test]
fn the_hook_a_status_runs_is_looked_for_where_git_looks() {
    let fixture = Fixture::new("");
    std::fs::copy(
        fixture.path("program.sh"),
        fixture.path("repo/.git/hooks/post-index-change"),
    )
    .unwrap();
    assert!(!fixture.quiet());

    let fixture = Fixture::new("");
    std::fs::create_dir(fixture.path("repo/.husky")).unwrap();
    std::fs::write(fixture.path("repo/.husky/post-index-change"), "x").unwrap();
    fixture.configure("[core]\n\thooksPath = .husky\n");
    assert!(!fixture.quiet());

    // The user's own relative hooks path is found in the folder.
    let fixture = Fixture::new("[core]\n\thooksPath = hooks\n");
    std::fs::create_dir(fixture.path("repo/hooks")).unwrap();
    std::fs::write(fixture.path("repo/hooks/post-index-change"), "x").unwrap();
    assert!(!fixture.quiet());
}

#[test]
fn the_users_settings_that_reach_into_the_folder_are_not_trusted() {
    for global in [
        "[core]\n\tfsmonitor = ./monitor\n",
        "[core]\n\tfsmonitor = .git/hooks/query-watchman\n",
        "[diff]\n\tsubmodule = diff\n",
    ] {
        assert!(!Fixture::new(global).quiet(), "{global:?}");
    }
}

#[test]
fn a_variable_that_names_a_program_or_another_repository_is_not_quiet() {
    for name in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_EXTERNAL_DIFF",
        "GIT_CONFIG_COUNT",
        "GIT_CONFIG_GLOBAL",
        "GIT_CONFIG_PARAMETERS",
        "GIT_EXEC_PATH",
        "GIT_INDEX_FILE",
        "GIT_SOMETHING_NEW",
    ] {
        let fixture = Fixture::new("");
        let mut env = fixture.env();
        env.push((name.into(), "x".into()));
        let quiet = runs_no_repository_program(
            usable_git().unwrap(),
            &fixture.path("repo"),
            &fixture.path("repo"),
            &env,
        );
        assert!(!quiet, "{name}");
    }
}

#[test]
fn a_repository_kept_outside_the_folder_or_none_at_all_is_not_quiet() {
    let fixture = Fixture::new("");
    std::fs::create_dir(fixture.path("repo/sub")).unwrap();
    assert!(
        fixture.quiet_in("repo/sub"),
        "a directory of the repository"
    );
    // The folder opened is below the repository's own top.
    let inside = runs_no_repository_program(
        usable_git().unwrap(),
        &fixture.path("repo/sub"),
        &fixture.path("repo/sub"),
        &fixture.env(),
    );
    assert!(!inside);

    // A pointer file naming a repository elsewhere.
    std::fs::rename(fixture.path("repo/.git"), fixture.path("elsewhere.git")).unwrap();
    assert!(!fixture.quiet(), "no repository");
    let pointer = format!("gitdir: {}\n", fixture.path("elsewhere.git").display());
    std::fs::write(fixture.path("repo/.git"), pointer).unwrap();
    assert!(!fixture.quiet(), "a pointer");
}

/// A repository nested in the folder answers for itself.
#[test]
fn a_nested_repository_is_read_where_the_command_starts() {
    let fixture = Fixture::new("");
    std::fs::create_dir(fixture.path("repo/inner")).unwrap();
    fixture.git("repo/inner", &["init", "-q"]);
    let mut config = std::fs::read_to_string(fixture.path("repo/inner/.git/config")).unwrap();
    config.push_str("[core]\n\tpager = less\n");
    std::fs::write(fixture.path("repo/inner/.git/config"), config).unwrap();
    assert!(fixture.quiet());
    assert!(!fixture.quiet_in("repo/inner"));
}

#[test]
fn a_missing_git_is_no_answer() {
    let fixture = Fixture::new("");
    let repo: &Path = &fixture.path("repo");
    assert!(!runs_no_repository_program(
        &fixture.path("no-git"),
        repo,
        repo,
        &fixture.env()
    ));
}
