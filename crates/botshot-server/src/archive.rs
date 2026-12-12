//! A second copy of every match, under `BOTSHOT_ARCHIVE_DIR`, for a server whose data directory
//! does not outlive it.
//!
//! On Cloud Run the data directory is the instance's own disk: it is empty every time an
//! instance starts. The archive is a directory that does survive (there, a mounted bucket). A
//! match's files are copied to it shortly after each change, and matches missing from the data
//! directory are copied back when the server starts.
//!
//! The copy is whole files, written in the background, so it suits a mount where appending is
//! slow and replacing a file is not. It is a backup, not a second writer: one server per
//! archive.
//!
//! Media is the exception to "copied back": a run's video is tens of megabytes, and on Cloud
//! Run the data directory is the instance's memory. Media stays in the archive and is served
//! from there ([`Archive::media_path`]).
//!
//! What a restore can lose: changes from the last few seconds before the server stopped without
//! notice, and everything a live stage wrote since it started (a restart voids a live stage
//! anyway). The copy never shows a state the record does not back: the state is read before the
//! record and written after it, so the archived record is always at least as long as the
//! archived state expects, which is what a crash leaves behind too.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use crate::store::Store;

/// How long the archiver waits for a match to stop changing before it copies it.
const QUIET: Duration = Duration::from_millis(750);
/// The longest a changed match waits for its copy while changes keep coming.
const LONGEST_WAIT: Duration = Duration::from_secs(5);

enum Job {
    Copy(String),
    Remove(String),
    /// Finish everything asked for so far, then answer.
    Flush(SyncSender<()>),
}

/// The handle the server keeps: jobs go to one background thread.
pub struct Archive {
    root: PathBuf,
    jobs: Mutex<Sender<Job>>,
}

impl Archive {
    /// Opens the archive at `root`, copies back every match `store` does not have, and starts
    /// the background thread. Returns the archive and how many matches were restored.
    pub fn open(root: impl Into<PathBuf>, store: &Store) -> io::Result<(Self, usize)> {
        let root = root.into();
        fs::create_dir_all(root.join("matches"))?;
        let restored = restore(&root, store)?;
        let (jobs, inbox) = mpsc::channel();
        let worker = Worker {
            archive: root.clone(),
            store: store.clone(),
            copied: HashMap::new(),
        };
        thread::Builder::new()
            .name("archive".into())
            .spawn(move || worker.run(inbox))?;
        Ok((
            Self {
                root,
                jobs: Mutex::new(jobs),
            },
            restored,
        ))
    }

    /// Where the archive keeps media file `name` of match `id`. Media is not copied back at
    /// start-up, so a file missing from the data directory is read from here.
    pub fn media_path(&self, id: &str, name: &str) -> PathBuf {
        self.root.join("matches").join(id).join("media").join(name)
    }

    fn send(&self, job: Job) {
        let jobs = self.jobs.lock().unwrap_or_else(|p| p.into_inner());
        // The thread ends only when the server does.
        let _ = jobs.send(job);
    }

    /// Asks for match `id` to be copied soon. Returns at once.
    pub fn changed(&self, id: &str) {
        self.send(Job::Copy(id.to_string()));
    }

    /// Asks for match `id` to be removed from the archive.
    pub fn removed(&self, id: &str) {
        self.send(Job::Remove(id.to_string()));
    }

    /// Waits until everything asked for so far is in the archive, up to `limit`.
    pub fn flush(&self, limit: Duration) -> bool {
        let (done, wait) = mpsc::sync_channel(1);
        self.send(Job::Flush(done));
        wait.recv_timeout(limit).is_ok()
    }
}

/// Copies back every archived match the data directory does not hold.
fn restore(archive: &Path, store: &Store) -> io::Result<usize> {
    let mut restored = 0;
    for entry in fs::read_dir(archive.join("matches"))? {
        let entry = entry?;
        let from = entry.path();
        let Some(id) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if !from.join("match.json").is_file() || store.state_path(&id).is_file() {
            continue;
        }
        match restore_match(&from, store, &id) {
            Ok(()) => restored += 1,
            Err(error) => {
                tracing::error!(match_id = %id, %error, "match not restored from the archive");
                // A half-restored directory would be loaded as a broken match.
                let _ = store.remove_match(&id);
            }
        }
    }
    Ok(restored)
}

/// The directories of a match whose files never change once written: Trader models and entry
/// files are named by their hash, media by a name the organizer chose.
const FIXED_DIRS: [&str; 3] = ["models", "files", "media"];
/// The ones a restore copies back. Media is large and is served from the archive instead.
const RESTORED_DIRS: [&str; 2] = ["models", "files"];

fn restore_match(from: &Path, store: &Store, id: &str) -> io::Result<()> {
    store.create_match_dir(id)?;
    for dir in RESTORED_DIRS {
        copy_dir(&from.join(dir), &store.match_dir(id).join(dir))?;
    }
    let replay = from.join("replay.jsonl");
    if replay.is_file() {
        fs::copy(&replay, store.replay_path(id))?;
    }
    fs::copy(from.join("record.jsonl"), store.record_path(id))?;
    // The state last: a match exists once its state file does.
    fs::copy(from.join("match.json"), store.state_path(id))?;
    Ok(())
}

/// Copies every file of `from` that `to` lacks or holds at another size. Names starting with
/// `.` are uploads still being written.
fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    if !from.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(to)?;
    for file in fs::read_dir(from)? {
        let file = file?;
        let name = file.file_name();
        if name.to_string_lossy().starts_with('.') || !file.file_type()?.is_file() {
            continue;
        }
        let target = to.join(&name);
        let size = file.metadata()?.len();
        if fs::metadata(&target).map_or(true, |meta| meta.len() != size) {
            fs::copy(file.path(), target)?;
        }
    }
    Ok(())
}

/// A file being appended to, up to its last whole line.
fn whole_lines(mut bytes: Vec<u8>) -> Vec<u8> {
    let whole = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    bytes.truncate(whole);
    bytes
}

struct Worker {
    archive: PathBuf,
    store: Store,
    /// What was last copied for each match: the record's length, the state's bytes and the
    /// replay's length, so an unchanged file is not written again.
    copied: HashMap<String, (usize, Vec<u8>, usize)>,
}

impl Worker {
    fn run(mut self, inbox: Receiver<Job>) {
        while let Ok(first) = inbox.recv() {
            let mut pending = BTreeSet::new();
            let mut waiting = Vec::new();
            self.take(first, &mut pending, &mut waiting);
            // Changes come in bursts (a lock writes several). Wait for a pause, but not for
            // ever, and not at all once somebody is waiting for a flush.
            let started = Instant::now();
            while waiting.is_empty() && started.elapsed() < LONGEST_WAIT {
                match inbox.recv_timeout(QUIET) {
                    Ok(job) => self.take(job, &mut pending, &mut waiting),
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
            while let Ok(job) = inbox.try_recv() {
                self.take(job, &mut pending, &mut waiting);
            }
            for id in pending {
                if let Err(error) = self.copy(&id) {
                    tracing::error!(match_id = %id, %error, "match not copied to the archive");
                    self.copied.remove(&id);
                }
            }
            for done in waiting {
                let _ = done.send(());
            }
        }
    }

    fn take(
        &mut self,
        job: Job,
        pending: &mut BTreeSet<String>,
        waiting: &mut Vec<SyncSender<()>>,
    ) {
        match job {
            Job::Copy(id) => {
                pending.insert(id);
            }
            Job::Remove(id) => {
                pending.remove(&id);
                self.copied.remove(&id);
                let dir = self.archive.join("matches").join(&id);
                if dir.exists()
                    && let Err(error) = fs::remove_dir_all(&dir)
                {
                    tracing::error!(match_id = %id, %error, "match not removed from the archive");
                }
            }
            Job::Flush(done) => waiting.push(done),
        }
    }

    fn copy(&mut self, id: &str) -> io::Result<()> {
        // The state first, then the record: whatever the state says happened is in a record
        // read after it.
        let state = match fs::read(self.store.state_path(id)) {
            Ok(state) => state,
            // Deleted since the copy was asked for.
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        // A frame being appended right now may be half written; the copy ends at the last
        // whole one. The same goes for the replay.
        let record = whole_lines(fs::read(self.store.record_path(id))?);
        let replay = match fs::read(self.store.replay_path(id)) {
            Ok(replay) => whole_lines(replay),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error),
        };

        let to = self.archive.join("matches").join(id);
        fs::create_dir_all(&to)?;
        for dir in FIXED_DIRS {
            copy_dir(&self.store.match_dir(id).join(dir), &to.join(dir))?;
        }
        let last = self.copied.get(id);
        if last.is_none_or(|(_, _, length)| *length != replay.len()) && !replay.is_empty() {
            fs::write(to.join("replay.jsonl"), &replay)?;
        }
        if last.is_none_or(|(length, _, _)| *length != record.len()) {
            fs::write(to.join("record.jsonl"), &record)?;
        }
        if last.is_none_or(|(_, bytes, _)| *bytes != state) {
            fs::write(to.join("match.json"), &state)?;
        }
        self.copied
            .insert(id.to_string(), (record.len(), state, replay.len()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::write_atomic;

    const LIMIT: Duration = Duration::from_secs(10);

    fn put(store: &Store, id: &str, state: &[u8], record: &[u8]) {
        store.create_match_dir(id).unwrap();
        fs::write(store.record_path(id), record).unwrap();
        write_atomic(&store.state_path(id), state).unwrap();
    }

    #[test]
    fn a_changed_match_is_copied_and_comes_back_on_an_empty_data_directory() {
        let data = tempfile::tempdir().unwrap();
        let archive_dir = tempfile::tempdir().unwrap();
        let store = Store::new(data.path()).unwrap();
        let (archive, restored) = Archive::open(archive_dir.path(), &store).unwrap();
        assert_eq!(restored, 0);

        put(&store, "abc", b"{\"v\":1}", b"one\ntwo\nhalf a fra");
        fs::write(store.model_path("abc", "feed"), b"model").unwrap();
        archive.changed("abc");
        assert!(archive.flush(LIMIT));
        let copy = archive_dir.path().join("matches/abc");
        assert_eq!(fs::read(copy.join("match.json")).unwrap(), b"{\"v\":1}");
        // The half-written last frame is left out.
        assert_eq!(fs::read(copy.join("record.jsonl")).unwrap(), b"one\ntwo\n");
        assert_eq!(fs::read(copy.join("models/feed.onnx")).unwrap(), b"model");

        // A later change replaces the copy.
        put(&store, "abc", b"{\"v\":2}", b"one\ntwo\nthree\n");
        archive.changed("abc");
        assert!(archive.flush(LIMIT));
        assert_eq!(fs::read(copy.join("match.json")).unwrap(), b"{\"v\":2}");
        assert_eq!(
            fs::read(copy.join("record.jsonl")).unwrap(),
            b"one\ntwo\nthree\n"
        );

        // A new server with an empty data directory gets the match back.
        let fresh = tempfile::tempdir().unwrap();
        let fresh_store = Store::new(fresh.path()).unwrap();
        let (_, restored) = Archive::open(archive_dir.path(), &fresh_store).unwrap();
        assert_eq!(restored, 1);
        assert_eq!(fresh_store.match_ids().unwrap(), vec!["abc".to_string()]);
        assert_eq!(
            fs::read(fresh_store.record_path("abc")).unwrap(),
            b"one\ntwo\nthree\n"
        );
        assert_eq!(
            fs::read(fresh_store.model_path("abc", "feed")).unwrap(),
            b"model"
        );
    }

    #[test]
    fn the_replay_and_entry_files_are_restored_and_media_stays_in_the_archive() {
        let data = tempfile::tempdir().unwrap();
        let archive_dir = tempfile::tempdir().unwrap();
        let store = Store::new(data.path()).unwrap();
        let (archive, _) = Archive::open(archive_dir.path(), &store).unwrap();

        put(&store, "abc", b"{}", b"one\n");
        fs::write(store.replay_path("abc"), b"{\"a\":1}\n{\"b\"").unwrap();
        fs::write(store.files_dir("abc").join("d1"), b"notes").unwrap();
        fs::write(store.media_dir("abc").join("clip.webm"), b"video").unwrap();
        fs::write(store.media_dir("abc").join(".next.webm.upload"), b"part").unwrap();
        archive.changed("abc");
        assert!(archive.flush(LIMIT));
        let copy = archive_dir.path().join("matches/abc");
        assert_eq!(fs::read(copy.join("replay.jsonl")).unwrap(), b"{\"a\":1}\n");
        assert!(!copy.join("media/.next.webm.upload").exists());

        let fresh = tempfile::tempdir().unwrap();
        let fresh_store = Store::new(fresh.path()).unwrap();
        let (reopened, restored) = Archive::open(archive_dir.path(), &fresh_store).unwrap();
        assert_eq!(restored, 1);
        assert_eq!(
            fs::read(fresh_store.replay_path("abc")).unwrap(),
            b"{\"a\":1}\n"
        );
        assert_eq!(
            fs::read(fresh_store.files_dir("abc").join("d1")).unwrap(),
            b"notes"
        );
        // A video would fill the data directory, which on Cloud Run is memory.
        assert!(!fresh_store.media_dir("abc").join("clip.webm").exists());
        assert_eq!(
            fs::read(reopened.media_path("abc", "clip.webm")).unwrap(),
            b"video"
        );
        // A later change to the match leaves the archived media alone.
        reopened.changed("abc");
        assert!(reopened.flush(LIMIT));
        assert_eq!(fs::read(copy.join("media/clip.webm")).unwrap(), b"video");
    }

    #[test]
    fn a_match_the_data_directory_holds_is_not_overwritten_by_the_archive() {
        let data = tempfile::tempdir().unwrap();
        let archive_dir = tempfile::tempdir().unwrap();
        let old = archive_dir.path().join("matches/abc");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("match.json"), b"{\"old\":true}").unwrap();
        fs::write(old.join("record.jsonl"), b"old\n").unwrap();
        let store = Store::new(data.path()).unwrap();
        put(&store, "abc", b"{\"new\":true}", b"new\n");
        let (_, restored) = Archive::open(archive_dir.path(), &store).unwrap();
        assert_eq!(restored, 0);
        assert_eq!(
            fs::read(store.state_path("abc")).unwrap(),
            b"{\"new\":true}"
        );
    }

    #[test]
    fn a_deleted_match_leaves_the_archive_and_does_not_come_back() {
        let data = tempfile::tempdir().unwrap();
        let archive_dir = tempfile::tempdir().unwrap();
        let store = Store::new(data.path()).unwrap();
        let (archive, _) = Archive::open(archive_dir.path(), &store).unwrap();
        put(&store, "abc", b"{}", b"one\n");
        archive.changed("abc");
        assert!(archive.flush(LIMIT));
        assert!(archive_dir.path().join("matches/abc/match.json").is_file());

        store.remove_match("abc").unwrap();
        archive.removed("abc");
        assert!(archive.flush(LIMIT));
        assert!(!archive_dir.path().join("matches/abc").exists());
        let fresh = tempfile::tempdir().unwrap();
        let (_, restored) =
            Archive::open(archive_dir.path(), &Store::new(fresh.path()).unwrap()).unwrap();
        assert_eq!(restored, 0);
    }
}
