//! The marks around a block of somebody else's text, and how they outlive
//! redaction. A value may run to the end of its line or of the text, and a tool
//! result is one line: without this the end of a block would go with it, and
//! what follows would read as part of the block.

/// How a block of somebody else's text begins.
pub const CONTEXT_OPEN: &str = "<<<CONTEXT_BLOCK_BEGIN>>>";
/// How it ends. The text inside never holds either mark: they are broken up in
/// it before it is put into a block.
pub const CONTEXT_CLOSE: &str = "<<<CONTEXT_BLOCK_END>>>";

/// Writes the marks that stand in `removed`, in their order, and nothing else
/// of it.
pub(super) fn keep(output: &mut String, removed: &str) {
    let mut rest = removed;
    while let Some(at) = rest.find("<<<CONTEXT_BLOCK_") {
        rest = &rest[at..];
        let mark = [CONTEXT_OPEN, CONTEXT_CLOSE]
            .into_iter()
            .find(|mark| rest.starts_with(mark));
        output.push_str(mark.unwrap_or_default());
        rest = &rest[mark.map_or(3, str::len)..];
    }
}
