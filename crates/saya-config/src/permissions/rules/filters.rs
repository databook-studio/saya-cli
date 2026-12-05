//! The table of pure output filters: the flags each accepts and how many
//! operands it takes. See [`super::plumbing`] for the reading.

/// What one filter accepts.
pub(super) struct Filter {
    pub(super) program: &'static str,
    /// Short flags that take a value (`-n 5`, `-n5`).
    pub(super) short_value: &'static str,
    /// Short flags that are refused (they write, follow, recurse or run).
    pub(super) short_refused: &'static str,
    /// Long flags, with whether they take a value. Anything else is refused,
    /// abbreviations included.
    pub(super) long: &'static [(&'static str, bool)],
    /// How many operands the filter takes; see [`Operands`].
    pub(super) operands: Operands,
}

#[derive(Clone, Copy)]
pub(super) enum Operands {
    /// None: an operand of these filters is a file.
    None,
    /// One search pattern (none when `-e`/`--regexp` states it).
    Pattern,
    /// Up to two character sets.
    Sets,
}

pub(super) const FILTERS: &[Filter] = &[
    Filter {
        program: "head",
        short_value: "nc",
        short_refused: "",
        long: &[
            ("lines", true),
            ("bytes", true),
            ("quiet", false),
            ("silent", false),
        ],
        operands: Operands::None,
    },
    Filter {
        program: "tail",
        short_value: "nc",
        short_refused: "fF",
        long: &[
            ("lines", true),
            ("bytes", true),
            ("quiet", false),
            ("silent", false),
        ],
        operands: Operands::None,
    },
    Filter {
        program: "wc",
        short_value: "",
        short_refused: "",
        long: &[
            ("lines", false),
            ("words", false),
            ("bytes", false),
            ("chars", false),
            ("max-line-length", false),
        ],
        operands: Operands::None,
    },
    Filter {
        program: "sort",
        short_value: "ktS",
        short_refused: "oT",
        long: &[
            ("reverse", false),
            ("numeric-sort", false),
            ("unique", false),
            ("ignore-case", false),
            ("key", true),
            ("field-separator", true),
            ("human-numeric-sort", false),
            ("version-sort", false),
            ("month-sort", false),
            ("general-numeric-sort", false),
            ("ignore-leading-blanks", false),
            ("dictionary-order", false),
            ("stable", false),
        ],
        operands: Operands::None,
    },
    Filter {
        program: "uniq",
        short_value: "sfw",
        short_refused: "",
        long: &[
            ("count", false),
            ("repeated", false),
            ("unique", false),
            ("ignore-case", false),
            ("skip-fields", true),
            ("skip-chars", true),
            ("check-chars", true),
        ],
        operands: Operands::None,
    },
    Filter {
        program: "cut",
        short_value: "bcdf",
        short_refused: "",
        long: &[
            ("bytes", true),
            ("characters", true),
            ("delimiter", true),
            ("fields", true),
            ("only-delimited", false),
            ("complement", false),
            ("output-delimiter", true),
        ],
        operands: Operands::None,
    },
    Filter {
        program: "tr",
        short_value: "",
        short_refused: "",
        long: &[
            ("complement", false),
            ("delete", false),
            ("squeeze-repeats", false),
            ("truncate-set1", false),
        ],
        operands: Operands::Sets,
    },
    Filter {
        program: "grep",
        short_value: "eABCm",
        short_refused: "frRdD",
        long: GREP_LONG,
        operands: Operands::Pattern,
    },
    Filter {
        program: "rg",
        short_value: "eABCmr",
        short_refused: "fz",
        long: GREP_LONG,
        operands: Operands::Pattern,
    },
];

const GREP_LONG: &[(&str, bool)] = &[
    ("ignore-case", false),
    ("smart-case", false),
    ("invert-match", false),
    ("word-regexp", false),
    ("line-regexp", false),
    ("count", false),
    ("only-matching", false),
    ("quiet", false),
    ("line-number", false),
    ("no-line-number", false),
    ("with-filename", false),
    ("no-filename", false),
    ("max-count", true),
    ("context", true),
    ("after-context", true),
    ("before-context", true),
    ("extended-regexp", false),
    ("fixed-strings", false),
    ("regexp", true),
];
