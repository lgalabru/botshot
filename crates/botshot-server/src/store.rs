//! Storage under `BOTSHOT_DATA_DIR`: one directory per match holding its state, its record and
//! its uploaded models.
//!
//! ```text
//! <data>/matches/<id>/match.json     the match's state, replaced atomically
//! <data>/matches/<id>/record.jsonl   the match record
//! <data>/matches/<id>/replay.jsonl   the feed, as the public and admin tiers received it
//! <data>/matches/<id>/models/<sha256>.onnx
//! <data>/matches/<id>/files/<sha256> module entries' files, by digest
//! <data>/matches/<id>/media/<name>   files stored with the match: a run's video, its summary
//! ```

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> io::Result<Self> {
        let root = root.into();
        fs::create_dir_all(root.join("matches"))?;
        Ok(Self { root })
    }

    pub fn match_dir(&self, id: &str) -> PathBuf {
        self.root.join("matches").join(id)
    }

    pub fn state_path(&self, id: &str) -> PathBuf {
        self.match_dir(id).join("match.json")
    }

    pub fn record_path(&self, id: &str) -> PathBuf {
        self.match_dir(id).join("record.jsonl")
    }

    pub fn model_path(&self, id: &str, digest: &str) -> PathBuf {
        self.match_dir(id)
            .join("models")
            .join(format!("{digest}.onnx"))
    }

    pub fn replay_path(&self, id: &str) -> PathBuf {
        self.match_dir(id).join("replay.jsonl")
    }

    pub fn files_dir(&self, id: &str) -> PathBuf {
        self.match_dir(id).join("files")
    }

    pub fn media_dir(&self, id: &str) -> PathBuf {
        self.match_dir(id).join("media")
    }

    /// Every match directory that has a state file.
    pub fn match_ids(&self) -> io::Result<Vec<String>> {
        let mut ids = Vec::new();
        for entry in fs::read_dir(self.root.join("matches"))? {
            let entry = entry?;
            if entry.path().join("match.json").is_file()
                && let Some(name) = entry.file_name().to_str()
            {
                ids.push(name.to_string());
            }
        }
        ids.sort();
        Ok(ids)
    }

    pub fn create_match_dir(&self, id: &str) -> io::Result<()> {
        fs::create_dir_all(self.match_dir(id).join("models"))?;
        fs::create_dir_all(self.files_dir(id))?;
        fs::create_dir_all(self.media_dir(id))
    }

    pub fn remove_match(&self, id: &str) -> io::Result<()> {
        fs::remove_dir_all(self.match_dir(id))
    }
}

/// Replaces a file so that a reader, or a restart, sees either the old contents or the new,
/// never a mixture: write a temporary file beside it, sync it, rename it over, sync the
/// directory. Each write has a temporary of its own, so two writes of one path at once (two
/// seats uploading the same file, stored by its digest) cannot rename each other's away.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("a file to replace has a directory"))?;
    let temporary = dir.join(format!(
        ".{}.{}.{}.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("file"),
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    {
        let mut file = File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&temporary, path)?;
    if let Ok(handle) = File::open(dir) {
        let _ = handle.sync_all();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_atomic_write_replaces_the_whole_file_and_leaves_no_temporary() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("match.json");
        write_atomic(&path, b"{\"a\":1}").unwrap();
        write_atomic(&path, b"{\"b\":2}").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"{\"b\":2}");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn writes_of_one_path_at_once_all_succeed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("same");
        std::thread::scope(|scope| {
            let writers: Vec<_> = (0..8)
                .map(|_| scope.spawn(|| write_atomic(&path, b"the same bytes")))
                .collect();
            for writer in writers {
                writer.join().unwrap().unwrap();
            }
        });
        assert_eq!(fs::read(&path).unwrap(), b"the same bytes");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn only_directories_with_a_state_file_are_matches() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        store.create_match_dir("abc").unwrap();
        store.create_match_dir("half").unwrap();
        write_atomic(&store.state_path("abc"), b"{}").unwrap();
        assert_eq!(store.match_ids().unwrap(), vec!["abc".to_string()]);
    }
}
