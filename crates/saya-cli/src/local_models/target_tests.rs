use super::{Runtime, Target, default_targets};

#[test]
fn only_loopback_hosts_make_a_target() {
    for host in ["127.0.0.1", "localhost", "::1", "[::1]", "127.0.0.2"] {
        assert!(Target::new(Runtime::Ollama, host, 11434).is_ok(), "{host}");
    }
    for host in [
        "192.168.1.20",
        "10.0.0.5",
        "example.com",
        "0.0.0.0",
        "8.8.8.8",
        "",
    ] {
        assert!(Target::new(Runtime::Ollama, host, 11434).is_err(), "{host}");
    }
}

#[test]
fn the_defaults_are_loopback_on_each_runtimes_own_port() {
    let ports: Vec<(Runtime, u16)> = default_targets()
        .iter()
        .map(|t| (t.runtime, t.port))
        .collect();
    assert_eq!(
        ports,
        vec![
            (Runtime::Ollama, 11434),
            (Runtime::LmStudio, 1234),
            (Runtime::LlamaCpp, 8080),
            (Runtime::Vllm, 8000),
        ]
    );
    assert!(
        default_targets()
            .iter()
            .all(|t| t.origin().starts_with("http://127.0.0.1:"))
    );
}

#[test]
fn an_ipv6_origin_is_bracketed() {
    let target = Target::new(Runtime::Vllm, "::1", 8000).unwrap();
    assert_eq!(target.origin(), "http://[::1]:8000");
}
