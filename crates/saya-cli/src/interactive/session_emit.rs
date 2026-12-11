use crate::interactive::session::{
    commands::SessionAction, lifecycle::resume::block_on, state::SessionState,
};
use crate::render::{RenderFormat, TerminalEvent, render_event};
use saya_store::{
    FsSessionStore, MAX_SESSION_HISTORY_PAGE_SIZE, SessionHistoryQuery, SessionStore,
};

pub(crate) fn emit_action(
    action: SessionAction,
    format: RenderFormat,
    state: &mut SessionState,
    store: &FsSessionStore,
) -> Result<(), Box<dyn std::error::Error>> {
    match action {
        SessionAction::Message(message) => {
            if message != "Conversation context cleared." {
                state.record("system", &message);
            }
            emit(TerminalEvent::Result { message }, format);
        }
        // Doctor is intercepted in the session loop (it needs `runtime`) and
        // never reaches here; the arm keeps the match exhaustive.
        SessionAction::Doctor => {}
        // The database commands are intercepted in the session loop (the
        // shared dispatchers, plus the `/investigation` headless
        // save-without-SQL refusal); the arm keeps the match exhaustive.
        #[cfg(feature = "databases")]
        SessionAction::Schema(_)
        | SessionAction::Sql(_)
        | SessionAction::Contracts(_)
        | SessionAction::Investigation(_) => {}
        SessionAction::Coding(_)
        | SessionAction::Compact
        | SessionAction::Agent(_)
        | SessionAction::Resume(_)
        // The `/run` family is intercepted in the session loop (it needs the
        // runtime, and the nested run's output never passes through this
        // seam); the arms keep the match exhaustive. `/allow` and
        // `/permissions` are intercepted too — they seed and read the
        // session's grant store, which lives in the runtime. `/context` is
        // intercepted as well: the view needs the runtime's settings and the
        // session's workspace root. `/sessions list` and
        // `/sessions delete <id>` are intercepted too — the shared
        // saved-session operations run in the loop, which owns the store and
        // the sessions root. `/preferences`
        // is intercepted likewise: the shared operations run in the loop,
        // scoped to the session's bound worktree root. `/rotate` is
        // intercepted too: the rotation runs in the loop through the shared
        // runner, which owns the store and the runtime. `/recovery` is
        // intercepted likewise: the shared `run_recovery` runs in the loop,
        // over the session's own recovery handle. `/mode` is intercepted
        // too: the switch needs the session's policy, the journal and the
        // launch's gate.
        | SessionAction::Mode(_)
        | SessionAction::Allow(_)
        | SessionAction::Permissions(_)
        | SessionAction::Context
        | SessionAction::SessionsList
        | SessionAction::SessionsDelete(_)
        | SessionAction::SessionsExport(_)
        | SessionAction::Preferences(_)
        | SessionAction::Recovery(_)
        | SessionAction::Run(_)
        | SessionAction::RunCancel(_)
        | SessionAction::Runs(_)
        | SessionAction::Rotate(_)
        // `/setup` is intercepted in the session loop: the headless refusal
        // is emitted there as an Error action naming the shell command, and
        // the TUI routes the action to its own handoff. The arm keeps the
        // match exhaustive.
        | SessionAction::Setup
        // `/reload` is intercepted in the session loop: it re-reads the
        // configuration with the launch options and swaps the loop's
        // runtime handle only on success; the arm keeps the match
        // exhaustive.
        | SessionAction::Reload
        // `/work`, `/bg` and `/stop` are intercepted in the session loop: the
        // running work belongs to the run the loop owns, and the one
        // `RunWork` operation answers them.
        | SessionAction::Work
        | SessionAction::Bg(_)
        | SessionAction::Stop(_)
        // `/status` is intercepted in the session loop: it reads the runtime's
        // settings, the instruction sources and the stored record's size. The
        // arm keeps the match exhaustive. `/usage` is intercepted there too:
        // the context share needs the runtime's model window, and `--limit`
        // moves the session's ceiling.
        | SessionAction::Status
        | SessionAction::Usage(_)
        | SessionAction::Exit => {}
        SessionAction::Cancelled => emit(
            TerminalEvent::Diagnostic {
                message: "Request cancelled.".into(),
            },
            format,
        ),
        SessionAction::NotImplemented(feature) => {
            emit(TerminalEvent::NotImplemented { feature }, format)
        }
        #[cfg(feature = "databases")]
        SessionAction::Export(_) => emit(
            TerminalEvent::Error {
                message: "export is only available in the interactive TUI".into(),
            },
            format,
        ),
        #[cfg(feature = "databases")]
        SessionAction::Chart(_) => emit(
            TerminalEvent::Error {
                message: "chart is only available in the interactive TUI".into(),
            },
            format,
        ),
        #[cfg(feature = "databases")]
        SessionAction::Explain(_) => emit(
            TerminalEvent::Error {
                message: "explain is only available in the interactive TUI".into(),
            },
            format,
        ),
        SessionAction::Error(message) => emit(TerminalEvent::Error { message }, format),
        SessionAction::History(via_alias) => history(format, state, store, via_alias)?,
    }
    Ok(())
}

fn history(
    format: RenderFormat,
    state: &mut SessionState,
    store: &FsSessionStore,
    via_alias: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let page = block_on(
        store.history(
            SessionHistoryQuery::first_page(MAX_SESSION_HISTORY_PAGE_SIZE)
                .expect("history page bound is valid"),
        ),
    )?;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_millis())
        .unwrap_or(0);
    let message = if page.entries.is_empty() {
        "No saved sessions.".into()
    } else {
        let more = page.next_cursor.is_some();
        let mut message = page
            .entries
            .into_iter()
            .map(|entry| {
                let age = super::tui::replay::relative_time(
                    now_ms.saturating_sub(entry.modified_unix_ms),
                );
                format!("{}\t{}", entry.id, age)
            })
            .collect::<Vec<_>>()
            .join("\n");
        if more {
            message.push_str("\n(more saved sessions available)");
        }
        message
    };
    let message = if via_alias {
        crate::chat::ops_status::with_note(state, crate::chat::ops_status::Note::History, message)
    } else {
        message
    };
    emit(
        TerminalEvent::Result {
            message: message.clone(),
        },
        format,
    );
    state.record("system", message);
    Ok(())
}

fn emit(event: TerminalEvent, format: RenderFormat) {
    let rendered = render_event(&event, format);
    print!("{}", rendered.stdout);
    eprint!("{}", rendered.stderr);
}
