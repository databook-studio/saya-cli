//! The kinds of document that are read. Everything outside the readers asks
//! here, so a new kind is one more entry and its reader.

/// One kind of document.
pub(crate) struct Kind {
    /// What a person calls it.
    pub name: &'static str,
    /// How its file names end, and its types on the wire, the usual one first.
    pub forms: &'static [(&'static str, &'static str)],
}

pub(crate) const KINDS: [Kind; 4] = [
    Kind {
        name: "PDF",
        forms: &[("pdf", "application/pdf")],
    },
    Kind {
        name: "Word",
        forms: &[
            (
                "docx",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            ),
            ("docm", "application/vnd.ms-word.document.macroEnabled.12"),
            (
                "dotx",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.template",
            ),
        ],
    },
    Kind {
        name: "Excel",
        forms: &[
            (
                "xlsx",
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            ),
            ("xlsm", "application/vnd.ms-excel.sheet.macroEnabled.12"),
            (
                "xltx",
                "application/vnd.openxmlformats-officedocument.spreadsheetml.template",
            ),
        ],
    },
    Kind {
        name: "PowerPoint",
        forms: &[
            (
                "pptx",
                "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            ),
            (
                "pptm",
                "application/vnd.ms-powerpoint.presentation.macroEnabled.12",
            ),
            (
                "ppsx",
                "application/vnd.openxmlformats-officedocument.presentationml.slideshow",
            ),
            (
                "potx",
                "application/vnd.openxmlformats-officedocument.presentationml.template",
            ),
        ],
    },
];

/// Forms that are known and not read: they are taken as documents so that the
/// refusal can say what to do.
const REFUSED: [(&str, &str); 4] = [
    ("doc", "application/msword"),
    ("xls", "application/vnd.ms-excel"),
    ("ppt", "application/vnd.ms-powerpoint"),
    (
        "xlsb",
        "application/vnd.ms-excel.sheet.binary.macroEnabled.12",
    ),
];

fn forms() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    KINDS.iter().flat_map(|kind| kind.forms).chain(&REFUSED)
}

/// The types that are read, as they are stated on the wire.
pub(crate) fn media_types() -> Vec<&'static str> {
    let read = KINDS.iter().flat_map(|kind| kind.forms);
    read.map(|(_, media_type)| *media_type).collect()
}

/// Whether bytes of this type go to the reader, which looks at them itself.
pub(crate) fn is_media_type(stated: &str) -> bool {
    forms().any(|(_, media_type)| media_type.eq_ignore_ascii_case(stated))
}

/// Whether a file name ends like a document that is read, or refused with a
/// reason of its own.
pub(crate) fn is_document_name(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|stated| forms().any(|(ending, _)| ending.eq_ignore_ascii_case(stated)))
}

/// The kinds in words, for a refusal.
pub(crate) fn in_words() -> String {
    KINDS.map(|kind| kind.name).join(", ")
}
