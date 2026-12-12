//! The match record (`docs/architecture.md`, section 5.3).
//!
//! One file per match, JSON Lines, one frame per line, appended by a single writer. Each frame
//! commits to the one before it:
//!
//! ```text
//! body_digest = SHA-256(salt ‖ body)
//! hash        = SHA-256(prev ‖ header ‖ body_digest)
//! ```
//!
//! `prev`, `salt` and the digests are raw bytes inside the hash and lowercase hex in the file.
//! `header` is the compact JSON of [`Header`], fields in declaration order. `body` is the exact
//! JSON text stored in the line, which is why it is kept as raw JSON and never re-serialized.
//! The first frame's `prev` is 32 zero bytes.
//!
//! The salt is random per frame, so a reader who sees only the header and `body_digest` of a
//! sealed frame cannot guess a small body (a position target, a seed) from its digest.
//!
//! **Durability.** [`Record::append`] writes and then syncs the file before it returns, so a
//! caller that acts only on frames it has appended never acts on something a crash could lose.
//! [`Record::append_all`] does the same for a batch with one sync.

use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};

/// Who may read a frame's body.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Visibility {
    /// Everyone, as soon as it is written.
    Public,
    /// One seat and the referee: a seat's private notes and the raw model answers that hold them.
    Seat(String),
    /// Only the referee: seeds before they are revealed, configuration that holds secrets' digests.
    Referee,
}

impl Visibility {
    fn as_text(&self) -> String {
        match self {
            Self::Public => "public".into(),
            Self::Referee => "referee".into(),
            Self::Seat(id) => format!("seat:{id}"),
        }
    }
}

impl Serialize for Visibility {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.as_text())
    }
}

impl<'de> Deserialize<'de> for Visibility {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        match text.as_str() {
            "public" => Ok(Self::Public),
            "referee" => Ok(Self::Referee),
            other => match other.strip_prefix("seat:") {
                Some(id) if !id.is_empty() => Ok(Self::Seat(id.to_string())),
                _ => Err(D::Error::custom(format!("unknown visibility {other:?}"))),
            },
        }
    }
}

/// What a frame records. The table in `docs/architecture.md` section 5.3, plus the control-plane
/// changes that table leaves implicit. There is no `anchor` kind: the record is checked by its
/// hash chain alone, and nothing is ever posted anywhere else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Revisions, settings, the fixed instructions' digest, the model and sampling settings.
    MatchConfigured,
    /// Settings or the name changed before the first lock.
    SettingsChanged,
    SeatAdded,
    SeatRemoved,
    /// A version of an entry as it arrived. The last one before a lock is the one that counts.
    EntrySubmitted,
    /// A model file's qualification result.
    EntryChecked,
    PhaseChanged,
    /// A stage's seed, sealed with the referee until the stage is over.
    SeedCommitted,
    SeedRevealed,
    /// The entry a seat plays a stage with.
    EntryLocked,
    /// Stop Hunt: the bracket as drawn at the first lock.
    BracketDrawn,
    /// A segment of a stage began: its arenas and their specs.
    SegmentStarted,
    /// A turn opened for a group of arenas, with a digest of each arena's observation.
    TurnOpened,
    /// One model request and its answer, byte for byte.
    ModelCall,
    /// A validated decision, or why an answer was refused or late.
    Decision,
    /// One arena at one step: the orders sent and the account afterwards.
    StepApplied,
    /// Running scores.
    Score,
    /// A void turn, a pause, a resume, a cancelled stage, a restart, with its cause.
    Ruling,
    SegmentEnded,
    /// A stage's final results and each arena's report digest. The name follows the
    /// architecture's table, where a stage is a heat.
    HeatClosed,
    /// Somebody joined a match's crowd.
    SpectatorJoined,
    /// An action a seat, a spectator or an organizer sent to a running module game, and the
    /// game's answer.
    Action,
    /// A module game's own frame: its live document's events and whatever it records. The body
    /// names the game's kind.
    Game,
    /// A file stored with the match: a run's video, its summary.
    MediaStored,
}

/// The part of a frame that is hashed as JSON. Field order is part of the format.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Header {
    pub seq: u64,
    /// Wall-clock time the frame was written, milliseconds since the Unix epoch.
    pub wall_ms: u64,
    pub stage: Option<u32>,
    pub turn: Option<u32>,
    pub step: Option<u32>,
    pub visibility: Visibility,
    pub kind: Kind,
}

/// One line of the file: the header's fields, then the chain fields and the body.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Frame {
    pub seq: u64,
    pub wall_ms: u64,
    pub stage: Option<u32>,
    pub turn: Option<u32>,
    pub step: Option<u32>,
    pub visibility: Visibility,
    pub kind: Kind,
    pub prev: String,
    pub hash: String,
    pub salt: String,
    pub body_digest: String,
    pub body: Box<RawValue>,
}

impl Frame {
    /// The fields the chain hash covers as JSON.
    pub fn header(&self) -> Header {
        Header {
            seq: self.seq,
            wall_ms: self.wall_ms,
            stage: self.stage,
            turn: self.turn,
            step: self.step,
            visibility: self.visibility.clone(),
            kind: self.kind,
        }
    }

    /// The body parsed as JSON.
    pub fn body_value(&self) -> serde_json::Value {
        serde_json::from_str(self.body.get()).unwrap_or(serde_json::Value::Null)
    }
}

/// The last frame written: its number and chain hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Head {
    pub seq: u64,
    pub hash: String,
}

/// A frame before it is numbered and chained.
#[derive(Debug, Clone)]
pub struct Draft {
    pub kind: Kind,
    pub visibility: Visibility,
    pub stage: Option<u32>,
    pub turn: Option<u32>,
    pub step: Option<u32>,
    body: String,
}

impl Draft {
    /// A public frame with this body.
    pub fn new(kind: Kind, body: &impl Serialize) -> Self {
        // Every body botshot writes is a plain data structure; a failure here is a bug in the
        // type being recorded, not bad input, and recording `null` would hide it.
        let body = serde_json::to_string(body).expect("a record body serializes as JSON");
        Self {
            kind,
            visibility: Visibility::Public,
            stage: None,
            turn: None,
            step: None,
            body,
        }
    }

    pub fn visibility(mut self, visibility: Visibility) -> Self {
        self.visibility = visibility;
        self
    }

    pub fn stage(mut self, stage: u32) -> Self {
        self.stage = Some(stage);
        self
    }

    pub fn turn(mut self, turn: u32) -> Self {
        self.turn = Some(turn);
        self
    }

    pub fn step(mut self, step: u32) -> Self {
        self.step = Some(step);
        self
    }
}

/// Why a record could not be read or did not verify.
#[derive(Debug)]
pub enum RecordError {
    Io(io::Error),
    /// The file is not a valid chain. `line` counts from 1.
    Invalid {
        line: u64,
        reason: String,
    },
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Invalid { line, reason } => write!(f, "line {line}: {reason}"),
        }
    }
}

impl std::error::Error for RecordError {}

impl From<io::Error> for RecordError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// What [`verify`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    pub frames: u64,
    pub head: Option<Head>,
}

const GENESIS: [u8; 32] = [0; 32];

/// An open record, ready to append.
pub struct Record {
    path: PathBuf,
    file: File,
    next_seq: u64,
    prev: [u8; 32],
    head: Option<Head>,
}

impl fmt::Debug for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Record")
            .field("path", &self.path)
            .field("head", &self.head)
            .finish()
    }
}

impl Record {
    /// Creates a new, empty record. Fails if the file exists, so a match never writes over
    /// another's record.
    pub fn create(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let file = OpenOptions::new()
            .create_new(true)
            .append(true)
            .read(true)
            .open(&path)?;
        file.sync_all()?;
        if let Some(dir) = path.parent() {
            sync_dir(dir);
        }
        Ok(Self {
            path,
            file,
            next_seq: 0,
            prev: GENESIS,
            head: None,
        })
    }

    /// Opens an existing record to continue it. The whole chain is verified first. A last line
    /// without its newline was cut short by a crash while it was being written; it was never
    /// synced, so nothing acted on it, and it is removed. Returns the record and whether such a
    /// line was removed.
    pub fn open(path: impl AsRef<Path>) -> Result<(Self, bool), RecordError> {
        let path = path.as_ref().to_path_buf();
        let mut file = OpenOptions::new().read(true).append(true).open(&path)?;
        let mut contents = Vec::new();
        file.read_to_end(&mut contents)?;
        let complete = match contents.iter().rposition(|byte| *byte == b'\n') {
            Some(last_newline) => last_newline + 1,
            None => 0,
        };
        let torn = complete < contents.len();
        let verified = verify_reader(&contents[..complete])?;
        if torn {
            file.set_len(complete as u64)?;
            file.seek(SeekFrom::End(0))?;
            file.sync_all()?;
        }
        let (next_seq, prev) = match &verified.head {
            Some(head) => (head.seq + 1, decode32(&head.hash).unwrap_or(GENESIS)),
            None => (0, GENESIS),
        };
        Ok((
            Self {
                path,
                file,
                next_seq,
                prev,
                head: verified.head,
            },
            torn,
        ))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn head(&self) -> Option<Head> {
        self.head.clone()
    }

    /// Appends one frame and syncs it to disk before returning.
    pub fn append(&mut self, draft: &Draft) -> io::Result<Head> {
        self.append_all(std::slice::from_ref(draft))
            .map(|head| head.expect("one frame was appended"))
    }

    /// Appends frames in order and syncs once. Returns the new head, or the old one when
    /// `drafts` is empty.
    pub fn append_all(&mut self, drafts: &[Draft]) -> io::Result<Option<Head>> {
        if drafts.is_empty() {
            return Ok(self.head.clone());
        }
        let mut buffer = Vec::new();
        let mut prev = self.prev;
        let mut seq = self.next_seq;
        for draft in drafts {
            let frame = seal(draft, seq, prev)?;
            serde_json::to_writer(&mut buffer, &frame).map_err(io::Error::other)?;
            buffer.push(b'\n');
            prev = decode32(&frame.hash).expect("a hash this crate produced");
            seq += 1;
        }
        let len_before = self.file.metadata()?.len();
        if let Err(error) = self
            .file
            .write_all(&buffer)
            .and_then(|()| self.file.sync_data())
        {
            // A partial write leaves a torn line that `open` would remove; remove it now so the
            // file and this writer agree on where the chain ends.
            let _ = self.file.set_len(len_before);
            return Err(error);
        }
        self.prev = prev;
        self.next_seq = seq;
        self.head = Some(Head {
            seq: seq - 1,
            hash: hex::encode(prev),
        });
        Ok(self.head.clone())
    }
}

/// A record shared between threads: the control plane and a running stage both append to it.
#[derive(Debug, Clone)]
pub struct Recorder(Arc<Mutex<Record>>);

impl Recorder {
    pub fn new(record: Record) -> Self {
        Self(Arc::new(Mutex::new(record)))
    }

    fn lock(&self) -> MutexGuard<'_, Record> {
        // A panic while appending leaves the file as `append_all` left it, which is consistent;
        // carrying on is better than taking every later writer down with it.
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn append(&self, draft: &Draft) -> io::Result<Head> {
        self.lock().append(draft)
    }

    pub fn append_all(&self, drafts: &[Draft]) -> io::Result<Option<Head>> {
        self.lock().append_all(drafts)
    }

    pub fn head(&self) -> Option<Head> {
        self.lock().head()
    }

    pub fn path(&self) -> PathBuf {
        self.lock().path().to_path_buf()
    }
}

fn seal(draft: &Draft, seq: u64, prev: [u8; 32]) -> io::Result<Frame> {
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).map_err(|error| io::Error::other(error.to_string()))?;
    let header = Header {
        seq,
        wall_ms: now_ms(),
        stage: draft.stage,
        turn: draft.turn,
        step: draft.step,
        visibility: draft.visibility.clone(),
        kind: draft.kind,
    };
    let body = RawValue::from_string(draft.body.clone()).map_err(io::Error::other)?;
    let body_digest = body_digest(&salt, body.get());
    let hash = chain_hash(&prev, &header, &body_digest);
    Ok(Frame {
        seq: header.seq,
        wall_ms: header.wall_ms,
        stage: header.stage,
        turn: header.turn,
        step: header.step,
        visibility: header.visibility,
        kind: header.kind,
        prev: hex::encode(prev),
        hash: hex::encode(hash),
        salt: hex::encode(salt),
        body_digest: hex::encode(body_digest),
        body,
    })
}

fn body_digest(salt: &[u8], body: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(salt);
    hasher.update(body.as_bytes());
    hasher.finalize().into()
}

fn chain_hash(prev: &[u8; 32], header: &Header, body_digest: &[u8; 32]) -> [u8; 32] {
    let header = serde_json::to_vec(header).expect("a header serializes");
    let mut hasher = Sha256::new();
    hasher.update(prev);
    hasher.update(&header);
    hasher.update(body_digest);
    hasher.finalize().into()
}

fn decode32(text: &str) -> Option<[u8; 32]> {
    let bytes = hex::decode(text).ok()?;
    bytes.try_into().ok()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

fn sync_dir(dir: &Path) {
    // Makes the new file's directory entry durable. Not every platform can open a directory;
    // where it cannot, there is nothing more to do.
    if let Ok(handle) = File::open(dir) {
        let _ = handle.sync_all();
    }
}

/// Re-reads a record file and checks every frame: numbering, the link to the frame before, the
/// body against its digest and the chain hash.
pub fn verify(path: impl AsRef<Path>) -> Result<Verified, RecordError> {
    let file = File::open(path)?;
    verify_reader(BufReader::new(file))
}

/// [`verify`] over anything readable.
pub fn verify_reader(reader: impl BufRead) -> Result<Verified, RecordError> {
    let mut prev = GENESIS;
    let mut head = None;
    let mut frames = 0u64;
    for (index, line) in reader.lines().enumerate() {
        let line_no = index as u64 + 1;
        let invalid = |reason: String| RecordError::Invalid {
            line: line_no,
            reason,
        };
        let line = line?;
        let frame: Frame = serde_json::from_str(&line)
            .map_err(|error| invalid(format!("not a frame: {error}")))?;
        let hash = check_frame(&frame, frames, &prev).map_err(invalid)?;
        prev = hash;
        frames += 1;
        head = Some(Head {
            seq: frame.seq,
            hash: frame.hash.clone(),
        });
    }
    Ok(Verified { frames, head })
}

fn check_frame(frame: &Frame, expected_seq: u64, prev: &[u8; 32]) -> Result<[u8; 32], String> {
    let header = frame.header();
    if header.seq != expected_seq {
        return Err(format!(
            "expected frame {expected_seq}, found {}",
            header.seq
        ));
    }
    if decode32(&frame.prev) != Some(*prev) {
        return Err("prev does not match the hash of the frame before".into());
    }
    let salt = hex::decode(&frame.salt).map_err(|_| "salt is not hex".to_string())?;
    let digest = body_digest(&salt, frame.body.get());
    if decode32(&frame.body_digest) != Some(digest) {
        return Err("body does not match body_digest".into());
    }
    let hash = chain_hash(prev, &header, &digest);
    if decode32(&frame.hash) != Some(hash) {
        return Err("hash does not match prev, header and body_digest".into());
    }
    Ok(hash)
}

/// Reads every frame of a record without verifying it. For a caller that has just verified the
/// file, or that only wants to look.
pub fn read_frames(path: impl AsRef<Path>) -> Result<Vec<Frame>, RecordError> {
    let file = File::open(path)?;
    let mut frames = Vec::new();
    for (index, line) in BufReader::new(file).lines().enumerate() {
        let line = line?;
        if line.is_empty() {
            continue;
        }
        frames.push(
            serde_json::from_str(&line).map_err(|error| RecordError::Invalid {
                line: index as u64 + 1,
                reason: format!("not a frame: {error}"),
            })?,
        );
    }
    Ok(frames)
}

/// SHA-256 of some bytes, as lowercase hex. The digest every botshot artifact is named by.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(dir: &Path) -> PathBuf {
        let path = dir.join("record.jsonl");
        let mut record = Record::create(&path).unwrap();
        record
            .append(&Draft::new(
                Kind::MatchConfigured,
                &json!({"game": "fine_print"}),
            ))
            .unwrap();
        record
            .append_all(&[
                Draft::new(Kind::SeedCommitted, &json!({"seed": "42"}))
                    .visibility(Visibility::Referee)
                    .stage(0),
                Draft::new(Kind::Decision, &json!({"memo": "x", "n": 1.5}))
                    .visibility(Visibility::Seat("s1".into()))
                    .stage(0)
                    .turn(3)
                    .step(30),
            ])
            .unwrap();
        path
    }

    #[test]
    fn a_written_record_verifies_and_reports_its_head() {
        let dir = tempfile::tempdir().unwrap();
        let path = sample(dir.path());
        let verified = verify(&path).unwrap();
        assert_eq!(verified.frames, 3);
        let frames = read_frames(&path).unwrap();
        assert_eq!(verified.head.unwrap().hash, frames[2].hash);
        assert_eq!(frames[0].prev, "0".repeat(64));
        assert_eq!(frames[1].prev, frames[0].hash);
        assert_eq!(frames[2].visibility, Visibility::Seat("s1".into()));
        assert_eq!(frames[2].body_value()["n"], 1.5);
    }

    #[test]
    fn the_hash_follows_the_published_formula() {
        let dir = tempfile::tempdir().unwrap();
        let path = sample(dir.path());
        let frame = &read_frames(&path).unwrap()[1];
        let salt = hex::decode(&frame.salt).unwrap();
        let mut digest = Sha256::new();
        digest.update(&salt);
        digest.update(frame.body.get().as_bytes());
        let body_digest: [u8; 32] = digest.finalize().into();
        assert_eq!(hex::encode(body_digest), frame.body_digest);
        let mut chain = Sha256::new();
        chain.update(hex::decode(&frame.prev).unwrap());
        chain.update(serde_json::to_vec(&frame.header()).unwrap());
        chain.update(body_digest);
        assert_eq!(hex::encode(chain.finalize()), frame.hash);
    }

    fn rewrite(path: &Path, edit: impl Fn(&mut Vec<String>)) {
        let mut lines: Vec<String> = std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        edit(&mut lines);
        std::fs::write(path, lines.join("\n") + "\n").unwrap();
    }

    #[test]
    fn a_changed_body_is_caught_on_its_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = sample(dir.path());
        rewrite(&path, |lines| {
            lines[2] = lines[2].replace("\"n\":1.5", "\"n\":2.5")
        });
        match verify(&path) {
            Err(RecordError::Invalid { line, reason }) => {
                assert_eq!(line, 3);
                assert!(reason.contains("body_digest"), "{reason}");
            }
            other => panic!("expected a body mismatch, got {other:?}"),
        }
    }

    #[test]
    fn a_changed_header_is_caught() {
        let dir = tempfile::tempdir().unwrap();
        let path = sample(dir.path());
        rewrite(&path, |lines| {
            lines[2] = lines[2].replace("\"turn\":3", "\"turn\":4")
        });
        assert!(matches!(
            verify(&path),
            Err(RecordError::Invalid { line: 3, .. })
        ));
    }

    #[test]
    fn a_removed_frame_breaks_the_chain() {
        let dir = tempfile::tempdir().unwrap();
        let path = sample(dir.path());
        rewrite(&path, |lines| {
            lines.remove(1);
        });
        assert!(matches!(
            verify(&path),
            Err(RecordError::Invalid { line: 2, .. })
        ));
    }

    #[test]
    fn reopening_continues_the_chain_and_drops_a_torn_last_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = sample(dir.path());
        let before = verify(&path).unwrap().head.unwrap();
        // A crash in the middle of a write leaves part of a line with no newline.
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"{\"seq\":3,\"wall_ms\"").unwrap();
        drop(file);

        let (mut record, torn) = Record::open(&path).unwrap();
        assert!(torn);
        assert_eq!(record.head(), Some(before.clone()));
        let head = record
            .append(&Draft::new(Kind::Ruling, &json!({"cause": "restart"})))
            .unwrap();
        assert_eq!(head.seq, 3);
        let verified = verify(&path).unwrap();
        assert_eq!(verified.frames, 4);
        assert_eq!(read_frames(&path).unwrap()[3].prev, before.hash);
    }

    #[test]
    fn create_refuses_to_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let path = sample(dir.path());
        assert!(Record::create(&path).is_err());
    }

    #[test]
    fn visibility_reads_back_as_written() {
        for visibility in [
            Visibility::Public,
            Visibility::Referee,
            Visibility::Seat("s12".into()),
        ] {
            let text = serde_json::to_string(&visibility).unwrap();
            assert_eq!(
                serde_json::from_str::<Visibility>(&text).unwrap(),
                visibility
            );
        }
        assert!(serde_json::from_str::<Visibility>("\"seat:\"").is_err());
        assert!(serde_json::from_str::<Visibility>("\"everyone\"").is_err());
    }
}
