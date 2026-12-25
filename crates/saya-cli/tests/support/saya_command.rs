// The binary under test, started without the provider variables of whoever
// runs the tests: with one exported the binary chooses that provider and says
// so, and with two it refuses as ambiguous. A test that wants a key sets it
// after, and that wins.

// A binary whose only spawning tests are for one system has no caller on others.
#![allow(dead_code)]

#[path = "provider_env.rs"]
mod provider_env;

pub(crate) fn saya() -> std::process::Command {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_saya"));
    for name in provider_env::PROVIDER_ENV {
        command.env_remove(name);
    }
    command
}
