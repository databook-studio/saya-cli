//! Turning sign-in on and off for a saved server, and removing one that was
//! signed in to.

use super::*;
use crate::front::acp::setup_tests::config;

const PLAN: &str = "_saya/setup/plan";
const APPLY: &str = "_saya/setup/apply";

async fn change(client: &mut Client, entry: Value) -> (Value, Value) {
    let plan = client.call(PLAN, json!({"mcp": [entry]})).await;
    let id = plan["result"]["planId"].clone();
    let applied = client.call(APPLY, json!({"planId": id})).await;
    (plan["result"].clone(), applied["result"].clone())
}

#[tokio::test]
async fn sign_in_is_turned_on_kept_and_turned_off() {
    let desk = Desk::new("saved-switch", FakeAuth::new(), Browser::Approve);
    let url = desk.server.url("/mcp");
    desk.rig.write_config("config.toml", "");
    run(desk.settings(), async |client: &mut Client| {
        let web = |more: Value| {
            let mut entry = json!({"name": "a", "url": url});
            for (key, value) in more.as_object().unwrap() {
                entry[key] = value.clone();
            }
            entry
        };
        let (plan, _) = change(client, web(json!({}))).await;
        assert_eq!(plan["mcp"][0]["signIn"], false, "{plan}");
        assert_eq!(row(client, "a").await["signInState"], "not-used");

        let (plan, _) = change(client, web(json!({"signIn": true}))).await;
        assert_eq!(plan["mcp"][0]["signIn"], true, "{plan}");
        assert!(config(&desk.rig).contains("auth = \"oauth\""));
        assert_eq!(row(client, "a").await["signInState"], "needed");

        // Not mentioned: kept, and an Authorization header still cannot join it.
        let team = json!({"X-Team": {"keyring": "mcp.a.team"}});
        change(client, web(json!({"headers": team}))).await;
        assert!(config(&desk.rig).contains("auth = \"oauth\""));
        let beside = json!({"authorization": {"keyring": "mcp.a.auth"}});
        let refused = client
            .call(PLAN, json!({"mcp": [web(json!({"headers": beside}))]}))
            .await;
        let said = refused["error"]["message"].as_str().unwrap_or_default();
        assert!(said.contains("Authorization header"), "{refused}");

        change(client, web(json!({"signIn": false}))).await;
        assert!(!config(&desk.rig).contains("auth"));

        for wrong in [
            web(json!({"signIn": "yes"})),
            json!({"name": "a", "command": "x", "signIn": true}),
            json!({"name": "a", "remove": true, "signIn": true}),
        ] {
            let refused = client.call(PLAN, json!({"mcp": [wrong]})).await;
            assert_eq!(refused["error"]["code"], -32602, "{refused}");
        }
    })
    .await;
}

#[tokio::test]
async fn a_server_that_is_removed_or_moved_takes_its_sign_in_with_it() {
    let desk = Desk::new("saved-remove", FakeAuth::new(), Browser::Approve);
    let elsewhere = json!({"name": "fake", "url": "https://other.example.test/mcp"});
    let off = json!({"name": "fake", "url": desk.server.url("/mcp"), "signIn": false});
    for entry in [json!({"name": "fake", "remove": true}), elsewhere, off] {
        desk.rig
            .write_config("config.toml", &super::entry("fake", &desk.server));
        run(desk.settings(), async |client: &mut Client| {
            let params = found(client, "fake").await;
            let done = client.call(SIGN_IN, params).await;
            assert_eq!(done["result"]["ok"], true, "{done}");
            // A change that leaves it where it is leaves its sign-in alone.
            let same = json!({"name": "fake", "url": desk.server.url("/mcp"),
                "headers": {"X-Team": {"keyring": "mcp.fake.team"}}});
            let (_, applied) = change(client, same).await;
            assert!(applied.get("signInsForgotten").is_none(), "{applied}");
            assert!(desk.stored("fake"));

            let (_, applied) = change(client, entry.clone()).await;
            assert_eq!(applied["signInsForgotten"], json!(["fake"]), "{applied}");
            assert!(!desk.stored("fake"), "{entry}");
        })
        .await;
    }
}

#[tokio::test]
async fn removing_a_server_ends_a_sign_in_under_way() {
    let desk = Desk::new("saved-under-way", FakeAuth::new(), Browser::Nothing);
    run(desk.settings(), async |client: &mut Client| {
        let params = found(client, "fake").await;
        let pending = client.begin(SIGN_IN, params).await;
        let (port, state) = desk.waiting().await;
        change(client, json!({"name": "fake", "remove": true})).await;
        assert_eq!(
            client.finish(pending).await["result"]["reason"],
            "cancelled"
        );
        assert_eq!(answer(port, &state).await, "");
    })
    .await;
    assert!(!desk.stored("fake"));
}

#[tokio::test]
async fn a_server_that_another_process_removes_or_changes_gets_no_tokens() {
    let elsewhere = "[mcp_servers.fake]\nurl = \"https://other.example.test/mcp\"\n\
                     auth = \"oauth\"\n";
    let unreadable = "[mcp_servers.fake\n";
    for (at, file) in ["", elsewhere, unreadable].into_iter().enumerate() {
        let label = format!("saved-other-process-{at}");
        let desk = Desk::new(&label, FakeAuth::new(), Browser::Nothing);
        run(desk.settings(), async |client: &mut Client| {
            let params = found(client, "fake").await;
            let pending = client.begin(SIGN_IN, params).await;
            let (port, state) = desk.waiting().await;
            desk.rig.write_config("config.toml", file);
            answer(port, &state).await;
            let done = client.finish(pending).await;
            assert_eq!(done["result"]["reason"], "failed", "{file}: {done}");
            let said = done["result"]["error"].as_str().unwrap();
            assert!(said.contains("removed or changed"), "{said}");
        })
        .await;
        assert!(!desk.stored("fake"), "{file}");
    }
}
