//! The rig's folder is its own: tests run in parallel inside one process, so a
//! label shared by two tests must never name one folder (the first to finish
//! would delete the other's).

use super::fixture::Rig;

#[test]
fn two_rigs_with_one_label_get_their_own_folders() {
    let first = Rig::new("shared-label", vec![]);
    let second = Rig::new("shared-label", vec![]);
    assert_ne!(first.root, second.root);
    first.write_config("config.toml", "# first\n");
    drop(second);
    assert!(
        first.root.join("config/config.toml").is_file(),
        "dropping one rig leaves the other's files"
    );
}

#[test]
fn checkout_rigs_with_one_label_get_their_own_folders() {
    let first = Rig::in_checkout("shared-label", vec![]);
    let second = Rig::in_checkout("shared-label", vec![]);
    assert_ne!(first.root, second.root);
}
