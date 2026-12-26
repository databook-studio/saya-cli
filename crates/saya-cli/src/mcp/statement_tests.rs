use saya_types::SecretRef;

use super::{own_key, reach, reads_as_key, shown_url};

fn url(text: &str) -> url::Url {
    url::Url::parse(text).unwrap()
}

#[test]
fn reach_is_read_from_the_address_as_written() {
    for (address, expected) in [
        ("http://localhost:1/", "this-computer"),
        ("https://127.1/", "this-computer"),
        ("https://[::1]/", "this-computer"),
        ("https://[::ffff:127.0.0.1]/", "this-computer"),
        ("https://0.0.0.0/", "this-computer"),
        ("https://10.0.0.1/", "local-network"),
        ("https://192.168.0.1/", "local-network"),
        ("https://169.254.169.254/", "local-network"),
        ("https://100.64.0.1/", "local-network"),
        ("https://[fd00::1]/", "local-network"),
        ("https://[fe80::1]/", "local-network"),
        ("https://printer.local/", "local-network"),
        ("https://intranet/", "local-network"),
        ("https://mcp.example.com/", "internet"),
    ] {
        assert_eq!(reach(&url(address)), expected, "{address}");
    }
}

#[test]
fn an_address_is_shown_without_credentials_or_query_values() {
    let shown = shown_url(&url("https://u:p@h.example/x?token=abc&flag#frag"));
    assert_eq!(shown, "https://h.example/x?token=(hidden)&(hidden)");
    // A look-alike host shows as what is really looked up.
    let shown = shown_url(&url("https://g\u{456}thub.com/"));
    assert!(shown.starts_with("https://xn--"), "{shown}");
}

#[test]
fn only_a_key_stored_for_this_server_is_its_own() {
    let keyring = |name: &str| SecretRef::Keyring {
        keyring: name.into(),
    };
    assert!(own_key("a", &keyring("mcp.a.token")));
    for name in ["mcp.ab.token", "mcp.a", "mcp.b.token", "openai"] {
        assert!(!own_key("a", &keyring(name)), "{name}");
    }
    let env = SecretRef::Env {
        env: "mcp.a.token".into(),
    };
    assert!(!own_key("a", &env));
}

#[test]
fn a_word_that_reads_as_a_key_is_noticed_after_an_equals_sign_too() {
    assert!(reads_as_key("--api-key=sk-abcdefghijklmnop"));
    assert!(!reads_as_key("--root=/tmp/sk/x"));
}

#[test]
fn a_program_named_by_path_says_whether_it_is_there_and_what_the_path_gains() {
    let temp = std::env::temp_dir().canonicalize().unwrap();
    let folder = temp.join(format!("saya-statement-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    // A file without an extension is no program on Windows.
    let there = folder.join(if cfg!(windows) {
        "server.exe"
    } else {
        "server"
    });
    std::fs::write(&there, "#!/bin/sh\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&there, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let stated = |command: &std::path::Path| {
        let command = command.to_string_lossy().into_owned();
        let parts = super::Parts {
            command: Some(&command),
            args: &[],
            env: &super::NONE,
            url: None,
            headers: &super::NONE,
            sign_in: false,
            client_secret: None,
        };
        super::statement("s", &parts, &temp, None)
    };
    let found = stated(&there);
    assert_eq!(found["found"], true, "{found}");
    assert_eq!(found["foundAt"], there.to_string_lossy().as_ref());
    assert_eq!(found["pathAdds"], folder.to_string_lossy().as_ref());
    // An entry that sets its own search path gains nothing on it.
    let env = [("PATH".to_owned(), SecretRef::Env { env: "P".into() })].into();
    let command = there.to_string_lossy().into_owned();
    let parts = super::Parts {
        command: Some(&command),
        args: &[],
        env: &env,
        url: None,
        headers: &super::NONE,
        sign_in: false,
        client_secret: None,
    };
    let own = super::statement("s", &parts, &temp, None);
    assert!(own.get("pathAdds").is_none(), "{own}");
    let missing = stated(&folder.join("absent"));
    assert_eq!(missing["found"], false, "{missing}");
    assert!(missing.get("foundAt").is_none() && missing.get("pathAdds").is_none());
    std::fs::remove_dir_all(&folder).unwrap();
}
