use super::telling;

#[test]
fn a_native_crash_quotes_the_message_not_the_bottom_of_the_trace() {
    let tail = "\n  #  C:\\nodejs\\node.exe[4]: at src\\node.cc:930\n  #  Assertion failed: \
                CSPRNG(nullptr, 0)\n\n----- Native stack trace -----\n\n\
                 1: 00007FF6A1B2C3D4 node::Abort+39\n\
                 9: 00007FFEB38DF2DC RtlUserThreadStart+44\n";
    assert_eq!(telling(tail), Some("Assertion failed: CSPRNG(nullptr, 0)"));
}

#[test]
fn a_script_error_is_found_between_the_source_and_the_frames() {
    let tail = "node:internal/loader:1228\n  throw err;\n  ^\n\n\
                Error: Cannot find module 'x'\n    at Module._resolve (node:1)\n}\n\
                Node.js v22.0.0\n";
    assert_eq!(telling(tail), Some("Error: Cannot find module 'x'"));
    let tail = "Traceback (most recent call last):\n  File \"s.py\", line 1, in <module>\n\
                \x20   raise ValueError('no')\nValueError: no\n";
    assert_eq!(telling(tail), Some("ValueError: no"));
}

#[test]
fn without_a_failure_word_the_last_line_stands() {
    assert_eq!(
        telling("starting\nkey is not accepted\n\n"),
        Some("key is not accepted")
    );
    assert_eq!(telling("  only indented\n"), Some("only indented"));
    assert_eq!(telling(" \n\n"), None);
}
