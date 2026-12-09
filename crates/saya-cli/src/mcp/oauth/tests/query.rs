//! The OAuth `resource` never carries the server URL's query.

use crate::mcp::oauth::login::refuse_query;

#[test]
fn a_resource_with_a_query_is_refused_without_echoing_it() {
    let error = refuse_query("https://mcp.example.test/mcp?key=s3cret")
        .expect_err("a query is refused")
        .to_string();
    assert!(
        error.contains("without one") && error.contains("`headers`"),
        "{error}"
    );
    assert!(
        !error.contains("s3cret") && !error.contains("key="),
        "{error}"
    );
}

#[test]
fn a_resource_without_a_query_is_accepted() {
    refuse_query("https://mcp.example.test/mcp").expect("no query");
}
