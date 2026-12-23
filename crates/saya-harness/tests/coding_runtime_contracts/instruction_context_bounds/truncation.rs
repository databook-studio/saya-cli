use saya_harness::coding::context::{
    ChildBrief, ChildDependency, MAX_CONTEXT_BYTES, OriginalProjectContext,
};
use saya_store::MemoryScope;

use super::support::{TempTree, authority, choice, options};

fn preferences(text: &str) -> Vec<saya_store::MemoryItem> {
    vec![choice(MemoryScope::Everywhere, text); 16]
}

/// The fixture's own task: large enough that the optional instruction,
/// preference and dependency context still overflows the aggregate cap (which
/// covers a child task at the `helpers` tool's 32 KiB cap).
fn task() -> String {
    "t".repeat(28_000)
}

fn admitted_bytes(request: &saya_agent::AgentRequest) -> usize {
    request.prompt.len()
        + request
            .context_blocks
            .iter()
            .map(|block| block.label.len() + block.body.len())
            .sum::<usize>()
}

#[tokio::test(flavor = "current_thread")]
async fn optional_context_fills_exact_aggregate_cap_and_marks_truncation() {
    let project = TempTree::new();
    project.write("AGENTS.md", &vec![b'p'; 8 * 1024]);
    let personal = TempTree::new();
    personal.write("instructions.md", &vec![b'u'; 8 * 1024]);
    let preferences = preferences(&"v".repeat(1024));
    let context =
        OriginalProjectContext::capture(&project.workspace(), Some(personal.path()), preferences)
            .unwrap();
    assert!(!context.instruction_sources()[0].source_truncated);

    let spec = context
        .project_child(
            authority("context-cap"),
            ChildBrief {
                operator_request: None,
                task: task(),
                dependencies: vec![ChildDependency {
                    id: "required-dependency".to_owned(),
                    summary: "optional dependency summary".to_owned(),
                }],
                artifacts: Vec::new(),
            },
            options("model"),
        )
        .unwrap();
    assert_eq!(admitted_bytes(spec.request()), MAX_CONTEXT_BYTES);
    assert!(
        spec.request()
            .context_blocks
            .iter()
            .any(|block| block.truncated)
    );
    assert!(spec.request().context_blocks.iter().any(|block| {
        block.label == "untrusted-dependency-identities"
            && block.body.contains("required-dependency")
    }));
    assert!(
        spec.request()
            .context_blocks
            .iter()
            .any(|block| { block.label == "untrusted-dependency-summaries" && block.truncated })
    );
}

#[tokio::test(flavor = "current_thread")]
async fn optional_context_truncation_preserves_utf8() {
    let project = TempTree::new();
    let unicode = "é".repeat(4 * 1024);
    project.write("AGENTS.md", unicode.as_bytes());
    let personal = TempTree::new();
    personal.write("instructions.md", unicode.as_bytes());
    let preferences = preferences(&"p".repeat(1024));
    let context =
        OriginalProjectContext::capture(&project.workspace(), Some(personal.path()), preferences)
            .unwrap();

    let spec = context
        .project_child(
            authority("unicode-cap"),
            ChildBrief {
                operator_request: None,
                task: task(),
                dependencies: Vec::new(),
                artifacts: Vec::new(),
            },
            options("model"),
        )
        .unwrap();
    assert!(admitted_bytes(spec.request()) <= MAX_CONTEXT_BYTES);
    assert!(
        spec.request()
            .context_blocks
            .iter()
            .any(|block| block.truncated)
    );
    assert!(
        spec.request()
            .context_blocks
            .iter()
            .all(|block| std::str::from_utf8(block.body.as_bytes()).is_ok())
    );
}
