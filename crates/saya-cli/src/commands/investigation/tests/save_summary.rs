/// Saving answers with a short confirmation — id, name, connection, the SQL on
/// one line, where documents live and the review note — never the whole
/// document; `show` still prints that.
#[tokio::test]
async fn save_confirms_in_a_few_lines_and_does_not_dump_the_document() {
    let root = temp_root("summary");
    let runtime = runtime_at(&root, &single_profile_toml(&root));
    let repo = repo_at(&root);
    let sql = "SELECT   id ,\n       label\n  FROM events\n ORDER BY id";
    let (code, out, err) = run(
        &repo,
        InvestigationCommand::Save {
            name: "Order events".into(),
            description: Some("events in order".into()),
            sql: Some(sql.into()),
            file: None,
            connection: None,
            param_specs: Vec::new(),
        },
        &runtime,
    )
    .await;
    assert_eq!(code, 0, "out: {out} err: {err}");
    let id = out.lines().next().unwrap().to_string();
    assert!(id.starts_with("order-events-"), "{out}");
    for dumped in ["schema_fingerprint", "created_unix_ms", "\"revision\"", "\"objects\""] {
        assert!(!out.contains(dumped), "the document is not dumped ({dumped}): {out}");
    }
    assert!(out.lines().count() <= 8, "a short confirmation: {out}");
    assert!(out.contains("Order events") && out.contains("local"), "{out}");
    assert!(
        out.contains("SELECT id , label FROM events ORDER BY id"),
        "the SQL on one line: {out}"
    );
    assert!(out.contains(&root.display().to_string()), "where it is stored: {out}");
    assert!(out.contains(&format!("investigation show {id}")), "{out}");
    assert!(out.contains("Saved exactly as shown."), "{out}");
    let (_, shown, _) = run(&repo, InvestigationCommand::Show { id }, &runtime).await;
    assert!(shown.contains("schema_fingerprint"), "show keeps the document: {shown}");
}
