// ----------------------------------------------- use a local model --------

fn local_runtimes() -> Vec<crate::local_models::Found> {
    use crate::local_models::{Found, LocalModel, Runtime, ToolSupport};
    vec![Found {
        runtime: Runtime::Ollama,
        base_url: "http://127.0.0.1:11434".to_owned(),
        models: vec![LocalModel {
            id: "qwen3:8b".to_owned(),
            tools: ToolSupport::Yes,
        }],
        truncated: false,
    }]
}

fn counting_discover(calls: &Arc<std::sync::atomic::AtomicUsize>) -> super::prompt_local::Discover {
    let seen = calls.clone();
    Arc::new(move || {
        seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        local_runtimes()
    })
}

fn flow_with_discover(
    dir: &Path,
    script: &str,
    discover: Option<super::prompt_local::Discover>,
) -> (i32, String) {
    let mut opts = options(dir);
    opts.discover = discover;
    let mut input = Cursor::new(script.to_string());
    let mut output = Vec::new();
    let code = run_with(&mut opts, &mut input, &mut output).unwrap();
    (code, String::from_utf8(output).unwrap())
}

#[test]
fn choosing_a_discovered_model_writes_the_config_typing_it_would() {
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let chosen = temp_dir("local-chosen");
    let (code, out) = flow_with_discover(
        &chosen,
        &provider_tail("y\n1\n"),
        Some(counting_discover(&calls)),
    );
    assert_eq!(code, 0, "{out}");
    let typed = temp_dir("local-typed");
    let script = provider_tail("1\nqwen3:8b\nhttp://127.0.0.1:11434\n");
    let (code, out) = flow_with_discover(&typed, &script, None);
    assert_eq!(code, 0, "{out}");
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(written_config(&chosen, ""), written_config(&typed, ""));
}

#[test]
fn declining_the_local_offer_probes_nothing_and_continues_as_before() {
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let dir = temp_dir("local-declined");
    let script = provider_tail("n\n1\nqwen3:8b\nhttp://127.0.0.1:11434\n");
    let (code, out) = flow_with_discover(&dir, &script, Some(counting_discover(&calls)));
    assert_eq!(code, 0, "{out}");
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert!(written_config(&dir, &out).contains("qwen3:8b"));
}
