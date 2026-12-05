//! Output plumbing: the pipe targets a rule's allowance does not have to name.
//!
//! A command that matches a rule and is then piped into a pure output filter
//! (`head`, `tail`, `grep`, `wc`, …) is still the command the rule names: the
//! filter only shapes what is printed. A filter earns that reading only while
//! it cannot write a file, follow a file, run a program or read one: every
//! flag is on its own allow list, a flag that takes a value is paired with it,
//! and a file operand is never accepted. A pager, `tee`, and every program not
//! listed here keep asking.

/// What one filter accepts.
struct Filter {
    program: &'static str,
    /// Short flags that take a value (`-n 5`, `-n5`).
    short_value: &'static str,
    /// Short flags that are refused (they write, follow, recurse or run).
    short_refused: &'static str,
    /// Long flags, with whether they take a value. Anything else is refused,
    /// abbreviations included.
    long: &'static [(&'static str, bool)],
    /// How many operands the filter takes; see [`Operands`].
    operands: Operands,
}

#[derive(Clone, Copy)]
enum Operands {
    /// None: an operand of these filters is a file.
    None,
    /// One search pattern (none when `-e`/`--regexp` states it).
    Pattern,
    /// Up to two character sets.
    Sets,
}

const FILTERS: &[Filter] = &[
    Filter {
        program: "head",
        short_value: "nc",
        short_refused: "",
        long: &[("lines", true), ("bytes", true), ("quiet", false), ("silent", false)],
        operands: Operands::None,
    },
    Filter {
        program: "tail",
        short_value: "nc",
        short_refused: "fF",
        long: &[("lines", true), ("bytes", true), ("quiet", false), ("silent", false)],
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

/// Whether `segment` is one of the pure output filters, with only the flags
/// listed for it and no file operand.
pub(crate) fn is_output_filter(segment: &str) -> bool {
    let Some(words) = shell_words(segment) else {
        return false;
    };
    let Some((program, args)) = words.split_first() else {
        return false;
    };
    let Some(filter) = FILTERS.iter().find(|filter| filter.program == program) else {
        return false;
    };
    accepts(filter, args)
}

fn accepts(filter: &Filter, args: &[String]) -> bool {
    let (mut operands, mut pattern_flag) = (0usize, false);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            operands += args.by_ref().count();
        } else if let Some(long) = arg.strip_prefix("--") {
            let (name, attached) = long.split_once('=').map_or((long, false), |(n, _)| (n, true));
            let Some(&(_, takes)) = filter.long.iter().find(|(known, _)| *known == name) else {
                return false;
            };
            if takes && !attached && args.next().is_none() {
                return false;
            }
            pattern_flag |= name == "regexp";
        } else if arg.len() > 1 && arg.starts_with('-') {
            let cluster = &arg[1..];
            for (at, flag) in cluster.char_indices() {
                if filter.short_refused.contains(flag) {
                    return false;
                }
                if filter.short_value.contains(flag) {
                    pattern_flag |= flag == 'e';
                    let attached = at + flag.len_utf8() < cluster.len();
                    if !attached && args.next().is_none() {
                        return false;
                    }
                    break;
                }
            }
        } else {
            operands += 1;
        }
    }
    match filter.operands {
        Operands::None => operands == 0,
        Operands::Pattern => operands <= usize::from(!pattern_flag),
        Operands::Sets => operands <= 2,
    }
}

/// Splits a segment into words the way a shell reads quotes: `"a b"` is one
/// word. `None` when a quote is left open.
fn shell_words(text: &str) -> Option<Vec<String>> {
    let (mut words, mut word, mut started) = (Vec::new(), String::new(), false);
    let mut chars = text.chars();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') => word.extend(chars.next()),
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                started = true;
            }
            (None, '\\') => {
                word.extend(chars.next());
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            (None, c) => {
                word.push(c);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return None;
    }
    if started {
        words.push(word);
    }
    Some(words)
}
