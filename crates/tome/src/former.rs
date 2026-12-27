//! Tome was called Tracker until D-067: moves what that left in a notes
//! directory to the new names.

use std::path::Path;

use anyhow::Context;

/// The settings; and approved devices, embeddings and renamed pages.
const MOVED: [(&str, &str); 2] = [
    (".tracker", crate::config::FILE),
    (".jj/tracker", ".jj/tome"),
];

/// Nothing is overwritten: if both names exist, the old one stays, unused.
pub fn move_old_names(root: &Path) -> anyhow::Result<()> {
    for (old, new) in MOVED {
        let (from, to) = (root.join(old), root.join(new));
        if !from.try_exists()? {
            continue;
        }
        if to.try_exists()? {
            tracing::warn!("{old} isn't used any more, as there's also {new}");
            continue;
        }
        std::fs::rename(&from, &to).with_context(|| format!("renaming {old} to {new}"))?;
        tracing::info!("renamed {old} to {new}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn old_names_are_moved_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        move_old_names(root).unwrap();
        assert_eq!(fs::read_dir(root).unwrap().count(), 0);

        fs::create_dir_all(root.join(".jj/tracker")).unwrap();
        fs::write(root.join(".jj/tracker/devices.json"), "[]").unwrap();
        fs::write(root.join(".tracker"), "# mine\n").unwrap();
        for _ in 0..2 {
            move_old_names(root).unwrap();
            assert_eq!(fs::read_to_string(root.join(".tome")).unwrap(), "# mine\n");
            assert!(root.join(".jj/tome/devices.json").exists());
            assert!(!root.join(".tracker").exists());
            assert!(!root.join(".jj/tracker").exists());
        }
    }

    #[test]
    fn nothing_is_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(".tracker"), "old").unwrap();
        fs::write(dir.path().join(".tome"), "new").unwrap();
        move_old_names(dir.path()).unwrap();
        let read = |name| fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(
            (read(".tracker"), read(".tome")),
            ("old".into(), "new".into())
        );
    }
}
