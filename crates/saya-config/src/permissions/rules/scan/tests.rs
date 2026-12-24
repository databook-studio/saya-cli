use super::{Scan, scan_as};

/// Whether the reading would let a command through: everything in it is
/// understood and it writes nothing.
fn read_whole(scan: &Scan) -> bool {
    !(scan.unknown || scan.unsafe_redirect || scan.unbalanced || scan.substitution)
}

#[test]
fn cmd_runs_what_a_posix_reading_would_call_quoted() {
    for command in [
        "echo \\\"a\" & del x \"",
        "echo ^\" & del x \"",
        "echo 'a & del x'",
        "echo %X%",
        "echo ^& del x",
        "echo \\& del x",
    ] {
        let scan = scan_as(command, true);
        assert!(
            !read_whole(&scan) || scan.segments.len() > 1,
            "{command:?}: {:?}",
            scan.segments
        );
    }
}

#[test]
fn cmd_redirects_to_a_file_are_not_harmless() {
    for command in [
        "type a >&1x",
        "type a 2>&1x",
        "type a >nulx",
        "type a >nul:",
        "type a >\"nul\"",
        "type a *>x",
    ] {
        assert!(!read_whole(&scan_as(command, true)), "{command:?}");
    }
    for command in [
        "type a >nul",
        "type a >NUL",
        "type a 2>&1",
        "type src\\a.rs",
    ] {
        assert!(read_whole(&scan_as(command, true)), "{command:?}");
    }
}
