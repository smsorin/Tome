//! Atomic file writes.
//! See `documents/offline-and-sync.md` ("Write path").

use std::io::Write;
use std::path::Path;

/// Writes `content` to `root/rel_path` atomically (temp file + rename),
/// creating the parent directory if needed.
///
/// The temp file goes in `root/.jj`, which jj never snapshots: in the working
/// copy, a jj command running meanwhile (another request, or the user's own)
/// could see it and fail when it's renamed away, or record it in a commit.
/// `.jj` is in the root, so the rename stays on one filesystem. Without a
/// `.jj` (plain directories in tests), the target's directory is used.
pub fn atomic_write(root: &Path, rel_path: &str, content: &str) -> std::io::Result<()> {
    let target = root.join(rel_path);
    let dir = target.parent().expect("a file path has a parent");
    std::fs::create_dir_all(dir)?;
    let jj = root.join(".jj");
    let tmp_dir = if jj.is_dir() { &jj } else { dir };
    let mut tmp = tempfile::Builder::new()
        .prefix(".tracker-")
        .suffix(".tmp")
        .tempfile_in(tmp_dir)?;
    tmp.write_all(content.as_bytes())?;
    tmp.as_file().sync_all()?;
    tmp.persist(&target).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_atomically_and_creates_dirs() {
        let dir = tempfile::tempdir().unwrap();
        atomic_write(dir.path(), "journals/2026_12_24.md", "- hi\n").unwrap();
        atomic_write(dir.path(), "journals/2026_12_24.md", "- again\n").unwrap();
        let path = dir.path().join("journals/2026_12_24.md");
        assert_eq!(std::fs::read_to_string(path).unwrap(), "- again\n");
        // No temp files are left behind.
        assert_eq!(
            std::fs::read_dir(dir.path().join("journals"))
                .unwrap()
                .count(),
            1
        );
    }

    #[test]
    fn writes_are_never_seen_half_done_by_jj() {
        // jj snapshots the working copy on every command, including reads
        // from other requests and the user's own `jj` runs. A temp file in
        // the working copy can vanish (renamed into place) while jj reads
        // it: "Failed to snapshot the working copy".
        let dir = tempfile::tempdir().unwrap();
        let status = std::process::Command::new("jj")
            .args(["git", "init", "--colocate"])
            .current_dir(dir.path())
            .output()
            .unwrap()
            .status;
        assert!(status.success());
        let repo = vcs::Repo::open(dir.path()).unwrap();
        let done = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                let mut i = 0;
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    atomic_write(dir.path(), "pages/a.md", &format!("- {i}\n")).unwrap();
                    i += 1;
                }
            });
            let result = (0..40).try_for_each(|_| repo.current_version().map(drop));
            done.store(true, std::sync::atomic::Ordering::Relaxed);
            result.unwrap();
        });
        let versions = repo.current_version().unwrap();
        let files = std::process::Command::new("jj")
            .args(["file", "list", "-r", &versions])
            .current_dir(dir.path())
            .output()
            .unwrap()
            .stdout;
        assert_eq!(String::from_utf8_lossy(&files), "pages/a.md\n");
    }

    #[test]
    fn write_errors_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("pages"), "a file, not a dir").unwrap();
        assert!(atomic_write(dir.path(), "pages/x.md", "x").is_err());
        // The target is a directory: rename fails.
        std::fs::create_dir_all(dir.path().join("j/x.md")).unwrap();
        assert!(atomic_write(dir.path(), "j/x.md", "x").is_err());
    }
}
