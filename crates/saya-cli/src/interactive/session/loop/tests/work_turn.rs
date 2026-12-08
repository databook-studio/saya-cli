#[cfg(test)]
mod work_turn_tests {
    //! `/work`, `/bg` and `/stop` on the line surface, before any run is open:
    //! the same words the shared operation says, through the same seam as every
    //! other command. With no run there is nothing to list, start or stop, and
    //! each answer says so rather than doing nothing.
    use super::*;
    use saya_agent::ApprovalPolicy;
    use std::path::PathBuf;

    fn said(line: &str) -> (TurnOutcome, String) {
        // One tree per call: the clock's tick is too coarse to tell two
        // parallel tests apart.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "saya-work-turn-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("the work-turn root");
        let runtime = super::setup_turn_tests::handoff_runtime();
        let store = FsSessionStore::new(root.join("session-store"));
        let state_db = SqliteStateStore::new(PathBuf::new());
        let state = &mut SessionState::new("work-turn", None, "test-model");
        let session = &mut SessionRuntime::acquire(
            &runtime,
            Some(&root),
            true,
            None,
            "work-turn",
            ApprovalPolicy::Ask,
            &root.join("session-dirs"),
        )
        .expect("the work-turn session acquires");
        let mut ctx = TurnContext {
            state: &mut *state,
            runtime: Arc::new(runtime),
            store: &store,
            state_db: &state_db,
            format: RenderFormat::Text,
            terminal: false,
            session: &mut *session,
            trusted_echo: None,
            last_turn: None,
            save_refused: false,
            launch_options: GlobalOptions::default(),
            chat: None,
            prepared: None,
        };
        let outcome = handle_line_verbatim(line, &mut ctx).expect("the turn runs");
        let words = ctx
            .state
            .messages
            .iter()
            .rev()
            .find(|message| message.role == "system")
            .map(|message| message.content.clone())
            .unwrap_or_default();
        (outcome, words)
    }

    #[test]
    fn work_with_no_run_says_nothing_runs() {
        let (outcome, words) = said("/work");
        assert!(matches!(outcome, TurnOutcome::Completed), "{outcome:?}");
        assert_eq!(words, crate::chat::ops_work::NOTHING_RUNNING);
    }

    #[test]
    fn bg_and_stop_with_no_run_are_refused_in_words() {
        let (outcome, _) = said("/bg map the auth module");
        assert!(matches!(outcome, TurnOutcome::Errored), "{outcome:?}");
        let (outcome, _) = said("/stop all");
        assert!(matches!(outcome, TurnOutcome::Errored), "{outcome:?}");
    }
}
