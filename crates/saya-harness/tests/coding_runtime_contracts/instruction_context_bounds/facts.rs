use saya_harness::coding::context::{
    ArtifactReference, ChildBrief, ChildContextError, ChildDependency, MAX_CONTEXT_SOURCE_FACTS,
    OriginalProjectContext,
};
use saya_store::MemoryScope;
use saya_types::Sha256Digest;

use super::support::{TempTree, authority, choice, options};

#[test]
fn source_fact_aggregate_accepts_exact_bound_and_refuses_one_more() {
    let project = TempTree::new();
    let workspace = project.workspace();
    let preferences = vec![choice(MemoryScope::Everywhere, "explicit note"); 64];
    let context = OriginalProjectContext::capture(&workspace, None, preferences).unwrap();
    let digest = Sha256Digest::parse(&"d".repeat(64)).unwrap();
    let exact_dependencies = (0..8)
        .map(|index| ChildDependency {
            id: format!("dependency-{index}"),
            summary: String::new(),
        })
        .collect();
    let exact_artifacts = (0..8)
        .map(|index| ArtifactReference {
            id: format!("artifact-{index}"),
            sha256: digest.clone(),
        })
        .collect();
    context
        .project_child(
            authority("facts-exact"),
            ChildBrief {
                operator_request: None,
                task: "task".to_owned(),
                dependencies: exact_dependencies,
                artifacts: exact_artifacts,
            },
            options("model"),
        )
        .unwrap();
    assert_eq!(
        context.preference_count()
            + context.instruction_sources().len()
            + context.skipped_sources().len()
            + 8
            + 8,
        MAX_CONTEXT_SOURCE_FACTS
    );

    let too_many_artifacts = (0..9)
        .map(|index| ArtifactReference {
            id: format!("artifact-{index}"),
            sha256: digest.clone(),
        })
        .collect();
    let too_many_dependencies = (0..8)
        .map(|index| ChildDependency {
            id: format!("dependency-{index}"),
            summary: String::new(),
        })
        .collect();
    assert!(matches!(
        context.project_child(
            authority("facts-over"),
            ChildBrief {
                operator_request: None,
                task: "task".to_owned(),
                dependencies: too_many_dependencies,
                artifacts: too_many_artifacts,
            },
            options("model"),
        ),
        Err(ChildContextError::TooManySourceFacts)
    ));
}
