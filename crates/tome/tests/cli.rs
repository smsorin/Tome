//! End-to-end tests of the `tome` binary (startup, serving, shutdown).

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};

fn tome() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_tome"));
    cmd.env("RUST_LOG", "info");
    cmd
}

/// Starts the server on a free port; returns the child and its address.
// The caller owns the returned child and waits on it.
#[allow(clippy::zombie_processes)]
fn start(dir: &std::path::Path) -> (Child, String, BufReader<std::process::ChildStderr>) {
    start_with(dir, &[])
}

#[allow(clippy::zombie_processes)]
fn start_with(
    dir: &std::path::Path,
    args: &[&str],
) -> (Child, String, BufReader<std::process::ChildStderr>) {
    let mut child = tome()
        .arg(dir)
        .args(["--port", "0"])
        .args(args)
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
    http_get_with(addr, path, "")
}

/// GET with extra header lines (each ending in `\r\n`).
fn http_get_with(addr: &str, path: &str, headers: &str) -> String {
    let mut stream = TcpStream::connect(addr).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.0\r\nHost: {addr}\r\n{headers}\r\n"
    )
    .unwrap();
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

    // The settings page shows the log.
    let resp = http_get(&addr, "/api/logs");
    assert!(resp.contains("listening on http://"), "{resp}");

    // An edit that's still waiting is committed first.
    let body = r#"{"content":"- x\n","base_version":"","base_content":""}"#;
    let mut stream = TcpStream::connect(&addr).unwrap();
    let head = "Content-Type: application/json\r\nConnection: close";
    let length = body.len();
    write!(
        stream,
        "PUT /api/pages/Zoo HTTP/1.1\r\nHost: {addr}\r\n{head}\r\nContent-Length: {length}\r\n\r\n{body}"
    )
    .unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();
    assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");

    let status = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    assert!(child.wait().unwrap().success());
    let mut rest = String::new();
    stderr.read_to_string(&mut rest).unwrap();
    assert!(rest.contains("shut down"), "{rest}");
    let last = Command::new("jj")
        .args(["log", "--no-graph", "-r", "main", "-T", "description"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(last.stdout, b"tome: pages/Zoo.md\n");
}

#[test]
fn refuses_directory_that_is_not_a_jj_repo() {
    let dir = tempfile::tempdir().unwrap();
    let out = tome().arg(dir.path()).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("jj git init --colocate"), "{stderr}");
}

#[test]
fn reports_port_already_in_use() {
    let dir = common::fixture_repo();
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let out = tome()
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
    let out = tome().args(["/", "--require-mount"]).output().unwrap();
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
    let out = tome().arg(dir.path()).output().unwrap();
    mode(0o755);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("can't write to"), "{stderr}");
    assert!(stderr.contains("--user $(id -u):$(id -g)"), "{stderr}");
}

/// Runs `tome devices ARGS --dir DIR`; returns success, stdout, stderr.
fn devices(dir: &std::path::Path, args: &[&str]) -> (bool, String, String) {
    let out = tome()
        .arg("devices")
        .args(args)
        .arg("--dir")
        .arg(dir)
        .output()
        .unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (out.status.success(), text(&out.stdout), text(&out.stderr))
}

#[test]
fn devices_are_approved_from_the_command_line() {
    let dir = common::fixture_repo();
    let (mut child, addr, mut stderr) = start_with(dir.path(), &["--approve-devices"]);

    let agent = "User-Agent: Phone browser\r\n";
    let page = format!("{agent}Accept: text/html\r\nSec-Fetch-Site: cross-site\r\n");
    http_get_with(&addr, "/tasks?q=secret", &page);
    let resp = http_get_with(&addr, "/api/search?q=secret", agent);
    assert!(resp.starts_with("HTTP/1.0 401"), "{resp}");
    let mut stream = TcpStream::connect(&addr).unwrap();
    write!(
        stream,
        "POST /api/device HTTP/1.0\r\nHost: {addr}\r\n{agent}\
         Content-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}"
    )
    .unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();
    let cookie = resp
        .lines()
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let with_cookie = format!("{agent}Cookie: {cookie}\r\n");
    let resp = http_get_with(&addr, "/api/pages", &with_cookie);
    assert!(resp.starts_with("HTTP/1.0 403"), "{resp}");
    let code = resp.split(r#""code":""#).nth(1).unwrap()[..6].to_owned();

    let (ok, out, _) = devices(dir.path(), &[]);
    assert!(ok);
    assert!(
        out.contains(&format!("  {code}  just now  127.0.0.1  Phone browser")),
        "{out}"
    );

    let (ok, out, err) = devices(dir.path(), &["allow", &code, "--name", "Phone"]);
    assert!(ok, "{err}");
    assert_eq!(out, "Approved Phone. Reload the page on the device.\n");
    let resp = http_get_with(&addr, "/api/pages", &format!("Cookie: {cookie}\r\n"));
    assert!(resp.starts_with("HTTP/1.0 200"), "{resp}");

    let (ok, out, _) = devices(dir.path(), &["list"]);
    assert!(
        ok && out.contains("Approved:\n  Phone  approved just now"),
        "{out}"
    );
    let (ok, out, _) = devices(dir.path(), &["revoke", "Phone"]);
    assert!(ok);
    assert_eq!(out, "Revoked Phone.\n");
    let resp = http_get_with(&addr, "/api/pages", &format!("Cookie: {cookie}\r\n"));
    assert!(resp.starts_with("HTTP/1.0 403"), "{resp}");

    let (ok, _, err) = devices(dir.path(), &["revoke", "Phone"]);
    assert!(!ok);
    assert!(err.contains("no approved device is named"), "{err}");
    child.kill().unwrap();
    child.wait().unwrap();

    // The log tells how a device came without its token, but gives away
    // neither tokens nor searches.
    let mut log = String::new();
    stderr.read_to_string(&mut log).unwrap();
    for (what, path, site) in [
        ("page loaded without a token", "/tasks", "cross-site"),
        ("API request without a token", "/api/search", "unknown"),
        ("new device token issued", "/api/device", "unknown"),
    ] {
        let line = log.lines().find(|l| l.contains(what)).expect(what);
        for part in [path, site, "Phone browser"] {
            assert!(line.contains(part), "{part}: {line}");
        }
    }
    let token = cookie.split('=').nth(1).unwrap();
    assert!(!log.contains(token) && !log.contains("secret"), "{log}");
}

#[test]
fn devices_needs_a_notes_repo() {
    let dir = tempfile::tempdir().unwrap();
    let (ok, _, err) = devices(dir.path(), &[]);
    assert!(!ok);
    assert!(err.contains("jj git init --colocate"), "{err}");
}

#[test]
fn a_mistake_in_the_config_file_is_reported() {
    let dir = common::fixture_repo();
    std::fs::write(dir.path().join(".tome"), "[ai.asistant]\n").unwrap();
    let out = tome().arg(dir.path()).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(".tome line 1: unknown field, expected"),
        "{stderr}"
    );
}

#[test]
fn a_missing_api_key_does_not_stop_the_server() {
    let dir = common::fixture_repo();
    let config = "[ai.assistant]\nprovider = \"claude\"\n";
    std::fs::write(dir.path().join(".tome"), config).unwrap();
    // The port is taken, so the server gets past the config and exits.
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let out = tome()
        .env_remove("ANTHROPIC_API_KEY")
        .arg(dir.path())
        .args(["--port", &port])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("ANTHROPIC_API_KEY isn't set"), "{stderr}");
    assert!(stderr.contains("binding 127.0.0.1"), "{stderr}");
}

#[test]
fn settings_from_when_it_was_called_tracker_still_apply() {
    let dir = common::fixture_repo();
    std::fs::write(dir.path().join(".tracker"), "[ai.asistant]\n").unwrap();
    // The port is taken, so the server exits even if it misses the settings.
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let out = tome()
        .arg(dir.path())
        .args(["--port", &port])
        .output()
        .unwrap();
    // The mistake shows that they're read, under their new name.
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains(".tome line 1: unknown field"), "{stderr}");
    assert!(!dir.path().join(".tracker").exists());
}
