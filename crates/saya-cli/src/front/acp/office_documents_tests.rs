//! Word, Excel and PowerPoint files over the protocol.

use serde_json::json;

use super::documents_tests::{block, open, prompt};
use super::fixture::Rig;
use super::test_client::run;
use crate::commands::coding::parent_turn_provider::Reply;

/// A sheet goes the way a PDF does, and the answer says what its parts are.
#[tokio::test]
async fn an_office_file_is_read_and_an_older_one_says_what_to_do() {
    use crate::documents::reader::office::fixtures::excel;
    let rig = Rig::new("doc-office", vec![Reply::Text("ok")]);
    let sheet = "<sheetData><row r=\"2\"><c r=\"B2\"><v>42</v></c></row></sheetData>";
    let bytes = excel(&[("Costs", "visible", sheet)], "").bytes();
    let of = |name: &str, kind: &str, bytes: &[u8]| {
        let mut block = block(name, bytes);
        block["resource"]["mimeType"] = json!(kind);
        block
    };
    let kind = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
    let (_, (answer, refused)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let answer = prompt(client, &id, vec![of("costs.xlsx", kind, &bytes)]).await;
        let old = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1";
        let refused = prompt(client, &id, vec![of("a.doc", "application/msword", old)]).await;
        (answer, refused)
    })
    .await;
    assert_eq!(
        answer["result"]["_meta"]["saya"]["documents"],
        json!([{"name": "costs.xlsx", "unit": "part", "pages": 1, "firstPage": 1, "lastPage": 1,
                "notes": []}])
    );
    assert!(rig.provider.bodies()[0].contains("B2: 42"));
    let why = refused["error"]["message"].as_str().unwrap();
    assert!(why.starts_with("a.doc: this is not a kind"), "{why}");
}
