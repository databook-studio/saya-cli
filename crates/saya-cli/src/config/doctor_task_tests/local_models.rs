// --- ai: `--discover-local` lists local runtimes, only when asked ---

mod local {
    use std::cell::Cell;
    use std::collections::BTreeMap;
    use std::path::Path;

    use super::{CheckStatus, DoctorTask, readiness, runtime_from};
    use crate::config::doctor_task::{add_local_checks, local_checks};
    use crate::local_models::{DATA_SHARING_NOTE, Found, LocalModel, Runtime, ToolSupport};

    fn found(runtime: Runtime, base_url: &str, models: &[(&str, ToolSupport)]) -> Found {
        Found {
            runtime,
            base_url: base_url.to_owned(),
            models: models
                .iter()
                .map(|(id, tools)| LocalModel {
                    id: (*id).to_owned(),
                    tools: *tools,
                })
                .collect(),
            truncated: false,
        }
    }

    #[test]
    fn nothing_found_is_an_informational_line() {
        let checks = local_checks(&[]);
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].status, CheckStatus::Ok);
        assert!(checks[0].detail.contains("no local model runtime answered"));
    }

    #[test]
    fn a_found_ollama_lists_its_models_and_warns_only_about_tools() {
        let checks = local_checks(&[found(
            Runtime::Ollama,
            "http://127.0.0.1:11434",
            &[("qwen3:8b", ToolSupport::Yes), ("gemma:2b", ToolSupport::No)],
        )]);
        assert!(checks[0].detail.contains("Ollama at http://127.0.0.1:11434"));
        assert!(checks[0].detail.contains("qwen3:8b, gemma:2b"));
        assert!(checks.iter().all(|c| c.name != "local_data_sharing"));
        let tools: Vec<_> = checks.iter().filter(|c| c.name == "local_tools").collect();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].status, CheckStatus::Warn);
        assert!(tools[0].detail.contains("gemma:2b"));
    }

    #[test]
    fn an_openai_compatible_runtime_states_the_data_rule_and_confirms_no_tools() {
        let checks = local_checks(&[found(
            Runtime::LlamaCpp,
            "http://127.0.0.1:8080/v1",
            &[("gguf", ToolSupport::Unknown)],
        )]);
        let sharing = checks.iter().find(|c| c.name == "local_data_sharing").expect("a data note");
        assert!(sharing.detail.contains(DATA_SHARING_NOTE));
        let tools = checks.iter().find(|c| c.name == "local_tools").expect("a tools note");
        assert_eq!(tools.status, CheckStatus::Ok);
        assert!(tools.detail.contains("tool calls not confirmed"));
    }

    #[cfg(feature = "databases")]
    #[test]
    fn discovery_runs_only_with_the_flag_and_a_model_task() {
        let ai = runtime_from("[ai]\nprovider = \"ollama\"\nmodel = \"m\"\n", "", BTreeMap::new());
        let calls = Cell::new(0);
        let probe = || {
            calls.set(calls.get() + 1);
            vec![found(Runtime::Ollama, "http://127.0.0.1:11434", &[("m", ToolSupport::Yes)])]
        };
        let mut report = readiness(&ai, DoctorTask::Ai, Path::new("/"));
        let before = report.checks.len();
        add_local_checks(&mut report, DoctorTask::Ai, false, probe);
        assert_eq!((calls.get(), report.checks.len()), (0, before), "no flag, no probe");
        add_local_checks(&mut report, DoctorTask::Query, true, probe);
        assert_eq!(calls.get(), 0, "the query task has no model");
        add_local_checks(&mut report, DoctorTask::Ai, true, probe);
        assert_eq!(calls.get(), 1);
        assert!(report.checks.len() > before);
        assert!(report.ready, "discovery never changes readiness");
    }
}
