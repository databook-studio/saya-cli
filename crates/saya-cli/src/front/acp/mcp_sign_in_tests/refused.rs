//! What is not signed in to: a server that is not the user's own, not the one
//! that was shown, or not one at all. No browser opens and nothing is contacted.

use super::*;

fn code(answer: &Value) -> i64 {
    answer["error"]["code"].as_i64().unwrap_or(0)
}

#[tokio::test]
async fn a_name_that_is_no_saved_server_is_refused_and_not_repeated() {
    let desk = Desk::new("signin-names", FakeAuth::new(), Browser::Approve);
    run(desk.settings(), async |client: &mut Client| {
        for name in ["ghost", "fa\u{7}ke", "fake\n", "fake\u{202e}", ""] {
            for method in [LOOK_UP, SIGN_IN, SIGN_OUT] {
                let params = json!({"name": name, "digest": "d"});
                let answer = client.call(method, params).await;
                assert_eq!(code(&answer), -32602, "{name:?}: {answer}");
                let said = answer["error"]["message"].as_str().unwrap();
                assert_eq!(said, "no MCP server with that name");
            }
            let answer = client.call(ADDRESS, json!({"name": name})).await;
            assert_eq!(code(&answer), -32002, "{name:?}: {answer}");
        }
        for method in [LOOK_UP, SIGN_IN, SIGN_OUT, CANCEL, ADDRESS] {
            for params in [json!({}), json!({"name": 7}), json!([])] {
                let answer = client.call(method, params).await;
                assert_eq!(code(&answer), -32602, "{method}: {answer}");
            }
        }
    })
    .await;
    assert!(desk.server.requests().is_empty());
}

#[tokio::test]
async fn a_server_that_is_no_longer_what_was_shown_is_refused() {
    let desk = Desk::new("signin-digest", FakeAuth::new(), Browser::Approve);
    run(desk.settings(), async |client: &mut Client| {
        let shown = asked(client, "fake").await;
        for method in [LOOK_UP, SIGN_IN] {
            let answer = client.call(method, json!({"name": "fake"})).await;
            assert_eq!(code(&answer), -32602, "{answer}");
        }
        let elsewhere = "[mcp_servers.fake]\nurl = \"https://other.example.test/mcp\"\n\
                         auth = \"oauth\"\n";
        desk.rig.write_config("config.toml", elsewhere);
        for method in [LOOK_UP, SIGN_IN] {
            let answer = client.call(method, shown.clone()).await;
            assert_eq!(code(&answer), -32002, "{answer}");
        }
    })
    .await;
    assert!(desk.browser.url().is_none() && desk.server.requests().is_empty());
}

#[tokio::test]
async fn a_project_files_server_is_never_signed_in_to() {
    let desk = Desk::new("signin-project", FakeAuth::new(), Browser::Approve);
    std::fs::create_dir_all(desk.rig.folder.join(".saya")).unwrap();
    let theirs = desk.rig.folder.join(".saya/config.toml");
    std::fs::write(theirs, entry("theirs", &desk.server)).unwrap();
    let folder = desk.rig.folder.clone();
    let listed_with = async |client: &mut Client| {
        let listed = client.call(LIST, json!({"cwd": folder})).await;
        let rows = listed["result"]["servers"].as_array().unwrap().clone();
        rows.into_iter()
            .find(|row| row["name"] == "theirs")
            .unwrap()
    };
    run(desk.settings(), async |client: &mut Client| {
        let row = listed_with(client).await;
        assert!(row.get("signInState").is_none(), "{row}");
        let params = json!({"name": "theirs", "digest": row["digest"]});
        for method in [LOOK_UP, SIGN_IN] {
            let answer = client.call(method, params.clone()).await;
            assert_eq!(code(&answer), -32602, "{answer}");
        }
    })
    .await;

    // Nor one a trusted project adds to the servers in use.
    let mut settings = desk.settings();
    let (home, folder) = (settings.config_home.clone(), desk.rig.folder.clone());
    let options = crate::GlobalOptions {
        trust_project_config: true,
        ..Default::default()
    };
    settings.runtime = Arc::new(move |_| {
        crate::load_with_sources(&options, &folder, &home, Default::default())
            .map_err(|error| error.to_string())
    });
    run(settings, async |client: &mut Client| {
        let params = asked(client, "theirs").await;
        for method in [LOOK_UP, SIGN_IN, SIGN_OUT] {
            let answer = client.call(method, params.clone()).await;
            assert_eq!(code(&answer), -32002, "{method}: {answer}");
        }
    })
    .await;
    assert!(desk.browser.url().is_none() && desk.server.requests().is_empty());
}

#[tokio::test]
async fn servers_without_sign_in_say_so() {
    let desk = Desk::new("signin-without", FakeAuth::new(), Browser::Approve);
    let more = "[mcp_servers.plain]\nurl = \"https://plain.example.test/mcp\"\n\
                [mcp_servers.local]\ncommand = \"prog\"\n";
    desk.rig.append_config("config.toml", more);
    run(desk.settings(), async |client: &mut Client| {
        for name in ["plain", "local"] {
            assert_eq!(row(client, name).await["signInState"], "not-used");
        }
    })
    .await;
}
