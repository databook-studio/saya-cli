use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde_json::{Value, json};

use super::content::{available_commands, parse};
use crate::slash::user_commands::UserCommands;

fn folder(label: &str) -> PathBuf {
    std::env::temp_dir()
        .join(format!("saya-acp-content-{label}-{}", std::process::id()))
        .canonicalize_or_create()
}

trait Make {
    fn canonicalize_or_create(self) -> PathBuf;
}

impl Make for PathBuf {
    fn canonicalize_or_create(self) -> PathBuf {
        let _ = std::fs::remove_dir_all(&self);
        std::fs::create_dir_all(&self).unwrap();
        self.canonicalize().unwrap()
    }
}

fn uri(path: &Path) -> String {
    format!("file://{}", path.display())
}

fn blocks(list: Value) -> Value {
    json!({"sessionId": "s", "prompt": list})
}

fn plain(cwd: &Path, list: Value) -> Result<super::content::Prompt, String> {
    parse(
        &blocks(list),
        cwd,
        &UserCommands::default(),
        &Default::default(),
        256 * 1024,
    )
}

fn png() -> String {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.extend_from_slice(&[0; 32]);
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[test]
fn a_link_to_a_file_in_the_folder_becomes_a_mention() {
    let cwd = folder("link");
    std::fs::write(cwd.join("notes.txt"), "x").unwrap();
    let prompt = plain(
        &cwd,
        json!([
            {"type": "text", "text": "read this"},
            {"type": "resource_link", "name": "notes", "uri": uri(&cwd.join("notes.txt"))},
        ]),
    )
    .unwrap();
    assert_eq!(prompt.text, "read this\n@notes.txt");
}

#[test]
fn a_link_that_is_not_a_file_in_the_folder_is_refused() {
    let cwd = folder("outside");
    for bad in [
        "https://example.test/a",
        "file:///etc/hosts",
        "file://relative",
    ] {
        let list = json!([{"type": "resource_link", "name": "n", "uri": bad}]);
        assert!(plain(&cwd, list).is_err(), "{bad}");
    }
}

#[test]
fn an_embedded_buffer_is_carried_as_text_and_bounded() {
    let cwd = folder("buffer");
    let big = "a".repeat(40_000);
    let prompt = plain(
        &cwd,
        json!([
            {"type": "text", "text": "review"},
            {"type": "resource", "resource": {"uri": uri(&cwd.join("lib.rs")), "text": "fn unsaved() {}"}},
            {"type": "resource", "resource": {"uri": uri(&cwd.join("big.rs")), "text": big}},
        ]),
    )
    .unwrap();
    assert!(prompt.text.contains("fn unsaved() {}"));
    assert!(prompt.text.contains("lib.rs (editor buffer"));
    assert!(prompt.text.contains("[truncated]"));
    assert!(prompt.text.len() < 20_000, "{}", prompt.text.len());
}

#[test]
fn a_private_path_is_refused_with_its_content_left_out() {
    let cwd = folder("private");
    let prompt = plain(
        &cwd,
        json!([{"type": "resource", "resource": {"uri": uri(&cwd.join(".env")), "text": "TOKEN=hunter2hunter2"}}]),
    )
    .unwrap();
    assert!(!prompt.text.contains("hunter2"), "{}", prompt.text);
    assert!(prompt.text.contains("refused"));
}

#[test]
fn a_resource_of_another_kind_and_audio_are_refused_by_name() {
    let cwd = folder("binary");
    let blob =
        json!([{"type": "resource", "resource": {"uri": uri(&cwd.join("a.bin")), "blob": "AAAA"}}]);
    let refused = plain(&cwd, blob).unwrap_err();
    assert!(
        refused.starts_with("a.bin: this is not a kind of document"),
        "{refused}"
    );
    let audio = json!([{"type": "audio", "data": "", "mimeType": "audio/wav"}]);
    assert!(plain(&cwd, audio).unwrap_err().contains("audio"));
}

#[test]
fn an_image_is_decoded_checked_and_carried() {
    let cwd = folder("image");
    let list = json!([
        {"type": "text", "text": "what is this"},
        {"type": "image", "data": png(), "mimeType": "image/png"},
    ]);
    let prompt = plain(&cwd, list).unwrap();
    assert_eq!(prompt.images.len(), 1);
    assert_eq!(prompt.images[0].media_type, "image/png");
}

#[test]
fn an_oversize_or_unreadable_image_refuses_the_whole_prompt() {
    let cwd = folder("bigimage");
    let huge = base64::engine::general_purpose::STANDARD.encode(vec![0x89u8; 4 * 1024 * 1024]);
    let over = json!([{"type": "text", "text": "x"}, {"type": "image", "data": huge, "mimeType": "image/png"}]);
    assert!(plain(&cwd, over).unwrap_err().contains("bound"));
    let text = base64::engine::general_purpose::STANDARD.encode("not an image");
    let fake = json!([{"type": "image", "data": text, "mimeType": "image/png"}]);
    assert!(plain(&cwd, fake).is_err());
    let many: Vec<Value> = (0..5)
        .map(|_| json!({"type": "image", "data": png(), "mimeType": "image/png"}))
        .collect();
    assert!(plain(&cwd, Value::Array(many)).is_err());
}

#[test]
fn a_slash_line_expands_a_user_command_and_never_runs_anything() {
    let cwd = folder("slash");
    let dir = cwd.join(".saya/commands");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("review.md"),
        "---\ndescription: Review a change\n---\nReview this: $ARGUMENTS\n",
    )
    .unwrap();
    let commands = crate::slash::user_commands::load(&cwd.join("none"), Some(&dir));
    let list = json!([{"type": "text", "text": "/review the diff"}]);
    let prompt = parse(&blocks(list), &cwd, &commands, &Default::default(), 1024).unwrap();
    assert_eq!(prompt.text, "Review this: the diff");
    let names = available_commands(&commands, &Default::default());
    let listed: Vec<&str> = names["availableCommands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(listed.contains(&"review"), "{listed:?}");
    assert_eq!(names["sessionUpdate"], "available_commands_update");
}

#[test]
fn an_empty_prompt_and_an_oversize_one_are_refused() {
    let cwd = folder("empty");
    assert!(plain(&cwd, json!([])).is_err());
    let big = "x".repeat(300_000);
    assert!(
        plain(&cwd, json!([{"type": "text", "text": big}]))
            .unwrap_err()
            .contains("over")
    );
}

#[test]
fn a_built_in_with_attachments_is_marked_as_dropping_them() {
    let cwd = folder("slash-attach");
    std::fs::write(cwd.join("notes.txt"), "x").unwrap();
    let list = json!([
        {"type": "text", "text": "/help"},
        {"type": "resource_link", "name": "notes", "uri": uri(&cwd.join("notes.txt"))},
    ]);
    let prompt = plain(&cwd, list).unwrap();
    assert_eq!(prompt.slash.as_deref(), Some("/help"));
    assert!(prompt.attachments_dropped);
    let bare = plain(&cwd, json!([{"type": "text", "text": "/help"}])).unwrap();
    assert!(!bare.attachments_dropped);
}

#[test]
fn a_user_command_carries_the_attachments_into_its_turn() {
    let cwd = folder("slash-carry");
    let dir = cwd.join(".saya/commands");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("look.md"), "Look at: $ARGUMENTS\n").unwrap();
    std::fs::write(cwd.join("notes.txt"), "x").unwrap();
    let commands = crate::slash::user_commands::load(&cwd.join("none"), Some(&dir));
    let list = json!([
        {"type": "text", "text": "/look this"},
        {"type": "resource_link", "name": "notes", "uri": uri(&cwd.join("notes.txt"))},
    ]);
    let prompt = parse(&blocks(list), &cwd, &commands, &Default::default(), 1024).unwrap();
    assert!(prompt.slash.is_none());
    assert!(prompt.text.starts_with("Look at: this"), "{}", prompt.text);
    assert!(prompt.text.ends_with("@notes.txt"), "{}", prompt.text);
}
