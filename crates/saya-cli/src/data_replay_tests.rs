use saya_agent::{AgentEvent, KnowledgeOutcome};

use super::{may_send, reads_data};

#[test]
fn recalled_database_knowledge_counts_as_reading_data() {
    let supplied = |contracts| AgentEvent::KnowledgeSupplied {
        outcome: KnowledgeOutcome::Ran {
            store_unavailable: false,
        },
        contracts,
        dropped_by_bounds: 0,
    };
    let one = saya_agent::SuppliedContractDto {
        profile: "local".into(),
        object: "main.public.users".into(),
        schema_state: "current".into(),
        claims: Vec::new(),
    };
    assert!(reads_data(&supplied(vec![one])));
    assert!(!reads_data(&supplied(Vec::new())));
}

#[test]
fn only_a_data_derived_turn_is_withheld() {
    assert!(!may_send(true, false));
    assert!(may_send(true, true));
    assert!(may_send(false, false));
}
