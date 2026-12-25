use super::rewrite;

const NEW: &str = "[mcp_servers.a]\ncommand = \"new\"\n";

fn all_comments_kept(before: &str, after: &str) {
    for comment in super::comments(before) {
        assert!(after.contains(comment), "lost {comment:?} in:\n{after}");
    }
}

#[test]
fn an_entry_is_replaced_where_it_stood_and_the_rest_is_untouched() {
    let before = "# top\nunknown = 1\n\n# about a\n[mcp_servers.a] # trailing\ncommand = \"old\" # why\nargs = [\n  \"x\", # first\n  # a line\n]\n\n[mcp_servers.a.env]\nK = { env = \"K\" }\n\n# about b\n[mcp_servers.b]\ncommand = \"b#not a comment\"\n\n[later]\nkey = \"\"\"\n[mcp_servers.a]\n\"\"\"\n";
    let after = rewrite(before, "mcp_servers", "a", Some(NEW)).unwrap();
    all_comments_kept(before, &after);
    assert!(after.starts_with("# top\nunknown = 1\n\n# about a\n"));
    assert!(after.find(NEW).unwrap() < after.find("[mcp_servers.b]").unwrap());
    assert!(after.ends_with(&before[before.find("# about b").unwrap()..]));
}

#[test]
fn removing_keeps_comments_and_other_entries() {
    let before =
        "# header\n[mcp_servers.a]\n# inside\ncommand = 'x'\n[mcp_servers.b]\ncommand = 'y'\n";
    let after = rewrite(before, "mcp_servers", "a", None).unwrap();
    assert_eq!(
        after,
        "# header\n# inside\n[mcp_servers.b]\ncommand = 'y'\n"
    );
}

#[test]
fn inline_and_dotted_spellings_are_cut_and_the_new_entry_goes_last() {
    for before in [
        "[mcp_servers]\na = { command = \"old\" } # keep\nb = { command = \"b\" }\n",
        "mcp_servers.a.command = \"old\" # keep\nmcp_servers.b.command = \"b\"\n",
        "[mcp_servers]\na.command = \"old\" # keep\nb.command = \"b\"\n\n[x]\ny = 1\n",
    ] {
        let after = rewrite(before, "mcp_servers", "a", Some(NEW)).unwrap();
        all_comments_kept(before, &after);
        assert!(after.ends_with(NEW), "{after}");
        assert!(!after.contains("old"), "{after}");
    }
}

#[test]
fn a_new_entry_is_appended_to_any_file() {
    assert_eq!(rewrite("", "mcp_servers", "a", Some(NEW)).unwrap(), NEW);
    let after = rewrite("x = 1", "mcp_servers", "a", Some(NEW)).unwrap();
    assert_eq!(after, format!("x = 1\n\n{NEW}"));
}

#[test]
fn a_table_written_as_one_value_is_refused() {
    for before in [
        "mcp_servers = { a = { command = \"x\" } }\n",
        "mcp_servers = {}\n",
    ] {
        assert!(
            rewrite(before, "mcp_servers", "a", Some(NEW)).is_err(),
            "{before}"
        );
    }
}
