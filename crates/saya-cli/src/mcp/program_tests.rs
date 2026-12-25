//! The lookup against folders made for it.

use std::path::{Path, PathBuf};

use super::{Search, resolve, startable};

struct Folder(PathBuf);

impl Folder {
    fn new(label: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name = format!("saya-program-{label}-{}-{next}", std::process::id());
        let path = std::env::temp_dir().canonicalize().unwrap().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// A file the system would start.
    fn program(&self, name: &str) -> PathBuf {
        let file = self.0.join(name);
        std::fs::write(&file, "#!/bin/sh\n").unwrap();
        mode(&file, 0o755);
        file
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn mode(path: &Path, bits: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(bits)).unwrap();
    }
    #[cfg(not(unix))]
    let _ = (path, bits);
}

fn on(dirs: &[&Path], windows: bool) -> Search {
    Search {
        path: Some(std::env::join_paths(dirs).unwrap()),
        extensions: windows.then(|| startable(None)),
    }
}

#[test]
fn a_program_named_by_its_path_brings_its_folder_once() {
    let bin = Folder::new("bin");
    let other = Folder::new("other");
    let npx = bin.program("npx");
    let command = npx.to_str().unwrap();
    let program = resolve(command, &other.0, &on(&[&other.0], false));
    assert_eq!(program.found_at.as_deref(), Some(npx.as_path()));
    assert_eq!(program.adds.as_deref(), Some(bin.0.as_path()));
    let path: Vec<PathBuf> = std::env::split_paths(&program.path.unwrap()).collect();
    assert_eq!(path, [bin.0.clone(), other.0.clone()]);
    // Already there: nothing changes.
    let search = on(&[&other.0, &bin.0], false);
    let program = resolve(command, &other.0, &search);
    assert!(program.adds.is_none());
    assert_eq!(program.path, search.path);
}

#[test]
fn a_bare_name_is_found_and_the_path_is_left_as_it_is() {
    let bin = Folder::new("bare");
    let npx = bin.program("npx");
    let search = on(&[&bin.0], false);
    let program = resolve("npx", &bin.0, &search);
    assert_eq!(program.found_at.as_deref(), Some(npx.as_path()));
    assert_eq!(program.run, "npx");
    assert!(program.adds.is_none());
    assert!(resolve("absent", &bin.0, &search).found_at.is_none());
}

#[test]
fn a_missing_file_or_a_relative_command_adds_nothing() {
    let bin = Folder::new("relative");
    bin.program("server");
    let search = on(&[], false);
    let missing = bin.0.join("absent");
    let program = resolve(missing.to_str().unwrap(), &bin.0, &search);
    assert!(program.found_at.is_none() && program.adds.is_none());
    let program = resolve("./server", &bin.0, &search);
    assert!(
        program.found_at.is_some(),
        "found from the folder it starts in"
    );
    assert!(program.adds.is_none());
    assert_eq!(program.run, "./server");
}

#[cfg(unix)]
#[test]
fn a_folder_anyone_may_write_adds_nothing_and_a_plain_file_is_not_a_program() {
    let open = Folder::new("open");
    let server = open.program("server");
    mode(&open.0, 0o777);
    let program = resolve(server.to_str().unwrap(), &open.0, &on(&[], false));
    assert!(program.found_at.is_some() && program.adds.is_none());
    mode(&open.0, 0o700);
    mode(&server, 0o600);
    let program = resolve(server.to_str().unwrap(), &open.0, &on(&[], false));
    assert!(program.found_at.is_none());
}

#[test]
fn where_names_take_extensions_the_file_that_will_run_is_named() {
    let bin = Folder::new("windows");
    let npx = bin.program("npx.cmd");
    bin.program("node.exe");
    let search = on(&[&bin.0], true);
    let program = resolve("npx", &bin.0, &search);
    assert_eq!(program.found_at.as_deref(), Some(npx.as_path()));
    assert_eq!(program.run, npx.as_os_str());
    assert_eq!(
        resolve("npx.cmd", &bin.0, &search).found_at,
        Some(npx.clone())
    );
    // By its path without the extension, with its folder for `node`.
    let other = Folder::new("windows-other");
    let named = bin.0.join("npx");
    let program = resolve(named.to_str().unwrap(), &other.0, &on(&[&other.0], true));
    assert_eq!(program.run, npx.as_os_str());
    assert_eq!(program.adds.as_deref(), Some(bin.0.as_path()));
}

#[test]
fn the_extensions_are_the_systems_cut_to_what_can_be_started() {
    assert_eq!(startable(Some(".PS1;.CMD;.EXE")), [".cmd", ".exe"]);
    assert_eq!(startable(None), [".com", ".exe", ".bat", ".cmd"]);
    assert_eq!(startable(Some(".js")), [".com", ".exe", ".bat", ".cmd"]);
}
