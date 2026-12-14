//! `_saya/setup/probe`: one consented, bounded request to the configured provider.

use serde_json::json;

use super::fixture::Rig;
use super::test_client::run;
use crate::commands::coding::parent_turn_provider::Reply;

pub(super) fn probe_rig(label: &str, script: Vec<Reply>) -> Rig {
    let rig = Rig::new(label, script);
    rig.write_config(
        "config.toml",
        "[ai]\nprovider = \"openai_compatible\"\nmodel = \"surface-model\"\n",
    );
    rig
}

#[tokio::test]
async fn probe_sends_one_request_to_the_configured_provider() {
    let rig = probe_rig("setup-probe", vec![Reply::Text("pong")]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.call("_saya/setup/probe", json!({})).await
    })
    .await;
    assert_eq!(answer["result"]["ok"], true, "{answer}");
    assert_eq!(answer["result"]["code"], "ok", "{answer}");
    assert_eq!(rig.provider.arrived(), 1, "exactly one request");
    let body = rig.provider.bodies().remove(0);
    assert!(body.contains("ping") && !body.contains("tools"), "{body}");
}

#[tokio::test]
async fn probe_with_nothing_configured_sends_nothing() {
    let rig = Rig::new("setup-probe-none", vec![Reply::Text("pong")]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.call("_saya/setup/probe", json!({})).await
    })
    .await;
    assert_eq!(answer["result"]["ok"], false, "{answer}");
    assert_eq!(answer["result"]["code"], "other", "{answer}");
    assert_eq!(rig.provider.arrived(), 0, "no request without a provider");
}

#[tokio::test]
async fn a_second_probe_while_one_runs_is_busy() {
    let rig = probe_rig("setup-probe-busy", vec![Reply::Text("pong")]);
    rig.provider.hold_first();
    let (_, second) = run(rig.settings("coding"), async |client| {
        let first = client.begin("_saya/setup/probe", json!({})).await;
        while rig.provider.arrived() == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let second = client.call("_saya/setup/probe", json!({})).await;
        rig.provider.release();
        client.finish(first).await;
        second
    })
    .await;
    assert_eq!(second["error"]["code"], -32001, "{second}");
}
