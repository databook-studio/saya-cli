//! `--sign-in`: what the terminal says of a server that signs in, and what
//! becomes of its sign-in when the server goes.

use saya_config::KeyStore;

use super::*;

const URL: &str = "https://mcp.example.com/mcp";

fn fresh(label: &str) -> (Rig, Settings, Arc<MemoryKeyStore>) {
    let rig = Rig::new(label, vec![]);
    let keys = Arc::new(MemoryKeyStore::new());
    let settings = settings(&rig, &keys, false);
    (rig, settings, keys)
}

#[test]
fn a_server_is_added_to_sign_in_and_the_next_step_is_said() {
    let (rig, settings, _) = fresh("mcp-term-signin");
    let words = &["add", "a", "--url", URL, "--sign-in"];
    let (outcome, asked) = typed(&settings, words, Some(true));
    assert!(asked.contains("signs in: yes"), "{asked}");
    assert!(outcome.unwrap().contains("saya mcp login a"));
    assert!(config(&rig).contains("auth = \"oauth\""));

    // Kept when a change does not mention it; `--no-sign-in` turns it off.
    let words = &["add", "a", "--url", URL, "--replace", "--yes"];
    let kept = [words as &[_], &["--header", "X-T=keyring:mcp.a.t"]].concat();
    typed(&settings, &kept, None).0.unwrap();
    assert!(config(&rig).contains("auth = \"oauth\""));
    let off = [words as &[_], &["--no-sign-in"]].concat();
    typed(&settings, &off, None).0.unwrap();
    assert!(!config(&rig).contains("auth"));
}

#[test]
fn removing_a_server_forgets_its_sign_in_and_says_so() {
    let (_rig, settings, keys) = fresh("mcp-term-signin-remove");
    let words = &["add", "a", "--url", URL, "--sign-in", "--yes"];
    typed(&settings, words, None).0.unwrap();
    for part in ["access", "refresh"] {
        keys.set(&format!("mcp-oauth:a:{part}"), "t").unwrap();
    }
    let meta = json!({"resource": URL, "client_id": "c",
        "token_endpoint": "https://mcp.example.com/token", "expires_at": null});
    keys.set("mcp-oauth:a:meta", &meta.to_string()).unwrap();
    let said = typed(&settings, &["remove", "a"], None).0.unwrap();
    assert!(said.contains("Its sign-in was forgotten"), "{said}");
    for part in ["access", "refresh", "meta"] {
        assert!(keys.get(&format!("mcp-oauth:a:{part}")).is_err(), "{part}");
    }
}
