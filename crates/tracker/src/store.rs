//! The embeddings on disk: `.jj/tracker/embeddings.redb` (D-041).
//!
//! Only a cache: everything in it can be made again from the notes. Inside
//! `.jj`, so it isn't versioned (like the approved devices, D-034).

use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use anyhow::Context;
use redb::{
    CompactionMode, Database, DatabaseError, ReadableDatabase, ReadableTable, StorageError,
    TableDefinition,
};

/// SHA-256 of what was embedded, see `Related::key`.
pub type Key = [u8; 32];

const TABLE: TableDefinition<Key, &[u8]> = TableDefinition::new("vectors");

pub struct Store {
    db: Database,
}

impl Store {
    /// Opens the store in the repo at `root`, creating it if needed. A
    /// damaged file is set aside and replaced by an empty one.
    pub fn open(root: &Path) -> anyhow::Result<Self> {
        let path = root.join(".jj/tracker/embeddings.redb");
        std::fs::create_dir_all(path.parent().expect("has a parent"))?;
        let db = match open_checked(&path) {
            Ok(Some(db)) => db,
            Ok(None) => {
                let aside = path.with_extension("redb.damaged");
                tracing::warn!("{} is damaged: starting a new one", path.display());
                std::fs::rename(&path, aside)?;
                Database::create(&path)?
            }
            Err(e) => return Err(e).with_context(|| format!("opening {}", path.display())),
        };
        let tx = db.begin_write()?;
        tx.open_table(TABLE)?;
        tx.commit()?;
        Ok(Self { db })
    }

    /// The stored vectors of `keys`, in the same order.
    pub fn get(&self, keys: &[Key], dimensions: usize) -> anyhow::Result<Vec<Option<Vec<i8>>>> {
        let table = self.db.begin_read()?.open_table(TABLE)?;
        keys.iter()
            .map(|key| {
                let value = table.get(key)?;
                let bytes = value.as_ref().map(|v| v.value());
                Ok(bytes
                    .filter(|b| b.len() == dimensions)
                    .map(|b| b.iter().map(|&x| x as i8).collect()))
            })
            .collect()
    }

    /// Adds vectors: all of them, or none if this fails or is interrupted.
    pub fn put(&self, entries: &[(Key, Vec<i8>)]) -> anyhow::Result<()> {
        let tx = self.db.begin_write()?;
        {
            let mut table = tx.open_table(TABLE)?;
            for (key, vector) in entries {
                let bytes: Vec<u8> = vector.iter().map(|&x| x as u8).collect();
                table.insert(key, bytes.as_slice())?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Removes all vectors but those of `keep`.
    pub fn retain(&self, keep: &HashSet<Key>) -> anyhow::Result<()> {
        let tx = self.db.begin_write()?;
        tx.open_table(TABLE)?.retain(|key, _| keep.contains(&key))?;
        tx.commit()?;
        Ok(())
    }
}

/// Opens the file, verifies its checksums and packs it, which halves it after
/// many small writes. `None` if it's damaged. redb
/// may panic on a damaged file, which counts too.
fn open_checked(path: &Path) -> Result<Option<Database>, DatabaseError> {
    let open = || {
        let mut db = Database::create(path)?;
        db.check_integrity()?;
        // Not needed for anything but its size.
        db.compact(CompactionMode::Maximum).ok();
        Ok(db)
    };
    match catch_unwind(AssertUnwindSafe(open)) {
        Ok(Ok(db)) => Ok(Some(db)),
        Ok(Err(DatabaseError::Storage(StorageError::Io(e))))
            if e.kind() != std::io::ErrorKind::InvalidData
                && e.kind() != std::io::ErrorKind::UnexpectedEof =>
        {
            Err(e.into())
        }
        Ok(Err(e @ (DatabaseError::DatabaseAlreadyOpen | DatabaseError::LockProtocolMismatch))) => {
            Err(e)
        }
        Ok(Err(_)) | Err(_) => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Key = [1; 32];
    const B: Key = [2; 32];

    fn file(dir: &tempfile::TempDir) -> std::path::PathBuf {
        dir.path().join(".jj/tracker/embeddings.redb")
    }

    #[test]
    fn keeps_vectors_until_they_are_unused() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        store.put(&[(A, vec![1, -127]), (B, vec![0, 127])]).unwrap();
        // Another server on the same notes must not take it for damaged.
        let err = Store::open(dir.path()).err().unwrap();
        assert!(format!("{err:#}").contains("embeddings.redb"), "{err:#}");
        drop(store);

        let store = Store::open(dir.path()).unwrap();
        let expected = [Some(vec![0, 127]), None, Some(vec![1, -127])];
        assert_eq!(store.get(&[B, [3; 32], A], 2).unwrap(), expected);
        // Not what was asked for.
        assert_eq!(store.get(&[A], 3).unwrap(), [None]);

        store.retain(&HashSet::from([A])).unwrap();
        let expected = [Some(vec![1, -127]), None];
        assert_eq!(store.get(&[A, B], 2).unwrap(), expected);
    }

    #[test]
    fn a_damaged_file_is_replaced() {
        type Damage = fn(&mut Vec<u8>);
        let damages: [(&str, Damage); 4] = [
            ("not a database", |b| *b = b"hello".to_vec()),
            ("cut off", |b| b.truncate(b.len() / 2)),
            ("header overwritten", |b| b[..512].fill(0x5a)),
            ("contents overwritten", |b| b[4096..].fill(0x5a)),
        ];
        for (name, damage) in damages {
            let dir = tempfile::tempdir().unwrap();
            let entries: Vec<_> = (0..200).map(|i| ([i; 32], vec![i as i8; 768])).collect();
            Store::open(dir.path()).unwrap().put(&entries).unwrap();
            let mut bytes = std::fs::read(file(&dir)).unwrap();
            damage(&mut bytes);
            std::fs::write(file(&dir), bytes).unwrap();

            let store = Store::open(dir.path()).unwrap();
            assert_eq!(store.get(&[A], 768).unwrap(), [None], "{name}");
            store.put(&[(A, vec![1, 2])]).unwrap();
            assert_eq!(store.get(&[A], 2).unwrap(), [Some(vec![1, 2])], "{name}");
            assert!(file(&dir).with_extension("redb.damaged").exists(), "{name}");
        }
    }

    #[test]
    fn other_trouble_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(file(&dir)).unwrap();
        assert!(Store::open(dir.path()).is_err());
        assert!(file(&dir).is_dir());
    }
}
