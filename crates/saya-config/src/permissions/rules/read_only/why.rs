//! Why a command made only of vetted read-only programs is still asked about:
//! one short line for the person answering. It is read for display and decides
//! nothing; [`qualifies`](super::qualifies) alone does that.

use super::super::CommandRules;
use super::super::cd::strip_leading_cd;
use super::*;

const REWRITTEN: &str = "the shell would rewrite part of it before running it";
const REDIRECT: &str = "it redirects to or from a file";
const UNREADABLE: &str = "it has characters or quoting that cannot be read reliably";
const FROM_FOLDER: &str = "a program in it could be taken from this folder";
const OUTSIDE: &str = "it would run outside this folder";
const MOVES: &str = "it changes folder in a way that can lead outside this one";
const WRAPPED: &str = "it sets variables or wraps the program";
const PATH_OUT: &str = "it names a private file, or a path or link leading out of this folder";
const OPTION: &str = "an option in it can write files or run programs";
const GIT_PROGRAMS: &str =
    "this folder's Git settings or hooks can run programs, or could not be checked";

/// Why `command`, about to run in `place`, is asked about although its programs
/// run unasked. `None` when it is not such a command (it is asked about for
/// what it is), when nothing here holds it back, or when the set is off.
pub fn why_asks(
    rules: &CommandRules,
    command: &str,
    place: &ShellPlace<'_>,
) -> Option<&'static str> {
    if !rules.read_only_set.permits() {
        return None;
    }
    let mut scan = scan(command);
    let cd = strip_leading_cd(&mut scan, place.root);
    reason(&scan, place, cd.as_ref())
}

fn reason(scan: &Scan, place: &ShellPlace<'_>, cd: Option<&(String, Sep)>) -> Option<&'static str> {
    // A `cd` the scanner did not strip is one it could not follow.
    let (moves, rest): (Vec<_>, Vec<_>) = scan.segments.iter().partition(|segment| is_cd(segment));
    if rest.is_empty() || !rest.iter().all(|segment| quiet(segment)) {
        return None;
    }
    if scan.substitution || scan.expansion || scan.glob {
        return Some(REWRITTEN);
    }
    if scan.unsafe_redirect {
        return Some(REDIRECT);
    }
    if scan.unbalanced || scan.unknown {
        return Some(UNREADABLE);
    }
    if place.path_is_relative() {
        return Some(FROM_FOLDER);
    }
    place.root?;
    let Some((root, dir)) = start(place, cd) else {
        return Some(OUTSIDE);
    };
    if !moves.is_empty() {
        return Some(MOVES);
    }
    rest.iter().find_map(|segment| {
        if segment_qualifies(segment, place, &root, &dir) {
            return None;
        }
        let Some(readings) = readings(segment, cfg!(windows)) else {
            return Some(UNREADABLE);
        };
        readings
            .into_iter()
            .find_map(|raw| held_back(raw, place, &root, &dir))
    })
}

fn is_cd(segment: &str) -> bool {
    tokens(segment)
        .first()
        .is_some_and(|program| program == "cd")
}

/// Whether the segment's program is one that can run unasked: a vetted program,
/// or `git` with a vetted subcommand.
fn quiet(segment: &str) -> bool {
    let words = resolve(tokens(segment));
    let Some((program, arguments)) = words.split_first() else {
        return false;
    };
    if program == GIT {
        return git_qualifies(arguments);
    }
    SET.iter().any(|vetted| vetted.program == program)
}

/// What keeps one reading of a segment from running unasked.
fn held_back(
    raw: Vec<String>,
    place: &ShellPlace<'_>,
    root: &Path,
    dir: &Path,
) -> Option<&'static str> {
    if words_qualify(raw.clone(), place, root, dir) {
        return None;
    }
    if resolve(raw.clone()) != raw {
        return Some(WRAPPED);
    }
    let (program, arguments) = raw.split_first()?;
    if place.path_finds_in(root, program) || (cfg!(windows) && shadowed(&[root, dir], program)) {
        return Some(FROM_FOLDER);
    }
    if program == GIT {
        // Asked again as if the repository named no program: what still fails
        // is a path.
        let yes = |_: &Path, _: &Path| true;
        let trusting = ShellPlace {
            git: &yes,
            ..*place
        };
        return Some(if words_qualify(raw, &trusting, root, dir) {
            GIT_PROGRAMS
        } else {
            PATH_OUT
        });
    }
    let option = SET
        .iter()
        .find(|vetted| vetted.program == program)
        .is_some_and(|vetted| !vetted.qualifies(arguments));
    Some(if option { OPTION } else { PATH_OUT })
}
