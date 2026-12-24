//! Thin wrapper around the `jj` CLI.
//!
//! Planned responsibilities (see `documents/offline-and-sync.md`): current
//! version, batched commits, merge workspace, conflict detection, daily push.

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("`jj` executable not found; install Jujutsu (https://jj-vcs.github.io/jj/)")]
    JjNotFound,
    #[error("{0} is not the root of a jj repository; initialise it with `jj git init --colocate`")]
    NotARepo(PathBuf),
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
}

fn run_jj(cwd: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("jj")
        .args(args)
        .args(["--color", "never"])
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
