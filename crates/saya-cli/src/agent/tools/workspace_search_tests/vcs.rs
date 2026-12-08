// The model's `glob` and `grep` never walk into version-control metadata,
// wherever it sits in the tree, and a refused grep `type` teaches the fix.

use super::*;

fn vcs_fixture(label: &str) -> Sandbox {
    let sandbox = Sandbox::new(label);
    for path in [
        ".git/config",
        ".hg/store",
        ".svn/entries",
        ".jj/repo",
        "sub/.git/config",
        "sub/.git/objects/ab",
        "src/lib.rs",
    ] {
        sandbox.ws.write(path, b"needle\n").unwrap();
    }
    sandbox
}

#[tokio::test]
async fn glob_never_lists_version_control_directories() {
    let sandbox = vcs_fixture("vcs-glob");
    let tools = sandbox.tools();
    for pattern in ["**/*", "**", ".*/**", "**/config"] {
        let paths = glob_paths(&tools, pattern).await;
        assert!(
            paths.iter().all(|path| !path
                .split('/')
                .any(|part| matches!(part, ".git" | ".hg" | ".svn" | ".jj"))),
            "{pattern} listed version-control paths: {paths:?}"
        );
    }
    assert!(
        glob_paths(&tools, "**/*")
            .await
            .contains(&"src/lib.rs".to_string())
    );
}

#[tokio::test]
async fn grep_never_searches_version_control_directories() {
    let sandbox = vcs_fixture("vcs-grep");
    let result = sandbox
        .tools()
        .execute("grep", serde_json::json!({"pattern": "needle"}))
        .await
        .expect("a contained grep must succeed");
    let paths: Vec<&str> = result["matches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hit| hit["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        paths,
        vec!["src/lib.rs"],
        "only the working tree is searched"
    );
}

#[tokio::test]
async fn a_misused_grep_type_names_the_filter_and_points_to_glob() {
    let sandbox = Sandbox::new("grep-type-file");
    sandbox.ws.write("a.rs", b"needle\n").unwrap();
    let message = sandbox
        .tools()
        .execute(
            "grep",
            serde_json::json!({"pattern": "needle", "type": "file"}),
        )
        .await
        .expect_err("`file` is not a language")
        .to_string();
    for needle in ["\"file\"", "language", "rust", "py", "js", "glob"] {
        assert!(message.contains(needle), "missing {needle}: {message}");
    }
}
