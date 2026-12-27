//! The product is written SAYA wherever a person reads it. Commands, files and
//! code are `saya`.

use std::path::Path;

/// What no person reads, and what is better left as it was first sent: the name
/// an authorization server is given at registration, which it may know, and the
/// note a model reads about a turn that was not finished.
const KEPT: [&str; 2] = ["\"client_name\": \"Saya\"", "[Saya: this request"];

fn sources(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() && !name.ends_with("tests") {
            sources(&path, found);
        } else if name.ends_with(".rs") && !name.contains("test") && !name.contains("fixture") {
            found.push(path);
        }
    }
}

/// `Saya` as a word, and not a part of a type's name.
fn names_it(line: &str) -> bool {
    let after = |at: usize| line[at + 4..].chars().next();
    let mut found = line.match_indices("Saya");
    found.any(|(at, _)| {
        let ends = after(at).is_none_or(|next| !next.is_alphanumeric());
        ends && !line[..at].ends_with(char::is_alphanumeric)
    })
}

/// Whether the line's words can reach a person: a text, or the help of a command.
fn is_read(line: &str, help: bool) -> bool {
    let line = line.trim_start();
    match line.strip_prefix("///") {
        Some(_) => help,
        None => !line.starts_with("//"),
    }
}

#[test]
fn every_text_a_person_reads_writes_the_name_one_way() {
    let mut found = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    assert!(found.len() > 500, "the sources are not where they were");
    let mut wrong = Vec::new();
    for path in found {
        let help =
            path.components().any(|part| part.as_os_str() == "cli") || path.ends_with("src/cli.rs");
        let text = std::fs::read_to_string(&path).unwrap();
        for (at, line) in text.lines().enumerate() {
            let code = line.split(" // ").next().unwrap_or(line);
            if names_it(code) && is_read(code, help) && !KEPT.iter().any(|kept| code.contains(kept))
            {
                wrong.push(format!("{}:{}: {}", path.display(), at + 1, line.trim()));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
