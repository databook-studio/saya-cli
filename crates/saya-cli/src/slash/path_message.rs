//! A first word that is a path is part of a message: `/usr/bin/env what does
//! this do?` reaches the model, and only a plain `/word` is read as a command.

/// Whether `line` opens with a path: its first word has a second `/`, or names
/// something that exists.
pub(crate) fn is_path_message(line: &str) -> bool {
    line.split_whitespace().next().is_some_and(|word| {
        word.len() > 1
            && word.starts_with('/')
            && (word[1..].contains('/') || std::path::Path::new(word).exists())
    })
}
