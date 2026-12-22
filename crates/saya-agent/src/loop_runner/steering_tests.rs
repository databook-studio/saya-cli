use super::*;

fn waiting(mailbox: &mut AgentMailbox) -> Vec<String> {
    let mut texts = Vec::new();
    while let Ok(text) = mailbox.receiver.try_recv() {
        texts.push(text);
    }
    texts
}

#[test]
fn a_message_from_a_sender_arrives_framed_with_its_name() {
    let (steering, mut mailbox) = agent_mailbox();
    steering.send_from("lead", "use the v2 schema").unwrap();
    steering
        .send_from("helper-2", "done with the tests")
        .unwrap();
    assert_eq!(
        waiting(&mut mailbox),
        [
            "From lead: use the v2 schema",
            "From helper-2: done with the tests"
        ]
    );
}

#[test]
fn the_text_is_bounded_and_the_frame_is_not_counted() {
    let (steering, mut mailbox) = agent_mailbox();
    let whole = "x".repeat(MAX_STEERING_MESSAGE_BYTES);
    steering.send_from("helper-2", &whole).unwrap();
    assert_eq!(
        steering.send_from("helper-2", &format!("{whole}x")),
        Err(SteeringError::TooLarge)
    );
    assert_eq!(waiting(&mut mailbox).len(), 1);
}

#[test]
fn a_full_or_ended_mailbox_refuses_a_framed_message_as_it_refuses_any() {
    let (steering, mailbox) = agent_mailbox();
    for _ in 0..MAX_STEERING_MESSAGES {
        steering.send_from("lead", "queued").unwrap();
    }
    assert_eq!(steering.send_from("lead", "more"), Err(SteeringError::Full));
    drop(mailbox);
    assert_eq!(
        steering.send_from("lead", "late"),
        Err(SteeringError::Closed)
    );
}
