//! Windows-only: these need real processes and a Windows kernel.

use std::{
    fs, io,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use super::{Job, adopt, adopt_with, jobs, kill_tree, release};

/// Starts a child that starts a long-lived grandchild and records its pid.
/// `contain` runs right after spawn, before the grandchild exists, as the
/// runner's spawn sites do. Returns the child, what `contain` returned, and
/// the grandchild's pid.
fn spawn_tree(dir: &std::path::Path, contain: impl FnOnce(&Child) -> bool) -> (Child, bool, u32) {
    let pid_file = dir.join("grandchild.pid");
    let script = format!(
        "$p = Start-Process -PassThru -WindowStyle Hidden ping -ArgumentList '-n','120','127.0.0.1'; \
         $p.Id | Out-File -Encoding ascii '{}'; Start-Sleep 120",
        pid_file.display()
    );
    let child = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn powershell");
    let contained = contain(&child);
    (child, contained, wait_for_pid(&pid_file))
}

fn scratch_dir(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!("saya-{tag}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn wait_for_pid(path: &std::path::Path) -> u32 {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if let Ok(text) = fs::read_to_string(path)
            && let Ok(pid) = text.trim().parse()
        {
            return pid;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("grandchild pid was never written");
}

fn process_alive(pid: u32) -> bool {
    let out = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .expect("tasklist");
    String::from_utf8_lossy(&out.stdout).contains(&pid.to_string())
}

fn assert_dies(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if !process_alive(pid) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("process {pid} survived");
}

#[test]
fn stopping_the_job_kills_the_grandchild() {
    let dir = scratch_dir("job");
    let (mut child, adopted, grandchild) = spawn_tree(&dir, adopt);
    assert!(adopted, "the child must be adopted into a job");
    kill_tree(child.id(), |_| panic!("fallback must not run")).expect("kill");
    child.wait().expect("reap");
    assert_dies(grandchild);
}

#[test]
fn dropping_the_job_kills_the_tree() {
    let dir = scratch_dir("job");
    let (mut child, adopted, grandchild) = spawn_tree(&dir, adopt);
    assert!(adopted);
    release(child.id());
    child.wait().expect("reap");
    assert_dies(grandchild);
}

#[test]
fn a_failed_assignment_uses_the_taskkill_fallback() {
    let mut child = Command::new("cmd")
        .args(["/C", "ping -n 120 127.0.0.1"])
        .stdout(Stdio::null())
        .spawn()
        .expect("spawn");
    let adopted = adopt_with(&child, |_: &Job, _: &Child| {
        Err(io::Error::other("injected"))
    });
    assert!(!adopted);
    assert!(!jobs().contains_key(&child.id()), "no job may be recorded");
    let mut called = false;
    kill_tree(child.id(), |pid| {
        called = true;
        let _ = child.kill();
        let _ = pid;
        Ok(())
    })
    .expect("fallback result");
    assert!(called, "the fallback must run without a job");
    child.wait().expect("reap");
}

#[test]
fn a_released_job_leaves_no_registry_entry() {
    let mut child = Command::new("cmd")
        .args(["/C", "exit 0"])
        .stdout(Stdio::null())
        .spawn()
        .expect("spawn");
    adopt(&child);
    child.wait().expect("reap");
    release(child.id());
    assert!(!jobs().contains_key(&child.id()));
}
