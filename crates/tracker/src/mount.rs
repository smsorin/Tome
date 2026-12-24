//! Startup checks that the notes are really outside the server's own
//! filesystem (`--require-mount`, used by the Docker image, D-032) and that
//! the server can write to them.

use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "{0} is not a mounted volume, so notes written here would be lost with the container. \
         Mount your notes directory there, e.g. `docker run -v /path/to/notes:/notes ...`"
    )]
    NotMounted(PathBuf),
    #[error(
        "can't write to {dir}: {source}. Is it mounted read-only, or owned by another user? \
         In Docker, run the container as the notes' owner (`--user $(id -u):$(id -g)`)"
    )]
    NotWritable {
        dir: PathBuf,
        source: std::io::Error,
    },
    #[error("reading {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

const MOUNTINFO: &str = "/proc/self/mountinfo";

/// Fails unless `dir` is on a mount other than the root filesystem, going by
/// this process's `/proc/self/mountinfo`.
pub fn require_mount(dir: &Path) -> Result<(), Error> {
    require_mount_in(dir, Path::new(MOUNTINFO))
}

fn require_mount_in(dir: &Path, mountinfo: &Path) -> Result<(), Error> {
    let io = |path: &Path| {
        let path = path.to_owned();
        move |source| Error::Io { path, source }
    };
    let dir = dir.canonicalize().map_err(io(dir))?;
    let info = std::fs::read_to_string(mountinfo).map_err(io(mountinfo))?;
    if on_separate_mount(&dir, &info) {
        Ok(())
    } else {
        Err(Error::NotMounted(dir))
    }
}

/// Whether the deepest mount containing `dir` (an absolute, canonical path)
/// is something other than `/`.
fn on_separate_mount(dir: &Path, mountinfo: &str) -> bool {
    mount_points(mountinfo)
        .filter(|m| dir.starts_with(m))
        .max_by_key(|m| m.components().count())
        .is_some_and(|m| m != Path::new("/"))
}

/// The mount points listed in a `mountinfo` file (the fifth field).
fn mount_points(mountinfo: &str) -> impl Iterator<Item = PathBuf> + '_ {
    mountinfo
        .lines()
        .filter_map(|line| line.split(' ').nth(4))
        .map(|field| PathBuf::from(unescape(field)))
}

/// Undoes the kernel's octal escapes (`\040` for a space, …) in mountinfo.
fn unescape(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    let mut rest = field;
    while let Some(i) = rest.find('\\') {
        out.push_str(&rest[..i]);
        let code = rest.get(i + 1..i + 4);
        match code.and_then(|c| u8::from_str_radix(c, 8).ok()) {
            Some(byte) => {
                out.push(char::from(byte));
                rest = &rest[i + 4..];
            }
            None => {
                out.push('\\');
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Fails unless the server can create files in the repo's `.jj` directory,
/// where saves put their temp files and jj keeps its state.
pub fn require_writable(root: &Path) -> Result<(), Error> {
    let jj = root.join(".jj");
    tempfile::tempfile_in(&jj)
        .map(drop)
        .map_err(|source| Error::NotWritable { dir: jj, source })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCKER: &str = "\
605 520 0:63 / / rw,relatime master:282 - overlay overlay rw,lowerdir=/x
606 605 0:66 / /proc rw,nosuid,nodev,noexec,relatime - proc proc rw
612 605 259:2 /home/me/notes /notes rw,relatime - ext4 /dev/nvme0n1p2 rw
613 605 259:2 /var/lib/docker/containers/abc/hosts /etc/hosts rw,relatime - ext4 /dev/nvme0n1p2 rw
614 605 259:2 /home/me/my\\040notes /my\\040notes rw,relatime - ext4 /dev/nvme0n1p2 rw
";

    #[test]
    fn mount_point_and_its_subdirectories_count() {
        assert!(on_separate_mount(Path::new("/notes"), DOCKER));
        assert!(on_separate_mount(Path::new("/notes/pages"), DOCKER));
        assert!(on_separate_mount(Path::new("/my notes"), DOCKER));
    }

    #[test]
    fn the_root_filesystem_does_not() {
        assert!(!on_separate_mount(Path::new("/"), DOCKER));
        assert!(!on_separate_mount(Path::new("/srv/notes"), DOCKER));
        // A path that only shares a prefix with a mount point.
        assert!(!on_separate_mount(Path::new("/notes2"), DOCKER));
        assert!(!on_separate_mount(Path::new("/notes"), ""));
    }

    #[test]
    fn unescapes_octal_codes() {
        assert_eq!(unescape(r"a\040b\011c\134d"), "a b\tc\\d");
        assert_eq!(unescape(r"trailing\"), r"trailing\");
        assert_eq!(unescape(r"not\9code"), r"not\9code");
        assert_eq!(unescape(r"short\04"), r"short\04");
    }

    #[test]
    fn checks_against_a_mountinfo_file() {
        let dir = tempfile::tempdir().unwrap();
        let canonical = dir.path().canonicalize().unwrap();
        let info = dir.path().join("mountinfo");
        let line = |at: &Path| format!("1 0 0:1 / {} rw - tmpfs tmpfs rw\n", at.display());

        std::fs::write(&info, line(Path::new("/"))).unwrap();
        let err = require_mount_in(dir.path(), &info).unwrap_err();
        assert!(
            matches!(&err, Error::NotMounted(d) if *d == canonical),
            "{err}"
        );
        assert!(
            err.to_string().contains("-v /path/to/notes:/notes"),
            "{err}"
        );

        std::fs::write(&info, line(Path::new("/")) + &line(&canonical)).unwrap();
        require_mount_in(dir.path(), &info).unwrap();
    }

    #[test]
    fn missing_paths_are_io_errors() {
        let dir = tempfile::tempdir().unwrap();
        let err = require_mount_in(&dir.path().join("nope"), Path::new(MOUNTINFO)).unwrap_err();
        assert!(matches!(err, Error::Io { .. }), "{err}");
        let err = require_mount_in(dir.path(), &dir.path().join("nope")).unwrap_err();
        assert!(err.to_string().starts_with("reading "), "{err}");
    }

    #[test]
    fn real_mountinfo_has_a_root() {
        // Whatever the machine, `/` itself is never "separate".
        assert!(matches!(
            require_mount(Path::new("/")),
            Err(Error::NotMounted(_))
        ));
    }

    #[test]
    fn writable_needs_a_writable_jj_dir() {
        let dir = tempfile::tempdir().unwrap();
        let err = require_writable(dir.path()).unwrap_err();
        assert!(
            err.to_string().contains("--user $(id -u):$(id -g)"),
            "{err}"
        );

        std::fs::create_dir(dir.path().join(".jj")).unwrap();
        require_writable(dir.path()).unwrap();
    }
}
