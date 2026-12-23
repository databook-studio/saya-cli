//! `_saya/skills/list`: the session's skills and what the loader skipped.

use std::fs;
use std::path::Path;

use serde_json::json;

use super::fixture::Rig;
use super::test_client::run;

#[tokio::test]
async fn the_list_names_each_skill_its_scope_and_file_and_each_skipped_one() {
    let rig = Rig::new("skills-list", vec![]);
    rig.write_config_skill("deploy", "Ship it.");
    let project = rig.folder.join(".saya/skills/tidy");
    fs::create_dir_all(&project).unwrap();
    fs::write(
        project.join("SKILL.md"),
        "---\nname: tidy\ndescription: tidy up\n---\nTidy.\n",
    )
    .unwrap();
    let broken = rig.folder.join(".saya/skills/broken");
    fs::create_dir_all(&broken).unwrap();
    fs::write(broken.join("SKILL.md"), "no front matter\n").unwrap();

    let (_, (offered, listed, missing)) = run(rig.settings("coding"), async |client| {
        let init = client.initialize().await;
        let opened = client
            .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
            .await;
        let id = opened["result"]["sessionId"].clone();
        let listed = client
            .call("_saya/skills/list", json!({"sessionId": id}))
            .await;
        let missing = client.call("_saya/skills/list", json!({})).await;
        (init, listed, missing)
    })
    .await;

    assert!(
        offered["result"]["agentCapabilities"]["_meta"]["saya"]["skills"]["maxSkills"].is_u64(),
        "{offered}"
    );
    let skills = listed["result"]["skills"].as_array().expect("{listed}");
    let row = |name: &str| skills.iter().find(|s| s["name"] == name).expect(name);
    assert_eq!(row("deploy")["scope"], "user");
    assert_eq!(row("deploy")["description"], "about deploy");
    assert_eq!(row("tidy")["scope"], "project");
    let path = row("tidy")["path"].as_str().unwrap();
    // By component: Windows states the path with backslashes.
    assert!(
        Path::new(path).ends_with(".saya/skills/tidy/SKILL.md"),
        "{path}"
    );
    let skipped = listed["result"]["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 1, "{listed}");
    let broken = Path::new(skipped[0]["path"].as_str().unwrap());
    assert!(broken.ends_with("broken/SKILL.md"), "{listed}");
    assert!(skipped[0]["reason"].as_str().is_some_and(|r| !r.is_empty()));
    assert_eq!(missing["error"]["code"], -32602, "{missing}");
}
