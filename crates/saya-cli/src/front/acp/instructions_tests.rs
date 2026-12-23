//! `_saya/instructions/get` and `set`: the personal instructions file only.

use std::fs;

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};

async fn set(client: &mut Client, text: &str, digest: &Value) -> Value {
    let params = json!({"text": text, "expectedDigest": digest});
    client.call("_saya/instructions/set", params).await
}

async fn get(client: &mut Client) -> Value {
    client.call("_saya/instructions/get", json!({})).await["result"].clone()
}

#[tokio::test]
async fn the_file_is_read_written_privately_and_removed_when_emptied() {
    let rig = Rig::new("instructions", vec![]);
    let file = rig.root.join("config/instructions.md");
    run(rig.settings("coding"), async |client| {
        let init = client.initialize().await;
        assert_eq!(
            init["result"]["agentCapabilities"]["_meta"]["saya"]["instructions"]["maxBytes"], 16384,
            "{init}"
        );
        let absent = get(client).await;
        assert_eq!(absent["text"], "", "{absent}");
        assert_eq!(absent["enabled"], true, "{absent}");
        assert_eq!(absent["maxBytes"], 16384, "{absent}");
        assert!(
            absent["file"]
                .as_str()
                .unwrap()
                .ends_with("instructions.md")
        );

        let written = set(client, "Prefer tabs.\n", &absent["digest"]).await;
        assert!(written["result"]["digest"].is_string(), "{written}");
        assert_eq!(fs::read_to_string(&file).unwrap(), "Prefer tabs.\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        assert_eq!(get(client).await["digest"], written["result"]["digest"]);

        let removed = set(client, "", &written["result"]["digest"]).await;
        assert!(removed["result"].is_object(), "{removed}");
        assert!(!file.exists());
    })
    .await;
    assert!(!rig.folder.join("AGENTS.md").exists());
}

#[tokio::test]
async fn a_stale_digest_a_secret_and_an_oversize_text_are_refused() {
    let rig = Rig::new("instructions-refused", vec![]);
    let file = rig.root.join("config/instructions.md");
    fs::write(&file, "kept\n").unwrap();
    run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let current = get(client).await["digest"].clone();
        let long = "a".repeat(16385);
        for (text, digest) in [
            ("changed", &json!("0000")),
            ("api_key=sk-test-0123456789", &current),
            (long.as_str(), &current),
        ] {
            let refused = set(client, text, digest).await;
            assert_eq!(refused["error"]["code"], -32602, "{refused}");
        }
    })
    .await;
    assert_eq!(fs::read_to_string(&file).unwrap(), "kept\n");
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlinked_file_is_neither_read_nor_replaced() {
    let rig = Rig::new("instructions-link", vec![]);
    let target = rig.root.join("elsewhere.md");
    fs::write(&target, "ELSEWHERE").unwrap();
    std::os::unix::fs::symlink(&target, rig.root.join("config/instructions.md")).unwrap();
    run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let read = client.call("_saya/instructions/get", json!({})).await;
        assert_eq!(read["error"]["code"], -32602, "{read}");
        let written = set(client, "mine", &json!("any")).await;
        assert_eq!(written["error"]["code"], -32602, "{written}");
    })
    .await;
    assert_eq!(fs::read_to_string(&target).unwrap(), "ELSEWHERE");
}
