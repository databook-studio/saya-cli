//! `saya mcp add`, `remove` and `test`: the terminal's adapter over
//! [`crate::mcp::manage`]. It reads words, prints statements and asks; every
//! rule is the shared module's.

use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use saya_config::{KeyStore, ResolvedMcpServer};
use serde_json::Value;

use crate::cli::{GlobalOptions, McpCommand};
use crate::config::runtime::RuntimeConfig;
use crate::mcp::client::{Failed, Offered, Stop};
use crate::mcp::manage;

mod print;
mod words;

pub(crate) use words::Add;

/// What the commands work on, stated once so a test runs the whole command.
pub(crate) struct Env<'a> {
    pub(crate) runtime: RuntimeConfig,
    /// The folder of the user's own `config.toml`.
    pub(crate) dir: PathBuf,
    pub(crate) keys: Arc<dyn KeyStore>,
    /// Asks a yes/no question about the text; `None` when nobody can be asked.
    pub(crate) confirm: &'a mut dyn FnMut(&str) -> Option<bool>,
    /// Says something before it is done.
    pub(crate) say: &'a mut dyn FnMut(&str),
    pub(crate) reload: &'a dyn Fn() -> Result<(), String>,
}

/// The exit code and what there is to say.
pub(crate) type Outcome = Result<String, String>;

/// Runs one server until it listed its tools, or Ctrl-C. The server leads a
/// process group of its own, so the terminal's interrupt has to be passed on.
fn started(env: &mut Env<'_>, server: ResolvedMcpServer) -> Result<Offered, Failed> {
    (env.say)(&words::patience(&server));
    let stop = Arc::new(Stop::default());
    let resolver = Box::new(manage::resolver(&env.runtime, &env.keys));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| Failed::because(error.to_string()))?;
    runtime.block_on(async {
        let test =
            crate::mcp::client::test(server, resolver, Arc::clone(&stop), manage::TEST_LIMIT);
        tokio::pin!(test);
        tokio::select! {
            ran = &mut test => ran,
            _ = tokio::signal::ctrl_c() => {
                stop.fire();
                test.await
            }
        }
    })
}

fn add(env: &mut Env<'_>, asked: &Add) -> Outcome {
    let wanted = asked.wanted()?;
    let change = manage::validated(&wanted).map_err(words::refused)?;
    let changes = [change];
    manage::permitted(&env.runtime, &changes).map_err(words::refused)?;
    let name = wanted.name.as_str();
    let existing = env
        .runtime
        .resolved
        .mcp_servers
        .servers
        .iter()
        .any(|server| server.name() == name);
    if existing && !asked.replace {
        return Err(format!(
            "{name} is already configured; pass --replace to change it"
        ));
    }
    let (planned, unused) =
        manage::planned_change(&env.dir, &changes).map_err(|error| error.to_string())?;
    if planned.profile_changes.is_empty() {
        return Ok(format!(
            "{name} is already set up that way; nothing was changed."
        ));
    }
    let names = [name.to_owned()];
    let statements = manage::statements(&env.runtime, &env.keys, &planned.content, &names);
    let stated = statements
        .first()
        .ok_or("the planned server could not be described")?;
    let mut shown = print::statement(stated);
    shown.push_str(&print::unused(&unused));
    if !asked.yes {
        let question = if asked.test {
            "Start it to test it, and save it if that works?"
        } else {
            "Save this server?"
        };
        match (env.confirm)(&format!("{shown}{question}")) {
            Some(true) => {}
            Some(false) => return Err("Not saved; nothing was changed.".into()),
            None => {
                return Err(format!(
                    "{shown}There is no terminal to ask on; nothing was changed. \
                     Run it again with --yes to save."
                ));
            }
        }
    }
    let mut said = if asked.yes { shown } else { String::new() };
    if asked.test {
        let server = manage::chosen_for_test(&env.runtime, Some(&planned.content), name, None)
            .map_err(words::unknown)?;
        let offered = started(env, server).map_err(|why| {
            let why = words::failed(name, why);
            format!("{said}The test failed, so nothing was saved: {why}")
        })?;
        said.push_str(&print::offered(&offered));
    }
    let leaving = manage::leaving_sign_in(&env.runtime, &planned.content);
    manage::save(&env.dir, &planned, env.reload).map_err(|error| error.to_string())?;
    said.push_str(&print::forgotten(&manage::forget(&leaving, &env.keys)));
    let file = env.dir.join(crate::setup::CONFIG_FILE);
    said.push_str(&format!("Saved {name} to {}.", file.display()));
    if asked.sign_in {
        said.push_str(&format!("\nSign in with `saya mcp login {name}`."));
    }
    Ok(said)
}

fn remove(env: &mut Env<'_>, name: &str) -> Outcome {
    let wanted = manage::Wanted {
        name: name.to_owned(),
        reach: None,
    };
    let changes = [manage::validated(&wanted).map_err(words::refused)?];
    manage::permitted(&env.runtime, &changes).map_err(words::refused)?;
    let configured = &env.runtime.resolved.mcp_servers.servers;
    if !configured.iter().any(|server| server.name() == name) {
        return Err(words::unknown(manage::Unknown::NoSuchServer));
    }
    let (planned, unused) =
        manage::planned_change(&env.dir, &changes).map_err(|error| error.to_string())?;
    let leaving = manage::leaving_sign_in(&env.runtime, &planned.content);
    manage::save(&env.dir, &planned, env.reload).map_err(|error| error.to_string())?;
    let forgotten = print::forgotten(&manage::forget(&leaving, &env.keys));
    Ok(format!(
        "{}{forgotten}Removed {name}.",
        print::unused(&unused)
    ))
}

fn test(env: &mut Env<'_>, name: &str) -> Outcome {
    let listing = manage::list(&env.runtime, &env.keys, None);
    let stated = listing
        .servers
        .iter()
        .map(|listed| &listed.statement)
        .find(|statement| statement["name"] == name)
        .ok_or_else(|| words::unknown(manage::Unknown::NoSuchServer))?;
    let what = if stated["kind"] == "web" {
        "This contacts:"
    } else {
        "This starts:"
    };
    (env.say)(&format!("{what}\n{}", print::statement(stated)));
    let digest = stated["digest"].as_str().map(str::to_owned);
    let server = manage::chosen_for_test(&env.runtime, None, name, digest.as_deref())
        .map_err(words::unknown)?;
    let offered = started(env, server)
        .map_err(|why| format!("The test failed: {}", words::failed(name, why)))?;
    Ok(print::offered(&offered).trim_end().to_owned())
}

/// Runs the command; `Err` is a failure to exit non-zero with.
pub(crate) fn run_with(command: &McpCommand, env: &mut Env<'_>) -> Outcome {
    match command {
        McpCommand::Add(asked) => add(env, asked),
        McpCommand::Remove { server } => remove(env, server),
        McpCommand::Test { server } => test(env, server),
        _ => Err("not a command that changes or tests a server".into()),
    }
}

/// Prints the question on stderr and reads one line, when stdin is a terminal.
fn ask_on_terminal(text: &str) -> Option<bool> {
    if !std::io::stdin().is_terminal() {
        return None;
    }
    eprint!("{text} [y/N] ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).ok()?;
    Some(matches!(line.trim(), "y" | "Y" | "yes"))
}

/// The real configuration, key store and terminal.
pub(crate) fn run(
    options: &GlobalOptions,
    command: &McpCommand,
) -> Result<i32, Box<dyn std::error::Error>> {
    let runtime = crate::config::runtime::load(options, Path::new("."))?;
    let dir = crate::config::sources::user_config_dir();
    let reload = || {
        crate::config::runtime::load(options, Path::new("."))
            .map(|_| ())
            .map_err(|error| error.to_string())
    };
    let mut confirm = ask_on_terminal;
    let mut say = |text: &str| eprint!("{text}");
    let mut env = Env {
        runtime,
        dir,
        keys: saya_config::os_key_store(),
        confirm: &mut confirm,
        say: &mut say,
        reload: &reload,
    };
    match run_with(command, &mut env) {
        Ok(said) => crate::commands::result(said, options.format.into()),
        Err(why) => crate::commands::failure_message(1, why, options.format.into()),
    }
}

/// A statement's words as one line, as `list` shows them.
pub(crate) fn target(statement: &Value) -> String {
    print::target(statement)
}
