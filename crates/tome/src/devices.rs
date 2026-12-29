//! Device approval (`--approve-devices`, D-034).
//!
//! Every browser gets a random 256-bit token in a cookie, when the app asks
//! for one. The API answers
//! only tokens that were approved on the server with
//! `tome devices allow CODE --name NAME`, where CODE is the short code the
//! denied device shows. Codes are temporary (an hour); the token is the
//! credential and is never shown anywhere.
//!
//! State lives in `.jj/tome/` of the notes repo, so it survives restarts
//! and container rebuilds, and jj never snapshots it. Each file has one
//! writer: `devices.json` (approved devices) is written by the CLI and
//! re-read by the server when it changes; `pending.json` (waiting codes) is
//! written by the server and read by the CLI. Only SHA-256 hashes of tokens
//! are stored, so a backup of the notes holds nothing to log in with.

use std::collections::HashSet;
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};

/// Name of the cookie holding the device token. The project's former name:
/// with another one, approved devices would have to be approved again (D-067).
pub const COOKIE: &str = "tracker_device";
/// How long a code can be approved, in seconds, counted from its first request.
pub const CODE_TTL: i64 = 3600;
/// Waiting codes kept at most; older ones are dropped first.
pub const MAX_PENDING: usize = 20;
const CODE_LEN: usize = 6;
// No 0/O, 1/I/L or U: easy to read off a phone and type.
const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTVWXYZ23456789";
const TOKEN_BYTES: usize = 32;
const MAX_AGENT: usize = 200;

/// An approved device (`devices.json`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Allowed {
    pub name: String,
    /// SHA-256 of the device token, hex.
    pub hash: String,
    /// Unix seconds.
    pub added: i64,
}

/// A device waiting for approval (`pending.json`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Pending {
    pub code: String,
    pub hash: String,
    /// Unix seconds of its first denied request.
    pub seen: i64,
    /// Client address, as far as the server can tell (informational).
    pub client: String,
    pub agent: String,
}

/// The outcome of checking a request's token.
#[derive(Debug, PartialEq)]
pub enum Access {
    Allowed,
    Denied { code: String },
}

/// A new random device token (64 hex digits).
pub fn new_token() -> String {
    let mut bytes = [0u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes).expect("the OS random number generator works");
    hex(&bytes)
}

/// Whether `token` looks like one `new_token` made.
pub fn valid_token(token: &str) -> bool {
    token.len() == TOKEN_BYTES * 2
        && token
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Browsers can send anything as their name, so only the start is kept.
pub fn short_agent(agent: &str) -> String {
    agent.chars().take(MAX_AGENT).collect()
}

fn hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn new_code() -> String {
    let mut bytes = [0u8; CODE_LEN];
    getrandom::fill(&mut bytes).expect("the OS random number generator works");
    // The modulo bias (256 % 30) is irrelevant for a one-hour code.
    bytes
        .iter()
        .map(|b| char::from(CODE_ALPHABET[usize::from(*b) % CODE_ALPHABET.len()]))
        .collect()
}

fn state_dir(root: &Path) -> PathBuf {
    root.join(".jj").join("tome")
}

const DEVICES_FILE: &str = "devices.json";
const PENDING_FILE: &str = "pending.json";

/// Reads a JSON list; a missing file is an empty list.
fn read_list<T: DeserializeOwned>(path: &Path) -> anyhow::Result<Vec<T>> {
    match std::fs::read(path) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).with_context(|| format!("reading {}", path.display()))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(anyhow::Error::from(e).context(format!("reading {}", path.display()))),
    }
}

/// Replaces `path` atomically (temp file in the same directory, then rename).
fn write_list<T: Serialize>(path: &Path, list: &[T]) -> io::Result<()> {
    let dir = path.parent().expect("state files are in a directory");
    std::fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&mut tmp, list)?;
    tmp.write_all(b"\n")?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// Lets one command at a time change `devices.json`, until it's dropped.
/// Otherwise, of two devices approved at once, one could get lost.
fn lock(root: &Path) -> anyhow::Result<std::fs::File> {
    let dir = state_dir(root);
    let path = dir.join("devices.lock");
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::File::create(&path))
        .and_then(|file| file.lock().map(|()| file))
        .with_context(|| format!("locking {}", path.display()))
}

/// The server's view: approved hashes (re-read when the file changes) and
/// the codes it handed out.
pub struct Devices {
    dir: PathBuf,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    allowed: HashSet<String>,
    /// Identifies the `devices.json` that `allowed` was read from.
    stamp: Option<(u64, i64, i64)>,
    pending: Vec<Pending>,
}

impl Devices {
    /// Opens the store of the repo at `root`. Codes from an earlier run are
    /// dropped: their devices get new ones on their next request.
    pub fn open(root: &Path) -> anyhow::Result<Self> {
        let devices = Self {
            dir: state_dir(root),
            state: Mutex::new(State::default()),
        };
        write_list::<Pending>(&devices.dir.join(PENDING_FILE), &[])
            .with_context(|| format!("writing {}", devices.dir.display()))?;
        devices.reload(&mut devices.state.lock().expect("devices lock poisoned"))?;
        Ok(devices)
    }

    /// Re-reads `devices.json` if it changed since the last read.
    fn reload(&self, state: &mut State) -> anyhow::Result<()> {
        let path = self.dir.join(DEVICES_FILE);
        let stamp = match std::fs::metadata(&path) {
            Ok(m) => Some((m.ino(), m.mtime(), m.mtime_nsec())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => {
                return Err(anyhow::Error::from(e).context(format!("reading {}", path.display())));
            }
        };
        if stamp != state.stamp {
            let list: Vec<Allowed> = read_list(&path)?;
            state.allowed = list.into_iter().map(|d| d.hash).collect();
            state.stamp = stamp;
        }
        Ok(())
    }

    /// Whether `token` may use the API at `now` (Unix seconds). A denied
    /// token gets a code, the same one on every request until it expires.
    pub fn check(
        &self,
        token: &str,
        client: &str,
        agent: &str,
        now: i64,
    ) -> anyhow::Result<Access> {
        let hash = hash(token);
        let mut state = self.state.lock().expect("devices lock poisoned");
        self.reload(&mut state)?;
        let before = state.pending.len();
        let allowed = state.allowed.contains(&hash);
        state
            .pending
            .retain(|p| now - p.seen < CODE_TTL && !(allowed && p.hash == hash));
        let mut changed = state.pending.len() != before;

        let access = if allowed {
            Access::Allowed
        } else if let Some(p) = state.pending.iter().find(|p| p.hash == hash) {
            Access::Denied {
                code: p.code.clone(),
            }
        } else {
            let code = loop {
                let code = new_code();
                if !state.pending.iter().any(|p| p.code == code) {
                    break code;
                }
            };
            if state.pending.len() >= MAX_PENDING {
                state.pending.remove(0);
            }
            state.pending.push(Pending {
                code: code.clone(),
                hash,
                seen: now,
                client: client.to_owned(),
                agent: short_agent(agent),
            });
            changed = true;
            Access::Denied { code }
        };
        if changed {
            write_list(&self.dir.join(PENDING_FILE), &state.pending)
                .with_context(|| format!("writing {}", self.dir.display()))?;
        }
        Ok(access)
    }
}

/// "just now", "5 min ago", "3 h ago", "2 days ago".
fn ago(secs: i64) -> String {
    if secs < 60 {
        "just now".to_owned()
    } else if secs < 3600 {
        format!("{} min ago", secs / 60)
    } else if secs < 86400 {
        format!("{} h ago", secs / 3600)
    } else if secs < 2 * 86400 {
        "1 day ago".to_owned()
    } else {
        format!("{} days ago", secs / 86400)
    }
}

fn waiting(root: &Path, allowed: &[Allowed], now: i64) -> anyhow::Result<Vec<Pending>> {
    let pending: Vec<Pending> = read_list(&state_dir(root).join(PENDING_FILE))?;
    Ok(pending
        .into_iter()
        .filter(|p| now - p.seen < CODE_TTL && !allowed.iter().any(|a| a.hash == p.hash))
        .collect())
}

/// `tome devices`: the devices waiting for approval, then approved ones.
pub fn list(root: &Path, now: i64, out: &mut dyn Write) -> anyhow::Result<()> {
    let allowed: Vec<Allowed> = read_list(&state_dir(root).join(DEVICES_FILE))?;
    let pending = waiting(root, &allowed, now)?;
    if pending.is_empty() {
        writeln!(out, "No devices are waiting for approval.")?;
    } else {
        writeln!(
            out,
            "Waiting for approval (codes expire an hour after they're shown):"
        )?;
        for p in &pending {
            let when = ago(now - p.seen);
            writeln!(out, "  {}  {when}  {}  {}", p.code, p.client, p.agent)?;
        }
        writeln!(out, "Approve one with: tome devices allow CODE --name NAME")?;
    }
    if allowed.is_empty() {
        writeln!(out, "No devices are approved yet.")?;
    } else {
        writeln!(out, "Approved:")?;
        let width = allowed
            .iter()
            .map(|a| a.name.chars().count())
            .max()
            .unwrap_or(0);
        for a in &allowed {
            let when = ago(now - a.added);
            writeln!(out, "  {:width$}  approved {when}", a.name)?;
        }
    }
    Ok(())
}

/// `tome devices allow CODE --name NAME`.
pub fn allow(root: &Path, code: &str, name: &str, now: i64) -> anyhow::Result<()> {
    let name = name.trim();
    if name.is_empty() {
        bail!("the device needs a name, e.g. --name Phone");
    }
    let _lock = lock(root)?;
    let path = state_dir(root).join(DEVICES_FILE);
    let mut allowed: Vec<Allowed> = read_list(&path)?;
    if allowed.iter().any(|a| a.name.eq_ignore_ascii_case(name)) {
        bail!("a device named {name:?} is already approved; pick another name, or revoke it first");
    }
    let code = code.trim().to_ascii_uppercase();
    let Some(p) = waiting(root, &allowed, now)?
        .into_iter()
        .find(|p| p.code == code)
    else {
        bail!(
            "no device is waiting with code {code}. Codes expire after an hour: \
             reload the page on the device for a new one, and see `tome devices`"
        );
    };
    allowed.push(Allowed {
        name: name.to_owned(),
        hash: p.hash,
        added: now,
    });
    write_list(&path, &allowed).with_context(|| format!("writing {}", path.display()))
}

/// `tome devices revoke NAME`.
pub fn revoke(root: &Path, name: &str) -> anyhow::Result<()> {
    let _lock = lock(root)?;
    let path = state_dir(root).join(DEVICES_FILE);
    let mut allowed: Vec<Allowed> = read_list(&path)?;
    let before = allowed.len();
    allowed.retain(|a| !a.name.eq_ignore_ascii_case(name.trim()));
    if allowed.len() == before {
        bail!("no approved device is named {name:?}; see `tome devices`");
    }
    write_list(&path, &allowed).with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_798_000_000;

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".jj")).unwrap();
        dir
    }

    fn listing(root: &Path, now: i64) -> String {
        let mut out = Vec::new();
        list(root, now, &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    fn denied_code(access: Access) -> String {
        match access {
            Access::Denied { code } => code,
            Access::Allowed => panic!("expected a denial"),
        }
    }

    #[test]
    fn tokens_are_long_random_hex() {
        let (a, b) = (new_token(), new_token());
        assert_ne!(a, b);
        assert!(valid_token(&a), "{a}");
        assert!(!valid_token(&a[1..]));
        assert!(!valid_token(&a.to_uppercase()));
        assert!(!valid_token(""));
    }

    #[test]
    fn codes_are_short_and_readable() {
        let code = new_code();
        assert_eq!(code.len(), CODE_LEN);
        assert!(code.bytes().all(|b| CODE_ALPHABET.contains(&b)), "{code}");
    }

    #[test]
    fn approval_flow() {
        let dir = repo();
        let devices = Devices::open(dir.path()).unwrap();
        let token = new_token();

        // Denied, with the same code on every request.
        let code = denied_code(
            devices
                .check(&token, "192.168.1.37", "Phone browser", NOW)
                .unwrap(),
        );
        assert_eq!(
            devices
                .check(&token, "192.168.1.37", "Phone browser", NOW + 5)
                .unwrap(),
            Access::Denied { code: code.clone() }
        );
        let other = denied_code(
            devices
                .check(&new_token(), "10.0.0.2", "Guest", NOW)
                .unwrap(),
        );
        assert_ne!(code, other);

        let shown = listing(dir.path(), NOW + 120);
        assert!(
            shown.contains(&format!("  {code}  2 min ago  192.168.1.37  Phone browser")),
            "{shown}"
        );
        assert!(shown.contains("No devices are approved yet."), "{shown}");

        allow(
            dir.path(),
            &format!(" {} ", code.to_lowercase()),
            " Phone ",
            NOW + 130,
        )
        .unwrap();
        assert_eq!(
            devices.check(&token, "x", "y", NOW + 140).unwrap(),
            Access::Allowed
        );
        let shown = listing(dir.path(), NOW + 200);
        assert!(
            shown.contains("Approved:\n  Phone  approved 1 min ago"),
            "{shown}"
        );
        assert!(!shown.contains(&code), "{shown}");
        assert!(shown.contains(&other), "{shown}");
        // The server dropped the used code.
        let pending: Vec<Pending> = read_list(&state_dir(dir.path()).join(PENDING_FILE)).unwrap();
        assert_eq!(pending.len(), 1);

        // Only the hash is stored.
        let stored = std::fs::read_to_string(state_dir(dir.path()).join(DEVICES_FILE)).unwrap();
        assert!(!stored.contains(&token));
        assert!(stored.contains(&hash(&token)));

        revoke(dir.path(), "phone").unwrap();
        let again = denied_code(devices.check(&token, "x", "y", NOW + 300).unwrap());
        assert_ne!(again, code);
    }

    #[test]
    fn devices_approved_at_the_same_time_are_all_kept() {
        let dir = repo();
        let devices = Devices::open(dir.path()).unwrap();
        std::thread::scope(|s| {
            for i in 0..MAX_PENDING {
                let code = denied_code(devices.check(&new_token(), "", "", NOW).unwrap());
                let root = dir.path();
                s.spawn(move || allow(root, &code, &format!("d{i}"), NOW).unwrap());
            }
        });
        let allowed: Vec<Allowed> = read_list(&state_dir(dir.path()).join(DEVICES_FILE)).unwrap();
        assert_eq!(allowed.len(), MAX_PENDING);
    }

    #[test]
    fn approvals_survive_a_restart_but_codes_do_not() {
        let dir = repo();
        let devices = Devices::open(dir.path()).unwrap();
        let (approved, waiting) = (new_token(), new_token());
        let code = denied_code(devices.check(&approved, "", "", NOW).unwrap());
        devices.check(&waiting, "", "", NOW).unwrap();
        allow(dir.path(), &code, "Laptop", NOW).unwrap();

        let devices = Devices::open(dir.path()).unwrap();
        assert_eq!(
            devices.check(&approved, "", "", NOW).unwrap(),
            Access::Allowed
        );
        assert!(listing(dir.path(), NOW).contains("No devices are waiting"));
    }

    #[test]
    fn codes_expire() {
        let dir = repo();
        let devices = Devices::open(dir.path()).unwrap();
        let token = new_token();
        let code = denied_code(devices.check(&token, "", "", NOW).unwrap());
        assert!(listing(dir.path(), NOW + CODE_TTL).contains("No devices are waiting"));
        let err = allow(dir.path(), &code, "Phone", NOW + CODE_TTL).unwrap_err();
        assert!(
            err.to_string().contains("reload the page on the device"),
            "{err}"
        );
        let fresh = denied_code(devices.check(&token, "", "", NOW + CODE_TTL).unwrap());
        assert_ne!(fresh, code);
    }

    #[test]
    fn keeps_only_the_newest_codes() {
        let dir = repo();
        let devices = Devices::open(dir.path()).unwrap();
        let first = denied_code(devices.check(&new_token(), "", "", NOW).unwrap());
        for _ in 0..MAX_PENDING {
            devices.check(&new_token(), "", "", NOW).unwrap();
        }
        let pending: Vec<Pending> = read_list(&state_dir(dir.path()).join(PENDING_FILE)).unwrap();
        assert_eq!(pending.len(), MAX_PENDING);
        assert!(!pending.iter().any(|p| p.code == first));
    }

    #[test]
    fn long_user_agents_are_cut() {
        let dir = repo();
        let devices = Devices::open(dir.path()).unwrap();
        devices
            .check(&new_token(), "", &"x".repeat(500), NOW)
            .unwrap();
        let pending: Vec<Pending> = read_list(&state_dir(dir.path()).join(PENDING_FILE)).unwrap();
        assert_eq!(pending[0].agent.len(), MAX_AGENT);
    }

    #[test]
    fn allow_needs_a_fresh_unique_name() {
        let dir = repo();
        let devices = Devices::open(dir.path()).unwrap();
        let a = denied_code(devices.check(&new_token(), "", "", NOW).unwrap());
        let b = denied_code(devices.check(&new_token(), "", "", NOW).unwrap());
        let err = allow(dir.path(), &a, "  ", NOW).unwrap_err();
        assert!(err.to_string().contains("--name Phone"), "{err}");
        allow(dir.path(), &a, "Phone", NOW).unwrap();
        let err = allow(dir.path(), &b, "PHONE", NOW).unwrap_err();
        assert!(err.to_string().contains("already approved"), "{err}");
        // A code can't be used twice.
        let err = allow(dir.path(), &a, "Tablet", NOW).unwrap_err();
        assert!(err.to_string().contains("no device is waiting"), "{err}");
    }

    #[test]
    fn revoke_unknown_name() {
        let dir = repo();
        let err = revoke(dir.path(), "Phone").unwrap_err();
        assert!(
            err.to_string()
                .contains("no approved device is named \"Phone\""),
            "{err}"
        );
    }

    #[test]
    fn ages() {
        assert_eq!(ago(59), "just now");
        assert_eq!(ago(150), "2 min ago");
        assert_eq!(ago(7300), "2 h ago");
        assert_eq!(ago(90_000), "1 day ago");
        assert_eq!(ago(3 * 86400), "3 days ago");
    }

    #[test]
    fn broken_or_unreadable_state_is_an_error() {
        let dir = repo();
        let state = state_dir(dir.path());
        std::fs::create_dir(&state).unwrap();
        std::fs::write(state.join(DEVICES_FILE), "not json").unwrap();
        let err = Devices::open(dir.path()).err().unwrap();
        assert!(format!("{err:#}").contains("devices.json"), "{err:#}");
        assert!(format!("{:#}", revoke(dir.path(), "x").unwrap_err()).contains("devices.json"));

        // A directory where the file should be: reading it fails.
        std::fs::remove_file(state.join(DEVICES_FILE)).unwrap();
        std::fs::create_dir(state.join(DEVICES_FILE)).unwrap();
        let mut out = Vec::new();
        assert!(list(dir.path(), NOW, &mut out).is_err());
    }

    #[test]
    fn unwritable_state_is_an_error() {
        use std::os::unix::fs::PermissionsExt;
        let dir = repo();
        let devices = Devices::open(dir.path()).unwrap();
        let state = state_dir(dir.path());
        let mode =
            |m| std::fs::set_permissions(&state, std::fs::Permissions::from_mode(m)).unwrap();
        mode(0o555);
        let checked = devices.check(&new_token(), "", "", NOW);
        let opened = Devices::open(dir.path());
        mode(0o755);
        assert!(format!("{:#}", checked.unwrap_err()).contains("writing"));
        assert!(opened.is_err());
    }

    #[test]
    fn unreadable_devices_file_fails_checks() {
        use std::os::unix::fs::PermissionsExt;
        let dir = repo();
        let devices = Devices::open(dir.path()).unwrap();
        let state = state_dir(dir.path());
        std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o000)).unwrap();
        let checked = devices.check(&new_token(), "", "", NOW);
        std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(format!("{:#}", checked.unwrap_err()).contains("devices.json"));
    }
}
