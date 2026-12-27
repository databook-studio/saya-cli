//! Where a sign-in goes is found first, told, and then used as it was found.

use super::*;

const PAGE: &str = "https://login.example.test/authorize";

#[tokio::test]
async fn looking_up_says_where_it_goes_and_opens_nothing() {
    let desk = Desk::new("look-one", FakeAuth::new(), Browser::Approve);
    let (_, answer) = run(desk.settings(), async |client: &mut Client| {
        let params = asked(client, "fake").await;
        client.call(LOOK_UP, params).await["result"].clone()
    })
    .await;
    assert_eq!(answer["oneHost"], true, "{answer}");
    assert_eq!(answer["name"], "fake", "{answer}");
    let host = desk.server.url("").replace("http://", "");
    assert_eq!(answer["signInHost"], host, "{answer}");
    assert_eq!(answer["answerHost"], host, "{answer}");
    let says = json!([format!("You sign in at: {host}, this server's own host")]);
    assert_eq!(answer["says"], says);
    assert!(desk.browser.url().is_none() && !desk.stored("fake"));
    let asked = desk.server.requests();
    assert!(asked.iter().all(|request| request.path != "/register"));
}

#[tokio::test]
async fn other_hosts_are_told_and_the_sign_in_goes_to_them_without_asking_again() {
    let mut auth = FakeAuth::new();
    auth.authorization_endpoint = Some(PAGE.into());
    let desk = Desk::new("look-two", auth, Browser::Approve);
    run(desk.settings(), async |client: &mut Client| {
        let mut params = asked(client, "fake").await;
        let looked = client.call(LOOK_UP, params.clone()).await;
        let looked = &looked["result"];
        assert_eq!(looked["oneHost"], false, "{looked}");
        assert_eq!(looked["signInHost"], "login.example.test", "{looked}");
        let says = looked["says"].as_array().unwrap();
        assert_eq!(says[0], "You sign in at: login.example.test");
        assert!(says[1].as_str().unwrap().contains("127.0.0.1"), "{looked}");

        params["lookUpId"] = looked["lookUpId"].clone();
        let before = desk.server.requests().len();
        let done = client.call(SIGN_IN, params.clone()).await;
        assert_eq!(done["result"]["ok"], true, "{done}");
        assert!(desk.browser.url().unwrap().as_str().starts_with(PAGE));
        let since = desk.server.requests().split_off(before);
        let paths: Vec<_> = since.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, ["/register", "/token"]);
        // It was one yes: it does not open the browser a second time.
        let again = client.call(SIGN_IN, params).await;
        assert_eq!(again["error"]["code"], -32002, "{again}");
    })
    .await;
}

#[tokio::test]
async fn a_sign_in_goes_only_where_its_own_look_up_said() {
    let desk = Desk::new("look-ids", FakeAuth::new(), Browser::Approve);
    desk.rig
        .append_config("config.toml", &entry("other", &desk.server));
    run(desk.settings(), async |client: &mut Client| {
        let bare = asked(client, "fake").await;
        let first = found(client, "fake").await;
        let second = found(client, "fake").await;
        let mut others = found(client, "other").await;
        others["lookUpId"] = second["lookUpId"].clone();
        for (params, code) in [(bare, -32602), (first, -32002), (others, -32002)] {
            let refused = client.call(SIGN_IN, params).await;
            assert_eq!(refused["error"]["code"], code, "{refused}");
        }
        assert!(desk.browser.url().is_none());
        // One changed since, in what its statement does not show.
        let more = format!(
            "{}oauth_client_id = \"mine\"\n",
            entry("fake", &desk.server)
        );
        desk.rig.write_config("config.toml", &more);
        let refused = client.call(SIGN_IN, second).await;
        assert_eq!(refused["error"]["code"], -32002, "{refused}");
    })
    .await;
    assert!(desk.browser.url().is_none() && !desk.stored("fake"));
}
