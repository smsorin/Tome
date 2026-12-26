//! Thin wrapper around the `jj` CLI.
//!
//! Reads versions and commits the working copy (see
//! `documents/offline-and-sync.md`).

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("`jj` executable not found; install Jujutsu (https://jj-vcs.github.io/jj/)")]
    JjNotFound,
    #[error("{0} is not the root of a jj repository; initialise it with `jj git init --colocate`")]
    NotARepo(PathBuf),
    #[error("unknown version {0}")]
    UnknownVersion(String),
    #[error("jj {args}: {stderr}")]
    Command { args: String, stderr: String },
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

/// A jj repository whose workspace root is the graph directory.
#[derive(Debug, Clone)]
pub struct Repo {
    root: PathBuf,
}

impl Repo {
    /// Opens `dir` as a jj repo. `dir` must be the workspace root itself, not a
    /// subdirectory of some enclosing repo.
    pub fn open(dir: impl AsRef<Path>) -> Result<Self> {
        let dir = dir.as_ref().canonicalize()?;
        let root = match run_jj(&dir, &["root"]) {
            Ok(out) => PathBuf::from(out.trim()).canonicalize()?,
            Err(Error::Command { .. }) => return Err(Error::NotARepo(dir)),
            Err(e) => return Err(e),
        };
        if root != dir {
            return Err(Error::NotARepo(dir));
        }
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Commit id of the working-copy commit (snapshots the working copy first).
    pub fn current_version(&self) -> Result<String> {
        run_jj(
            &self.root,
            &["log", "--no-graph", "-r", "@", "-T", "commit_id"],
        )
        .map(|s| s.trim().to_owned())
    }

    /// Commits everything in the working copy with `message`, and starts a new
    /// commit. A description the user gave it already stays, before `message`.
    /// False if there was nothing to commit.
    pub fn commit(&self, message: &str) -> Result<bool> {
        let template = r#"if(empty, "empty", "full") ++ description"#;
        let now = run_jj(
            &self.root,
            &["log", "--no-graph", "-r", "@", "-T", template],
        )?;
        let Some(described) = now.strip_prefix("full") else {
            return Ok(false);
        };
        let message = match described.trim_end() {
            "" => message.to_owned(),
            text => format!("{text}\n\n{message}"),
        };
        run_jj(&self.root, &["commit", "--quiet", "-m", &message])?;
        Ok(true)
    }

    /// Drops every change since the last commit.
    pub fn restore(&self) -> Result<()> {
        run_jj(&self.root, &["restore", "--quiet"]).map(drop)
    }

    /// When the last commit was made, as Unix time. `None` before the first one.
    pub fn last_commit_time(&self) -> Result<Option<i64>> {
        let template = r#"committer.timestamp().utc().format("%s") ++ "\n""#;
        // As it's only looked at, no need to look for changes first.
        let args = ["log", "--ignore-working-copy", "--no-graph"];
        let args = [&args[..], &["-n", "1", "-r", "@- ~ root()", "-T", template]].concat();
        Ok(run_jj(&self.root, &args)?.trim().parse().ok())
    }

    /// Moves the bookmark `name` to the last commit, but only forwards; creates
    /// it if needed.
    pub fn advance_bookmark(&self, name: &str) -> Result<()> {
        run_jj(
            &self.root,
            &["bookmark", "set", "--quiet", name, "-r", "@-"],
        )
        .map(drop)
    }

    /// Content of `path` (relative to the root, `/`-separated) at commit
    /// `version`, or `None` if the file didn't exist there. Old working-copy
    /// commits stay readable by id after being rewritten, and reading them
    /// doesn't make them visible again.
    pub fn file_at(&self, version: &str, path: &str) -> Result<Option<String>> {
        if version.is_empty() || !version.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(Error::UnknownVersion(version.to_owned()));
        }
        let fileset = format!("root-file:{}", quote(path));
        match run_jj(&self.root, &["file", "show", "-r", version, "--", &fileset]) {
            Ok(content) => Ok(Some(content)),
            Err(Error::Command { stderr, .. }) if stderr.contains("No such path") => Ok(None),
            Err(Error::Command { stderr, .. }) if stderr.contains("doesn't exist") => {
                Err(Error::UnknownVersion(version.to_owned()))
            }
            Err(e) => Err(e),
        }
    }
}

/// A jj string literal (for filesets/revsets).
fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn run_jj(cwd: &Path, args: &[&str]) -> Result<String> {
    run("jj", cwd, args)
}

fn run(program: &str, cwd: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new(program)
        .args(["--color", "never"])
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Error::JjNotFound,
            _ => Error::Io(e),
        })?;
    if !output.status.success() {
        return Err(Error::Command {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init_repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        run_jj(dir.path(), &["git", "init", "--colocate"]).unwrap();
        dir
    }

    #[test]
    fn opens_repo_root() {
        let dir = init_repo();
        let repo = Repo::open(dir.path()).unwrap();
        assert_eq!(repo.current_version().unwrap().len(), 40);
    }

    #[test]
    fn root_is_canonical() {
        let dir = init_repo();
        let repo = Repo::open(dir.path()).unwrap();
        assert_eq!(repo.root(), dir.path().canonicalize().unwrap());
    }

    #[test]
    fn reads_files_at_old_versions() {
        let dir = init_repo();
        let repo = Repo::open(dir.path()).unwrap();
        let name = "Q%26A \"odd\"\\name.md";
        std::fs::write(dir.path().join(name), "one\n").unwrap();
        let v1 = repo.current_version().unwrap();
        std::fs::write(dir.path().join(name), "two\n").unwrap();
        let v2 = repo.current_version().unwrap();
        assert_ne!(v1, v2);
        // v1 is now a hidden predecessor of @, still readable.
        assert_eq!(repo.file_at(&v1, name).unwrap().as_deref(), Some("one\n"));
        assert_eq!(repo.file_at(&v2, name).unwrap().as_deref(), Some("two\n"));
        assert_eq!(repo.file_at(&v1, "missing.md").unwrap(), None);
        // Reading didn't resurrect v1: only @ and root are visible.
        let visible = run_jj(
            dir.path(),
            &[
                "log",
                "--no-graph",
                "-r",
                "all()",
                "-T",
                "commit_id ++ \"\\n\"",
            ],
        )
        .unwrap();
        assert_eq!(visible.lines().count(), 2, "{visible}");
    }

    #[test]
    fn knows_and_returns_to_the_last_commit() {
        let dir = init_repo();
        let repo = Repo::open(dir.path()).unwrap();
        assert_eq!(repo.last_commit_time().unwrap(), None);
        std::fs::write(dir.path().join("a.md"), "one\n").unwrap();
        assert!(repo.commit("first").unwrap());
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64;
        let time = repo.last_commit_time().unwrap().unwrap();
        assert!((now - 60..=now).contains(&time), "{time}");

        std::fs::write(dir.path().join("a.md"), "two\n").unwrap();
        std::fs::write(dir.path().join("b.md"), "new\n").unwrap();
        repo.restore().unwrap();
        let text = std::fs::read_to_string(dir.path().join("a.md")).unwrap();
        assert_eq!(text, "one\n");
        assert!(!dir.path().join("b.md").exists());
    }

    #[test]
    fn unknown_versions() {
        let dir = init_repo();
        let repo = Repo::open(dir.path()).unwrap();
        for bad in ["", "not-hex", "@", "deadbeef"] {
            let err = repo.file_at(bad, "x.md").unwrap_err();
            assert!(matches!(err, Error::UnknownVersion(_)), "{bad}: {err:?}");
        }
        assert_eq!(
            Error::UnknownVersion("ab".into()).to_string(),
            "unknown version ab"
        );
    }

    #[test]
    fn other_file_show_errors_pass_through() {
        let dir = init_repo();
        let repo = Repo::open(dir.path()).unwrap();
        let v = repo.current_version().unwrap();
        std::fs::remove_dir_all(dir.path().join(".jj")).unwrap();
        assert!(matches!(
            repo.file_at(&v, "a.md"),
            Err(Error::Command { .. })
        ));
    }

    #[test]
    fn quotes_strings() {
        assert_eq!(quote("a\"b\\c\nd\te"), "\"a\\\"b\\\\c\\nd\\te\"");
    }

    #[test]
    fn missing_jj_executable() {
        let err = run("jj-definitely-not-installed", Path::new("."), &["root"]).unwrap_err();
        assert!(matches!(err, Error::JjNotFound));
        assert!(err.to_string().contains("install Jujutsu"));
    }

    #[test]
    fn other_spawn_errors_are_io() {
        // A directory is not executable: PermissionDenied, not NotFound.
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().to_str().unwrap();
        assert!(matches!(run(program, dir.path(), &[]), Err(Error::Io(_))));
    }

    #[test]
    fn command_failure_reports_stderr() {
        let dir = tempfile::tempdir().unwrap();
        let err = run_jj(dir.path(), &["log"]).unwrap_err();
        let Error::Command { args, stderr } = &err else {
            panic!("unexpected {err:?}")
        };
        assert_eq!(args, "log");
        assert!(stderr.contains("no jj repo"), "{stderr}");
    }

    #[test]
    fn nonexistent_directory_is_io_error() {
        assert!(matches!(
            Repo::open("/definitely/not/here"),
            Err(Error::Io(_))
        ));
    }

    #[test]
    fn rejects_plain_directory() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(Repo::open(dir.path()), Err(Error::NotARepo(_))));
    }

    #[test]
    fn rejects_subdirectory_of_repo() {
        let dir = init_repo();
        let sub = dir.path().join("pages");
        std::fs::create_dir(&sub).unwrap();
        assert!(matches!(Repo::open(&sub), Err(Error::NotARepo(_))));
    }
}
