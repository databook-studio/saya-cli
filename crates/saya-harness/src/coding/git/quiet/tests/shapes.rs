//! Repository shapes: hooks, partial clones, remotes kept as files,
//! submodules, `.git` files, linked worktrees and bare folders.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::super::runs_no_repository_program;
use super::Fixture;
use crate::coding::git::usable_git;

impl Fixture {
    /// A hook that leaves the marker.
    fn hook(&self, hooks: &str) {
        let dir = self.path(hooks);
        fs::create_dir_all(&dir).unwrap();
        let hook = dir.join("post-index-change");
        fs::copy(self.path("program.sh"), &hook).unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Whether a plain `git status` in `dir` runs the trap: the row's proof
    /// that the question it keeps is about something real.
    fn status_runs_it(&self, dir: &str) -> bool {
        // A newer timestamp makes `status` rewrite the index.
        let file = fs::File::options()
            .write(true)
            .open(self.path(dir).join("a.txt"))
            .unwrap();
        file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5))
            .unwrap();
        self.git(dir, &["status"]);
        let ran = self.path("ran").exists();
        let _ = fs::remove_file(self.path("ran"));
        ran
    }

    fn submodule(&self) {
        fs::create_dir(self.path("library")).unwrap();
        self.git("library", &["init", "-q"]);
        fs::write(self.path("library/a.txt"), "a\n").unwrap();
        self.git("library", &["add", "a.txt"]);
        self.git("library", &["commit", "-qm", "a"]);
        let from = self.path("library");
        self.git(
            "repo",
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "--quiet",
                "add",
                from.to_str().unwrap(),
                "dep",
            ],
        );
        self.git("repo", &["commit", "-qm", "dep"]);
    }

    fn append(&self, file: &str, text: &str) {
        let path = self.path(file);
        let mut content = fs::read_to_string(&path).unwrap();
        content.push_str(&text.replace("PROGRAM", self.path("program.sh").to_str().unwrap()));
        fs::write(path, content).unwrap();
    }

    /// The answer for a folder the user opened at `dir`.
    fn quiet_opened(&self, dir: &str) -> bool {
        let dir = self.path(dir);
        runs_no_repository_program(usable_git().unwrap(), &dir, &dir, &self.env())
    }
}

#[test]
fn a_hook_a_read_runs_is_asked_with_no_setting_at_all() {
    let fixture = Fixture::new("");
    fixture.hook("repo/.git/hooks");
    assert!(!fixture.quiet());
    assert!(fixture.status_runs_it("repo"));

    let fixture = Fixture::new("");
    fixture.configure("[core]\n\thooksPath = .husky\n");
    fixture.hook("repo/.husky");
    assert!(!fixture.quiet());
    assert!(fixture.status_runs_it("repo"));
}

#[test]
fn a_partial_clone_is_asked() {
    for config in [
        "[remote \"origin\"]\n\turl = https://example.invalid/r\n\tpromisor = true\n",
        "[remote \"origin\"]\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n\tpromisor = true\n",
        "[remote \"origin\"]\n\tpartialclonefilter = blob:none\n",
        "[extensions]\n\tpartialClone = origin\n",
    ] {
        let fixture = Fixture::new("");
        fixture.configure(config);
        fs::create_dir_all(fixture.path("repo/.git/remotes")).unwrap();
        fs::write(
            fixture.path("repo/.git/remotes/origin"),
            "URL: ../elsewhere\n",
        )
        .unwrap();
        assert!(!fixture.quiet(), "{config}");
    }
}

/// A remote with no address, or one written as a file, matters only to a
/// command that contacts it. None of the unasked ones does outside a partial
/// clone, which is asked above.
#[test]
fn a_remote_no_read_contacts_runs_nothing() {
    let fixture = Fixture::new("");
    fixture.configure("[remote \"there\"]\n\tfetch = +refs/heads/*:refs/remotes/there/*\n");
    fs::create_dir_all(fixture.path("repo/.git/remotes")).unwrap();
    fs::create_dir_all(fixture.path("repo/.git/branches")).unwrap();
    let elsewhere = format!("URL: ext::{}\n", fixture.path("program.sh").display());
    fs::write(fixture.path("repo/.git/remotes/filed"), elsewhere).unwrap();
    fs::write(fixture.path("repo/.git/branches/old"), "../elsewhere\n").unwrap();
    assert!(fixture.quiet());
    for read in [
        &["status"][..],
        &["diff"],
        &["log", "-p"],
        &["show"],
        &["blame", "a.txt"],
        &["branch", "-a"],
        &["remote", "-v"],
    ] {
        fixture.git("repo", read);
    }
    assert!(!fixture.path("ran").exists());
}

#[test]
fn an_ordinary_submodule_is_quiet_and_an_odd_one_is_not() {
    let fixture = Fixture::new("");
    fixture.submodule();
    assert!(fixture.quiet(), "an ordinary submodule");
    assert!(fixture.quiet_in("repo/dep"), "inside the submodule");

    fixture.hook("repo/.git/modules/dep/hooks");
    assert!(!fixture.quiet(), "a hook of the submodule's");
    fs::remove_file(fixture.path("repo/.git/modules/dep/hooks/post-index-change")).unwrap();

    fixture.append(
        "repo/.git/modules/dep/config",
        "[core]\n\tfsmonitor = PROGRAM\n",
    );
    assert!(!fixture.quiet(), "a setting of the submodule's");
    assert!(fixture.status_runs_it("repo/dep"));
}

#[test]
fn a_nested_submodule_is_looked_into() {
    let fixture = Fixture::new("");
    fixture.submodule();
    fs::create_dir(fixture.path("repo/dep/inner")).unwrap();
    fixture.git("repo/dep/inner", &["init", "-q"]);
    fs::write(fixture.path("repo/dep/inner/a.txt"), "a\n").unwrap();
    fixture.git("repo/dep/inner", &["add", "a.txt"]);
    fixture.git("repo/dep/inner", &["commit", "-qm", "a"]);
    fixture.git("repo/dep", &["add", "inner"]);
    assert!(fixture.quiet(), "an ordinary nested repository");
    fixture.hook("repo/dep/inner/.git/hooks");
    assert!(!fixture.quiet());
}

#[test]
fn a_linked_worktree_is_quiet_and_a_borrowed_repository_is_not() {
    let fixture = Fixture::new("");
    fixture.git("repo", &["worktree", "add", "-q", "../linked"]);
    assert!(fixture.quiet_opened("linked"));

    // A folder that only points at a repository it does not belong to.
    fs::create_dir(fixture.path("borrower")).unwrap();
    let pointer = format!("gitdir: {}\n", fixture.path("repo/.git").display());
    fs::write(fixture.path("borrower/.git"), pointer).unwrap();
    assert!(!fixture.quiet_opened("borrower"));
    let pointer = fs::read_to_string(fixture.path("linked/.git")).unwrap();
    fs::write(fixture.path("borrower/.git"), pointer).unwrap();
    assert!(!fixture.quiet_opened("borrower"));
}

#[test]
fn a_bare_folder_inside_is_asked() {
    for config in ["", "[core]\n\tbare = false\n\tworktree = .\n"] {
        let fixture = Fixture::new("");
        fixture.git("repo", &["init", "-q", "--bare", "inner"]);
        fixture.append("repo/inner/config", config);
        fixture.append("repo/inner/config", "[core]\n\tfsmonitor = PROGRAM\n");
        assert!(!fixture.quiet_in("repo/inner"), "{config}");
        assert!(fixture.quiet(), "the repository around it");
    }
}

/// A name ending in a carriage return is another directory than the one
/// without it, and `git` enters the one it names.
#[test]
fn a_submodule_is_judged_by_its_exact_name() {
    let fixture = Fixture::new("");
    for name in ["sub", "sub\r"] {
        fs::create_dir(fixture.path("repo").join(name)).unwrap();
        let dir = format!("repo/{name}");
        fixture.git(&dir, &["init", "-q"]);
        fs::write(fixture.path(&dir).join("a.txt"), "a\n").unwrap();
        fixture.git(&dir, &["add", "a.txt"]);
        fixture.git(&dir, &["commit", "-qm", "a"]);
    }
    let entry = "160000,1111111111111111111111111111111111111111,sub\r";
    fixture.git("repo", &["update-index", "--add", "--cacheinfo", entry]);
    assert!(fixture.quiet(), "nothing in either runs a program");
    fixture.append("repo/sub\r/.git/config", "[core]\n\tfsmonitor = PROGRAM\n");
    assert!(!fixture.quiet());
}

/// A folder whose own name ends in a carriage return is read as itself.
#[test]
fn a_folder_name_is_not_trimmed() {
    let fixture = Fixture::new("");
    for name in ["plain", "plain\r"] {
        fs::create_dir(fixture.path(name)).unwrap();
        fixture.git(name, &["init", "-q"]);
    }
    fixture.append("plain\r/.git/config", "[core]\n\tfsmonitor = PROGRAM\n");
    assert!(fixture.quiet_opened("plain"));
    assert!(!fixture.quiet_opened("plain\r"));
}
