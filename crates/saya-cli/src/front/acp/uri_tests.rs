//! The Windows cases run on every OS: the platform is a value.

use super::{Platform, file_uri_path, host_path, unsaved_relative};

const WORK: &str = r"\\?\C:\work";

fn windows(uri: &str) -> Option<String> {
    file_uri_path(uri, Platform::Windows, WORK).ok()
}

#[test]
fn every_windows_drive_form_names_the_same_file() {
    for uri in [
        "file:///C:/work/a.rs",
        "file://localhost/C:/work/a.rs",
        "file://LOCALHOST/C:/work/a.rs",
        "file:///C%3A/work/a.rs",
        "file:///C%3a%5Cwork%5Ca.rs",
        r"file:///C:\work\a.rs",
        "file://C:/work/a.rs",
        r"file://C:\work\a.rs",
        "file://C%3A/work/a.rs",
    ] {
        assert_eq!(windows(uri).as_deref(), Some(r"C:\work\a.rs"), "{uri}");
    }
    assert_eq!(
        windows("file:///c:/My%20Work/a.rs").as_deref(),
        Some(r"c:\My Work\a.rs")
    );
}

#[test]
fn a_uri_that_names_no_drive_file_is_refused() {
    for uri in [
        "https://C:/work/a.rs",
        "file:///work/a.rs",
        "file://C:work/a.rs",
        "file:///%5C%5C%3F%5CC:%5Cwork%5Ca.rs",
        "file:////./pipe/x",
        "file://",
    ] {
        assert_eq!(windows(uri), None, "{uri}");
    }
}

#[test]
fn a_network_path_is_taken_only_on_the_session_folders_own_share() {
    // Resolving any other share would contact that server.
    for uri in ["file://server/share/w/a.rs", "file:////server/share/w/a.rs"] {
        assert_eq!(windows(uri), None, "{uri}");
        let on = |folder| file_uri_path(uri, Platform::Windows, folder).ok();
        for folder in [r"\\?\UNC\Server\Share\w", r"\\server\share"] {
            assert_eq!(on(folder).as_deref(), Some(r"\\server\share\w\a.rs"));
        }
        assert_eq!(on(r"\\?\UNC\server\other"), None);
        assert_eq!(on(r"\\?\UNC\server\share-two"), None);
    }
}

#[test]
fn the_verbatim_folder_an_older_engine_gave_a_host_is_still_read() {
    for uri in [
        r"file://\\?\C:\work\a.rs",
        "file:////?/C:/work/a.rs",
        "file://%5C%5C%3F%5CC:%5Cwork%5Ca.rs",
    ] {
        assert_eq!(windows(uri).as_deref(), Some(r"\\?\C:\work\a.rs"), "{uri}");
    }
    let on = |uri, folder| file_uri_path(uri, Platform::Windows, folder).ok();
    let uri = r"file://\\?\UNC\server\share\w\a.rs";
    for folder in [r"\\?\UNC\Server\Share\w", r"\\server\share"] {
        assert_eq!(
            on(uri, folder).as_deref(),
            Some(r"\\?\UNC\server\share\w\a.rs")
        );
    }
    for folder in [WORK, r"\\?\UNC\server\other"] {
        assert_eq!(on(uri, folder), None, "{folder}");
    }
    for device in [
        r"file://\\?\Volume{1}\a",
        r"file://\\.\C:\a",
        r"file://\\?\C:a",
    ] {
        assert_eq!(windows(device), None, "{device}");
    }
}

#[test]
fn unix_reads_a_uri_as_it_always_has() {
    let unix = |uri| file_uri_path(uri, Platform::Unix, "/work").ok();
    for (uri, path) in [
        ("file:///work/a.rs", "/work/a.rs"),
        ("file://localhost/work/a%20b.rs", "/work/a b.rs"),
        ("file:///C:/work/a.rs", "/C:/work/a.rs"),
        ("file://C:/work/a.rs", "C:/work/a.rs"),
        (r"file:///work/a\b", r"/work/a\b"),
    ] {
        assert_eq!(unix(uri).as_deref(), Some(path), "{uri}");
    }
    assert_eq!(unix("untitled:a"), None);
}

#[test]
fn a_host_is_shown_a_windows_folder_without_the_verbatim_prefix() {
    let shown = |path| host_path(path, Platform::Windows);
    assert_eq!(shown(r"\\?\C:\work"), r"C:\work");
    assert_eq!(shown(r"\\?\UNC\server\share\w"), r"\\server\share\w");
    assert_eq!(shown(r"C:\work"), r"C:\work");
    assert_eq!(shown(r"\\?\Volume{1}\w"), r"\\?\Volume{1}\w");
    assert_eq!(host_path(r"\\?\C:\work", Platform::Unix), r"\\?\C:\work");
}

#[test]
fn an_unsaved_windows_buffer_is_inside_the_folder_it_names() {
    let relative = |stated| unsaved_relative(stated, WORK);
    assert_eq!(relative(r"C:\work\new\a.rs"), Some(r"new\a.rs"));
    assert_eq!(relative(r"c:\Work\a.rs"), Some("a.rs"));
    for stated in [
        r"C:\work",
        r"C:\worker\a.rs",
        r"C:\other\a.rs",
        r"C:\work\..\a.rs",
    ] {
        assert_eq!(relative(stated), None, "{stated}");
    }
}
