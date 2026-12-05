//! The program tables the offer reads: launchers and interpreters, which are
//! refused, and the interpreter forms that name a module, script or test run,
//! which are not.

use super::grammar::AlwaysRefusal;

/// Programs that run a later program, fetch one, or read their meaning from
/// what they are handed: refused whole.
pub(super) const LAUNCHERS: &[&str] = &[
    "env", "sudo", "doas", "su", "xargs", "timeout", "nice", "nohup", "stdbuf", "time", "command",
    "builtin", "exec", "eval", "watch", "parallel", "ssh", "setsid", "chroot", "unshare",
    "nsenter", "strace", "ltrace", "taskset", "ionice", "chrt", "flock", "busybox", "script",
    "npx", "bunx", "pnpx", "uvx", "pipx",
];

const INTERPRETERS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "dash",
    "fish",
    "ksh",
    "csh",
    "tcsh",
    "ash",
    "pwsh",
    "powershell",
    "cmd",
    "ruby",
    "irb",
    "node",
    "nodejs",
    "perl",
    "php",
    "lua",
    "luajit",
    "deno",
    "bun",
    "tclsh",
    "osascript",
    "awk",
    "gawk",
    "mawk",
    "nawk",
    "jshell",
    "source",
    ".",
];

/// Whether `program` (case-folded, without `.exe`) is a shell or interpreter.
pub(super) fn is_interpreter(program: &str) -> bool {
    INTERPRETERS.contains(&program) || is_python(program)
}

fn is_python(program: &str) -> bool {
    program.starts_with("python") || program.starts_with("pypy")
}

/// What follows the form's words.
#[derive(Clone, Copy)]
enum Extra {
    /// Nothing: the words are the prefix.
    Nothing,
    /// A script name from a manifest (`bun run build`, `deno task dev`).
    Script,
    /// A dotted module name (`python -m pytest`).
    Module,
}

struct Form {
    /// The program, or `None` for the python family.
    program: Option<&'static str>,
    words: &'static [&'static str],
    extra: Extra,
}

/// The forms of an interpreter that run something named, not given. Inline
/// code (`-c`, `-e`, `eval`) and a bare file are never in this table.
const FORMS: &[Form] = &[
    Form {
        program: None,
        words: &["-m"],
        extra: Extra::Module,
    },
    Form {
        program: Some("bun"),
        words: &["test"],
        extra: Extra::Nothing,
    },
    Form {
        program: Some("bun"),
        words: &["run"],
        extra: Extra::Script,
    },
    Form {
        program: Some("deno"),
        words: &["test"],
        extra: Extra::Nothing,
    },
    Form {
        program: Some("deno"),
        words: &["task"],
        extra: Extra::Script,
    },
    Form {
        program: Some("node"),
        words: &["--test"],
        extra: Extra::Nothing,
    },
];

/// The prefix of an interpreter command that is one of [`FORMS`], with the
/// program as written; `Err(Interpreter)` for any other.
pub(super) fn interpreter_prefix(folded: &str, words: &[&str]) -> Result<String, AlwaysRefusal> {
    let args = &words[1..];
    for form in FORMS {
        let applies = form
            .program
            .map_or_else(|| is_python(folded), |name| name == folded);
        if !applies || !args.starts_with(form.words) {
            continue;
        }
        let mut prefix = words[..=form.words.len()].join(" ");
        match (form.extra, args.get(form.words.len())) {
            (Extra::Nothing, _) => {}
            (Extra::Script, Some(name)) if is_name(name, false) => {
                prefix = format!("{prefix} {name}");
            }
            (Extra::Module, Some(name)) if is_name(name, true) => {
                prefix = format!("{prefix} {name}");
            }
            _ => return Err(AlwaysRefusal::Interpreter),
        }
        return Ok(prefix);
    }
    Err(AlwaysRefusal::Interpreter)
}

/// A script or module name: never a flag, a path, or a file name with an
/// extension unless a dotted module is meant.
fn is_name(name: &str, dotted: bool) -> bool {
    !name.starts_with(['-', '.'])
        && !name.ends_with('.')
        && name.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':') || (dotted && c == '.')
        })
}
