use saya_agent::{MAX_TOOL_MESSAGE_BYTES, shape_tool_result};

use super::*;

/// A page's text stays in its own block in the message the model gets, whatever
/// the redaction of the whole message takes out of it, and whatever the turn's
/// room is.
#[tokio::test]
async fn a_page_stays_in_its_block_whatever_is_redacted_in_it() {
    let pages = [
        "recipe\nCookie: a=b".to_owned(),
        "recipe\nAuthorization: Bearer abc\nmore".to_owned(),
        "see /?token=abc".to_owned(),
        "PASSWORD='never closed".to_owned(),
        "-----BEGIN RSA PRIVATE KEY-----\nabc".to_owned(),
        // Each value grows as it is redacted.
        "token=a ".repeat(FetchLimits::for_tool_lane().max_total_bytes / 8),
    ];
    for page in pages {
        let (_root, workspace) = workspace("closed");
        let (net, _calls) = StaticNet::serve(page.as_bytes(), 4_096);
        let tools = adapter(
            net,
            workspace,
            DownloadBudget::default(),
            FetchLimits::for_tool_lane(),
        );
        let told = tools
            .execute("http_fetch", serde_json::json!({"url": url("/page")}))
            .await
            .expect("fetched");
        for room in [MAX_TOOL_MESSAGE_BYTES, 1_024] {
            let sent = shape_tool_result(&told, room).text;
            let start: String = page.chars().take(20).collect();
            assert!(sent.len() <= room, "{start}: {}", sent.len());
            assert_eq!(sent.matches(OPEN).count(), 1, "{start}: {sent}");
            assert_eq!(sent.matches(CLOSE).count(), 1, "{start}: {sent}");
            assert!(sent.find(OPEN) < sent.find(CLOSE), "{start}: {sent}");
        }
    }
}
