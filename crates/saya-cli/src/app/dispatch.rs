use super::*;

pub(super) fn dispatch(cli: Cli) -> Result<i32, Box<dyn std::error::Error>> {
    // The retired `saya coding` spelling answers before any guard or config
    // load: it names where the verb moved, and it must not be reinterpreted
    // as a surface that reads a global flag (or as a runtime/config error).
    if let Some(Command::Coding { command }) = cli.command.as_ref() {
        return commands::failure_message(
            2,
            crate::cli::retired::moved_message(command.as_ref()),
            cli.options.format.into(),
        );
    }
    // Before every branch below, including the ones that dispatch early
    // (`completions`, `setup`, `runtime`, `mcp serve`, `config init`): the
    // flag is a global arg, so clap accepts it on any subcommand, and a
    // subcommand with no tool surface refuses it rather than dropping it.
    refuse_tools_on_subcommand(cli.command.as_ref(), &cli.options)?;
    // Three spellings of one consent: statement in pairs is refused, and a
    // deprecated spelling says on stderr that it is one — once, before any
    // surface runs.
    if let Err(message) = refuse_conflicting_consent(
        cli.options.mode.as_deref(),
        cli.options.permission_mode.as_deref(),
        cli.options.approval_mode.as_deref(),
    ) {
        return commands::failure_message(2, message, cli.options.format.into());
    }
    if let Some(note) = consent_alias_note(&cli.options) {
        eprintln!("{note}");
    }
    // `-p` is a whole launch: a subcommand beside it is a second intent,
    // refused before either surface runs.
    if let Err(message) =
        crate::cli::print::refuse_subcommand(cli.command.as_ref(), cli.print.task.as_deref())
    {
        return commands::failure_message(2, message, cli.options.format.into());
    }
    let Some(command) = cli.command.clone() else {
        warn_interrupted_setup();
        if cli.print.task.is_some() {
            return super::print::dispatch(cli);
        }
        if cli.options.non_interactive {
            return Err("non-interactive mode requires a subcommand".into());
        }
        crate::local_metrics::set_enabled(cli.options.verbose);
        return interactive::run(cli);
    };
    // Runtime install/check commands are explicit local operator actions.
    // Dispatch them before setup recovery, config resolution, provider setup,
    // or state-store creation; their owner controls any local effects.
    if let Command::Runtime {
        command: runtime_command,
    } = &command
    {
        refuse_workspace_on_subcommand(Some(&command), cli.options.workspace.as_deref())?;
        refuse_turn_file_on_subcommand(cli.options.turn_file.as_deref())?;
        refuse_permission_mode_on_subcommand(cli.options.permission_mode.as_deref())?;
        refuse_session_launch_flags_on_subcommand(&command, &cli.options)?;
        return match runtime_command {
            crate::cli::RuntimeCommand::InstallNode { yes: false } => commands::failure_message(
                2,
                "Node.js and npm installation requires explicit --yes; no files were changed."
                    .to_owned(),
                cli.options.format.into(),
            ),
            crate::cli::RuntimeCommand::InstallNode { yes: true } => {
                commands::runtime::install_node(cli.options.format.into())
            }
            crate::cli::RuntimeCommand::InstallDeps { yes: false, .. } => {
                commands::failure_message(
                    2,
                    "npm dependency acquisition requires explicit --yes; no files were changed."
                        .to_owned(),
                    cli.options.format.into(),
                )
            }
            crate::cli::RuntimeCommand::InstallDeps { project, yes: true } => {
                commands::runtime::install_deps(project.clone(), cli.options.format.into())
            }
            crate::cli::RuntimeCommand::CheckNode { yes: false, .. } => commands::failure_message(
                2,
                "running a project check requires explicit --yes; no files were changed."
                    .to_owned(),
                cli.options.format.into(),
            ),
            crate::cli::RuntimeCommand::CheckNode {
                project,
                action,
                yes: true,
            } => commands::runtime::check_node(project.clone(), *action, cli.options.format.into()),
        };
    }
    // Like the runtime commands, an explicit operator action: it reads no
    // config and opens no state store, and the release endpoint is the only
    // network it touches.
    if let Command::Update { check } = &command {
        refuse_workspace_on_subcommand(Some(&command), cli.options.workspace.as_deref())?;
        refuse_turn_file_on_subcommand(cli.options.turn_file.as_deref())?;
        refuse_permission_mode_on_subcommand(cli.options.permission_mode.as_deref())?;
        refuse_session_launch_flags_on_subcommand(&command, &cli.options)?;
        return crate::update::run_update(*check, cli.options.format.into());
    }
    // Package management is an explicit operator action like `update`: it reads
    // no config and opens no state store; git is the only thing it starts.
    if let Command::Package { command: package } = &command {
        refuse_workspace_on_subcommand(Some(&command), cli.options.workspace.as_deref())?;
        refuse_turn_file_on_subcommand(cli.options.turn_file.as_deref())?;
        refuse_permission_mode_on_subcommand(cli.options.permission_mode.as_deref())?;
        refuse_session_launch_flags_on_subcommand(&command, &cli.options)?;
        return commands::package::run(package.clone(), cli.options.format.into());
    }
    if let Command::Completions { shell } = command {
        let script = super::completions::script(shell);
        // A closed pipe is the reader's choice, not a failure to report; the
        // generator's own write was never checked either.
        let mut stdout = std::io::stdout().lock();
        let _ = std::io::Write::write_all(&mut stdout, &script);
        let _ = std::io::Write::flush(&mut stdout);
        return Ok(0);
    }
    // Setup runs the guided flow before any runtime load: it writes the
    // config it then loads, and refuses to prompt when there is no terminal.
    if let Command::Setup { route } = command {
        return crate::setup::flow::run(&cli, route);
    }
    #[cfg(feature = "databases")]
    // The MCP server also dispatches before the interrupted-setup
    // warning: its stderr belongs to the client's log stream and its stdout
    // must stay protocol-only, so `mcp serve` never emits the startup
    // warnings the interactive surfaces do. The session-launch guards still
    // apply — a stated intent is never silently ignored — but the setup
    // recovery offer is a one-line stderr note, not a surface contract.
    if let Command::Mcp {
        command: McpCommand::Serve { profile },
    } = &command
    {
        refuse_workspace_on_subcommand(Some(&command), cli.options.workspace.as_deref())?;
        refuse_turn_file_on_subcommand(cli.options.turn_file.as_deref())?;
        refuse_permission_mode_on_subcommand(cli.options.permission_mode.as_deref())?;
        refuse_session_launch_flags_on_subcommand(&command, &cli.options)?;
        return crate::mcp::serve(&cli.options, profile.clone());
    }
    // The editor protocol server shares the MCP server's contract: stdout is
    // protocol frames only and stderr belongs to the client's log, so it
    // dispatches before the startup warnings and under the same guards.
    if let Command::Acp = &command {
        refuse_workspace_on_subcommand(Some(&command), cli.options.workspace.as_deref())?;
        refuse_turn_file_on_subcommand(cli.options.turn_file.as_deref())?;
        refuse_permission_mode_on_subcommand(cli.options.permission_mode.as_deref())?;
        refuse_session_launch_flags_on_subcommand(&command, &cli.options)?;
        return Ok(crate::front::acp::serve_process(&cli.options));
    }
    // Signing in to or out of a remote MCP server is a small command with its
    // own stdout, so it dispatches beside `mcp serve` and shares its guards.
    if let Command::Mcp {
        command:
            auth @ (McpCommand::Login { .. }
            | McpCommand::Logout { .. }
            | McpCommand::List
            | McpCommand::Add(_)
            | McpCommand::Remove { .. }
            | McpCommand::Test { .. }),
    } = &command
    {
        refuse_workspace_on_subcommand(Some(&command), cli.options.workspace.as_deref())?;
        refuse_turn_file_on_subcommand(cli.options.turn_file.as_deref())?;
        refuse_permission_mode_on_subcommand(cli.options.permission_mode.as_deref())?;
        refuse_session_launch_flags_on_subcommand(&command, &cli.options)?;
        return crate::mcp::auth_command::run(&cli.options, auth);
    }
    warn_interrupted_setup();
    if let Command::Config {
        command: ConfigCommand::Init { project },
    } = &command
    {
        return commands::run_config_init(cli.options.format.into(), *project);
    }
    if let Command::Config {
        command: ConfigCommand::Key { command: key },
    } = &command
    {
        return commands::run_config_key(key.clone(), cli.options.format.into());
    }
    #[cfg(feature = "databases")]
    if let Command::Demo { reset } = command {
        return demo::run(&cli, reset);
    }
    // `--verbose` seeds the extraction-boundary trace before any turn runs.
    // The flag seeds the extraction-boundary trace; without this, passing it would
    // do nothing and say nothing — a small dishonesty in the one surface a user
    // reaches for when memory "didn't record".
    if cli.options.verbose {
        #[cfg(feature = "databases")]
        crate::agent::db::extraction_trace::enable();
        crate::local_metrics::set_enabled(true);
    }
    refuse_continue_on_run(&command, cli.options.continue_session)?;
    refuse_workspace_on_subcommand(Some(&command), cli.options.workspace.as_deref())?;
    refuse_turn_file_on_subcommand(cli.options.turn_file.as_deref())?;
    refuse_permission_mode_on_subcommand(cli.options.permission_mode.as_deref())?;
    refuse_session_launch_flags_on_subcommand(&command, &cli.options)?;
    // A fresh `saya run` is a job: it becomes the `saya start` it stands for,
    // with its budgets folded onto the job's own limits, before the runtime
    // loads them.
    let (command, options, from_run) = match commands::run::as_job::lower(command, &cli.options) {
        Ok(lowered) => lowered,
        Err(message) => return commands::failure_message(2, message, cli.options.format.into()),
    };
    let options = command_options(&options, &command);
    let runtime = config::runtime::load(&options, Path::new("."))?;
    let approval = config::runtime::approval_mode(&options)?;
    if from_run {
        if approval == saya_agent::ApprovalPolicy::Bypass {
            return commands::failure_message(
                2,
                commands::run::as_job::BYPASS_REFUSAL.to_owned(),
                cli.options.format.into(),
            );
        }
        eprintln!("{}", commands::run::as_job::NOTE);
    }
    let format = config::runtime::format_name(&options, &runtime.resolved);
    let can_prompt = !options.non_interactive && std::io::stdin().is_terminal();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(commands::run(
            command,
            &runtime,
            format,
            approval,
            can_prompt,
            options.include_profiles.clone(),
        ))
}
