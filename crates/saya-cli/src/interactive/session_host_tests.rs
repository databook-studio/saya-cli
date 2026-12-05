//! The host lane is withdrawn: `[host_commands]` shapes nothing, so it can
//! neither refuse a session nor go unmentioned.

use super::{HostLaunch, compose_host_lane};

fn stated(pass_env: &[&str]) -> saya_config::ResolvedHostCommands {
    saya_config::ResolvedHostCommands {
        pass_env: pass_env.iter().map(|name| (*name).to_owned()).collect(),
        stated: true,
        ..Default::default()
    }
}

#[test]
fn an_unset_pass_env_name_no_longer_refuses_the_session() {
    let launch = HostLaunch::from_config_for_tests(stated(&["SAYA_W211_NEVER_SET_VARIABLE"]));
    let root = std::env::temp_dir();
    let composed = compose_host_lane(&launch, Some(&root), Some("/usr/bin".to_owned()));
    assert!(
        composed.is_ok(),
        "a setting nothing reads must not refuse the session: {:?}",
        composed.err()
    );
}

#[test]
fn a_stated_section_earns_one_startup_notice_naming_shell() {
    let launch = HostLaunch::from_config_for_tests(stated(&[]));
    let root = std::env::temp_dir();
    let (_, notice) =
        compose_host_lane(&launch, Some(&root), Some("/usr/bin".to_owned())).expect("composes");
    let notice = notice.expect("a stated section is mentioned once at startup");
    assert!(
        notice.contains("`shell`"),
        "names the replacement: {notice}"
    );
    let quiet = HostLaunch::from_config_for_tests(saya_config::ResolvedHostCommands::default());
    let (_, none) =
        compose_host_lane(&quiet, Some(&root), Some("/usr/bin".to_owned())).expect("composes");
    assert_eq!(none, None, "an unstated section says nothing");
}
