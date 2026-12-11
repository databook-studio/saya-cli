//! The Landlock rule set's `/dev/null` contract, asserted without a
//! Landlock-capable kernel: `build_rules` is pure of syscalls, so these run
//! anywhere the Linux target compiles.

use super::*;

fn rules(handled_access_fs: u64) -> Vec<(std::ffi::CString, u64)> {
    let sb = RunSandbox::new([std::env::temp_dir()], Vec::<(String, u16)>::new())
        .expect("a real root constructs");
    build_rules(&sb, &[PathBuf::from("/bin")], handled_access_fs).expect("the rules marshal")
}

fn path_of(rule: &(std::ffi::CString, u64)) -> &str {
    rule.0.as_c_str().to_str().expect("paths are UTF-8")
}

/// The `/dev/null` rule is the POSIX background-stdin and redirection fix:
/// exactly one rule, on the file, granting read, write and truncate — and
/// only the rights the ruleset handles.
#[test]
fn the_dev_null_rule_grants_read_write_and_truncate_on_the_device() {
    let handled = ROOT_ALLOWED | EXEC_ALLOWED | sys::LANDLOCK_ACCESS_FS_REFER;
    let rules = rules(handled);
    let dev_null: Vec<_> = rules
        .iter()
        .filter(|rule| path_of(rule) == DEV_NULL)
        .collect();
    assert_eq!(dev_null.len(), 1, "exactly one /dev/null rule");
    assert_eq!(
        dev_null[0].1,
        sys::LANDLOCK_ACCESS_FS_READ_FILE
            | sys::LANDLOCK_ACCESS_FS_WRITE_FILE
            | sys::LANDLOCK_ACCESS_FS_TRUNCATE,
        "exactly read, write and truncate on the device"
    );
    assert_eq!(
        DEV_NULL_ALLOWED & handled,
        DEV_NULL_ALLOWED,
        "the device rights must be part of the handled set"
    );
}

/// No rule may name `/dev` or any other device under it: a directory grant
/// would make every device reachable, and only `/dev/null` is needed.
#[test]
fn no_rule_grants_the_dev_directory_or_another_device() {
    let handled = ROOT_ALLOWED | EXEC_ALLOWED | sys::LANDLOCK_ACCESS_FS_REFER;
    for rule in rules(handled) {
        let path = path_of(&rule);
        assert!(
            path != "/dev" && !(path.starts_with("/dev/") && path != DEV_NULL),
            "{path} must never be granted"
        );
    }
}

/// A kernel whose ABI predates TRUNCATE cannot handle it: a rule carrying an
/// unhandled right is EINVAL, so the device rule omits TRUNCATE and keeps
/// read+write.
#[test]
fn the_dev_null_rule_omits_truncate_when_the_ruleset_does_not_handle_it() {
    let handled = (ROOT_ALLOWED | EXEC_ALLOWED | sys::LANDLOCK_ACCESS_FS_REFER)
        & !sys::LANDLOCK_ACCESS_FS_TRUNCATE;
    let rules = rules(handled);
    let (_, allowed) = rules
        .iter()
        .find(|rule| path_of(rule) == DEV_NULL)
        .expect("/dev/null must carry a rule");
    assert_eq!(
        *allowed,
        sys::LANDLOCK_ACCESS_FS_READ_FILE | sys::LANDLOCK_ACCESS_FS_WRITE_FILE,
        "TRUNCATE is not handled by an older ABI and must be omitted"
    );
}

fn sandbox_with_denial(denied: impl FnOnce(&Path) -> PathBuf) -> (RunSandbox, PathBuf) {
    let root = std::fs::canonicalize(std::env::temp_dir()).expect("the temp dir canonicalises");
    let root = root.join(format!("saya-linux-rules-{}", std::process::id()));
    std::fs::create_dir_all(root.join("sub")).expect("the root is creatable");
    let root = std::fs::canonicalize(root).expect("the root canonicalises");
    let sb = RunSandbox::new([root.clone()], Vec::<(String, u16)>::new())
        .expect("a real root constructs")
        .with_write_denied(denied(&root))
        .expect("the denial is inside the root");
    (sb, root)
}

fn root_rule_rights(sb: &RunSandbox, root: &Path) -> u64 {
    let handled = ROOT_ALLOWED | EXEC_ALLOWED | sys::LANDLOCK_ACCESS_FS_REFER;
    let rules = build_rules(sb, &[PathBuf::from("/bin")], handled).expect("the rules marshal");
    let wanted = root.to_str().expect("UTF-8 root");
    rules
        .iter()
        .find(|rule| path_of(rule) == wanted)
        .map(|rule| rule.1)
        .expect("the root carries a rule")
}

/// A denial that covers a whole allowed root is expressible: the root's rule
/// carries read and execute only, never a write, make or remove right.
#[test]
fn a_whole_root_denial_builds_a_read_only_rule() {
    let (sb, root) = sandbox_with_denial(Path::to_path_buf);
    assert!(
        denials_expressible(&sb).is_ok(),
        "a whole-root denial is expressible"
    );
    let rights = root_rule_rights(&sb, &root);
    assert_eq!(rights, EXEC_ALLOWED, "exactly read and execute");
    assert_eq!(
        rights & ROOT_ALLOWED & !EXEC_ALLOWED,
        0,
        "no write-class right"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Without a denial the root keeps its full read+write rule.
#[test]
fn an_undenied_root_keeps_its_write_rule() {
    let root = std::fs::canonicalize(std::env::temp_dir()).expect("temp dir");
    let sb = RunSandbox::new([root.clone()], Vec::<(String, u16)>::new()).expect("root");
    assert_eq!(root_rule_rights(&sb, &root), ROOT_ALLOWED);
}

/// A denial strictly inside a writable root has no Landlock expression: it is
/// refused, never dropped, and the root's rule is never narrowed to fake it.
#[test]
fn a_denial_strictly_inside_a_writable_root_is_still_refused() {
    let (sb, root) = sandbox_with_denial(|root| root.join("sub"));
    assert!(matches!(
        denials_expressible(&sb),
        Err(SandboxError::WriteDenialNotExpressible { .. })
    ));
    let _ = std::fs::remove_dir_all(root);
}

/// A denied root nested inside another, still-writable root would be reopened
/// by the outer rule (rules union), so the policy is refused.
#[test]
fn a_denied_root_nested_in_a_writable_root_is_refused() {
    let (outer, _) = sandbox_with_denial(Path::to_path_buf);
    let root = outer.fs_roots()[0].clone();
    let sb = RunSandbox::new(
        [root.clone(), root.join("sub")],
        Vec::<(String, u16)>::new(),
    )
    .expect("roots construct")
    .with_write_denied(root.join("sub"))
    .expect("the denial is inside a root");
    assert!(matches!(
        denials_expressible(&sb),
        Err(SandboxError::WriteDenialNotExpressible { .. })
    ));
    let _ = std::fs::remove_dir_all(root);
}
