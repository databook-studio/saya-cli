//! Several chats of one `saya acp` process over one folder: each may write it,
//! closing one never takes it from the others, another process still keeps it,
//! and the editor is told which of these a chat is.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::shared_folder_fixture::*;
use super::test_client::run;

const WRITABLE: &str = "writable";

fn access(opened: &Value) -> &Value {
    &opened["_meta"]["saya"]["workspace"]
}

#[tokio::test]
async fn a_second_chat_in_the_same_folder_may_write_while_the_first_is_open() {
    let rig = Rig::new("shared-two", vec![]);
    run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let first = new_chat(client, &rig).await;
        assert!(writes_files(
            &offered_to(client, &rig, &id_of(&first)).await
        ));
        let second = new_chat(client, &rig).await;
        assert_eq!(access(&second), &json!({"access": WRITABLE}), "{second}");
        let tools = offered_to(client, &rig, &id_of(&second)).await;
        assert!(writes_files(&tools), "{tools:?}");
    })
    .await;
}

#[tokio::test]
async fn a_new_chat_after_closing_the_first_may_write() {
    let rig = Rig::new("shared-after-close", vec![]);
    run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let first = id_of(&new_chat(client, &rig).await);
        offered_to(client, &rig, &first).await;
        close(client, &first).await;
        assert!(!held(&rig), "a closed chat still holds the folder");
        let second = new_chat(client, &rig).await;
        assert_eq!(access(&second), &json!({"access": WRITABLE}), "{second}");
        let tools = offered_to(client, &rig, &id_of(&second)).await;
        assert!(writes_files(&tools), "{tools:?}");
    })
    .await;
}

#[tokio::test]
async fn closing_the_first_leaves_the_second_writable_and_holding_the_folder() {
    let rig = Rig::new("shared-handover", vec![]);
    run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let first = id_of(&new_chat(client, &rig).await);
        offered_to(client, &rig, &first).await;
        let second = id_of(&new_chat(client, &rig).await);
        close(client, &first).await;
        assert!(held(&rig), "the open chat gave the folder up");
        let tools = offered_to(client, &rig, &second).await;
        assert!(writes_files(&tools), "{tools:?}");
        close(client, &second).await;
        assert!(!held(&rig), "the last chat still holds the folder");
    })
    .await;
}

#[tokio::test]
async fn three_chats_closed_in_any_order_keep_the_folder_until_the_last() {
    for order in [[0, 1, 2], [1, 0, 2], [2, 0, 1], [2, 1, 0]] {
        let rig = Rig::new("shared-three", vec![]);
        run(rig.settings("coding"), async |client| {
            client.initialize().await;
            let mut ids = Vec::new();
            for _ in 0..3 {
                ids.push(id_of(&new_chat(client, &rig).await));
            }
            for (closed, index) in order.iter().enumerate() {
                assert!(held(&rig), "{order:?} after {closed} closes");
                close(client, &ids[*index]).await;
                if closed < 2 {
                    assert!(held(&rig), "{order:?} after closing {index}");
                    let next = new_chat(client, &rig).await;
                    assert_eq!(access(&next)["access"], WRITABLE, "{order:?} {next}");
                    close(client, &id_of(&next)).await;
                }
            }
            assert!(!held(&rig), "{order:?}: every chat is closed");
        })
        .await;
    }
}

#[tokio::test]
async fn a_folder_another_process_holds_stays_read_only_and_says_why() {
    let rig = Rig::new("shared-elsewhere", vec![]);
    let elsewhere = lock_file(&rig);
    elsewhere
        .try_lock()
        .expect("the other process takes the folder");
    run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let opened = new_chat(client, &rig).await;
        assert_eq!(
            access(&opened),
            &json!({
                "access": "read-only",
                "reason": "another SAYA process is working in this folder",
            }),
            "{opened}"
        );
        let tools = offered_to(client, &rig, &id_of(&opened)).await;
        assert!(
            !tools
                .iter()
                .any(|t| t == "write" || t == "edit" || t == "shell"),
            "{tools:?}"
        );
    })
    .await;
}

#[tokio::test]
async fn a_folder_that_can_be_no_workspace_is_stated_as_none() {
    let rig = Rig::new("shared-none", vec![]);
    run(rig.settings("coding"), async |client| {
        client.initialize().await;
        // The rig root holds the job records, so no run can root a job there.
        let opened = client
            .call("session/new", json!({"cwd": rig.root, "mcpServers": []}))
            .await["result"]
            .clone();
        assert_eq!(access(&opened)["access"], "none", "{opened}");
        let reason = access(&opened)["reason"].as_str().expect("a reason");
        assert!(!reason.contains(rig.root.to_str().unwrap()), "{reason}");
    })
    .await;
}

#[tokio::test]
async fn loading_and_forking_state_the_access_too() {
    let rig = Rig::new("shared-load", vec![]);
    run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let first = id_of(&new_chat(client, &rig).await);
        offered_to(client, &rig, &first).await;
        let second = id_of(&new_chat(client, &rig).await);
        offered_to(client, &rig, &second).await;
        close(client, &first).await;
        let loaded = client
            .call(
                "session/load",
                json!({"sessionId": first, "cwd": rig.folder, "mcpServers": []}),
            )
            .await;
        assert_eq!(access(&loaded["result"])["access"], WRITABLE, "{loaded}");
        assert!(writes_files(&offered_to(client, &rig, &first).await));
        let forked = client
            .call("_saya/forkSession", json!({"sessionId": second}))
            .await;
        assert_eq!(access(&forked["result"])["access"], WRITABLE, "{forked}");
    })
    .await;
}

#[tokio::test]
async fn a_change_of_access_is_sent_as_a_session_update() {
    let rig = Rig::new("shared-change", vec![]);
    let elsewhere = lock_file(&rig);
    elsewhere
        .try_lock()
        .expect("the other process takes the folder");
    run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let id = id_of(&new_chat(client, &rig).await);
        elsewhere
            .unlock()
            .expect("the other process gives the folder up");
        // A changed model before the first turn opens the run again, which
        // reads the folder again.
        let set = client
            .call(
                "session/set_config_option",
                json!({"sessionId": id, "configId": "model", "value": "glm-5.3"}),
            )
            .await;
        assert!(set["result"].is_object(), "{set}");
        // The next request's answer follows every update the change sent.
        client
            .call("_saya/sessionDetails", json!({"sessionId": id}))
            .await;
        let stated: Vec<&Value> = client
            .notes
            .iter()
            .map(|note| &note["params"]["update"])
            .filter(|update| !update["_meta"]["saya"]["workspace"].is_null())
            .collect();
        assert_eq!(stated.len(), 1, "{:?}", client.notes);
        assert_eq!(stated[0]["sessionUpdate"], "session_info_update");
        assert_eq!(
            stated[0]["_meta"]["saya"]["workspace"],
            json!({"access": WRITABLE})
        );
    })
    .await;
}
