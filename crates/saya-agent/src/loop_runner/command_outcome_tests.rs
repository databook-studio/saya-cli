use serde_json::json;

use super::summary;

fn of(command: &str, result: serde_json::Value) -> String {
    let arguments = json!({ "command": command });
    summary("shell", &arguments, &result, "finished".to_owned())
}

#[test]
fn how_a_command_ended() {
    assert_eq!(of("true", json!({"exit_code": 0})), "finished");
    assert_eq!(
        of("make", json!({"exit_code": 2})),
        "workspace command failed, exited 2"
    );
    assert_eq!(of("rg nothing", json!({"exit_code": 1})), "finished");
    assert_eq!(
        of("cd a && diff x y | head", json!({"exit_code": 1})),
        "finished"
    );
    assert_eq!(
        of("grep x f && make", json!({"exit_code": 1})),
        "workspace command failed, exited 1"
    );
    assert_eq!(
        of("sleep 9", json!({"exit_code": null, "timed_out": true})),
        "workspace command failed, timed out"
    );
    assert_eq!(
        of("x", json!({"exit_code": null})),
        "workspace command failed, was stopped by a signal"
    );
    let moved = json!({"status": "running", "timed_out": true, "id": "1"});
    assert_eq!(of("sleep 9", moved), "finished");
}
