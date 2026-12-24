//! End-to-end tests of the `tracker` binary (startup, serving, shutdown).

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};

fn tracker() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_tracker"));
    cmd.env("RUST_LOG", "info");
    cmd
}

/// Starts the server on a free port; returns the child and its address.
// The caller owns the returned child and waits on it.
#[allow(clippy::zombie_processes)]
fn start(dir: &std::path::Path) -> (Child, String, BufReader<std::process::ChildStderr>) {
    let mut child = tracker()
        .arg(dir)
        .args(["--port", "0"])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stderr = BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    loop {
        line.clear();
        if stderr.read_line(&mut line).unwrap() == 0 {
            let status = child.wait().unwrap();
            panic!("server exited early: {status}");
        }
        if let Some(addr) = line.split("listening on http://").nth(1) {
            return (child, addr.trim().to_owned(), stderr);
        }
    }
}

fn http_get(addr: &str, path: &str) -> String {
    let mut stream = TcpStream::connect(addr).unwrap();
    write!(stream, "GET {path} HTTP/1.0\r\nHost: {addr}\r\n\r\n").unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();
    resp
}

#[test]
fn serves_and_shuts_down_on_sigterm() {
    let dir = common::fixture_repo();
    let (mut child, addr, mut stderr) = start(dir.path());
    assert!(addr.starts_with("127.0.0.1:"), "{addr}");

    let resp = http_get(&addr, "/api/health");
    assert!(resp.starts_with("HTTP/1.0 200"), "{resp}");
    assert!(resp.ends_with(r#"{"status":"ok"}"#), "{resp}");

    let status = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    assert!(child.wait().unwrap().success());
    let mut rest = String::new();
    stderr.read_to_string(&mut rest).unwrap();
    assert!(rest.contains("shut down"), "{rest}");
}

#[test]
fn refuses_directory_that_is_not_a_jj_repo() {
    let dir = tempfile::tempdir().unwrap();
    let out = tracker().arg(dir.path()).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("jj git init --colocate"), "{stderr}");
}

#[test]
fn reports_port_already_in_use() {
    let dir = common::fixture_repo();
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let out = tracker()
        .arg(dir.path())
        .args(["--port", &port])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(&format!("binding 127.0.0.1:{port}")),
        "{stderr}"
    );
}

#[test]
fn require_mount_refuses_a_directory_on_the_root_filesystem() {
    // Temp dirs may be on their own tmpfs, so check `/` itself: the deepest
    // mount containing it is always the root filesystem.
    let out = tracker().args(["/", "--require-mount"]).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("/ is not a mounted volume"), "{stderr}");
    assert!(stderr.contains("-v /path/to/notes:/notes"), "{stderr}");
}

#[test]
fn refuses_a_repo_it_cannot_write_to() {
    use std::os::unix::fs::PermissionsExt;
    let dir = common::fixture_repo();
    let jj = dir.path().join(".jj");
    let mode = |m| std::fs::set_permissions(&jj, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o555);
    let out = tracker().arg(dir.path()).output().unwrap();
    mode(0o755);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("can't write to"), "{stderr}");
    assert!(stderr.contains("--user $(id -u):$(id -g)"), "{stderr}");
}
