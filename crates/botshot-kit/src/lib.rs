//! The seam between a module game and its host (`docs/platform.md`, section 9).
//!
//! - [`game`]: the [`Game`] trait a game implements, and the values that cross it.
//! - [`ctx`]: [`StageCtx`], what a running stage is handed, over the [`Host`] the server
//!   implements.
//! - [`doc`]: the live document a game publishes, and how it is cut per viewer.
//! - [`wire`]: the JSON shapes games share with the HTTP contract.
//! - [`settings`]: settings forms and their checks, for match settings and entry options.
//! - [`models`]: the language-model gateway a game calls. `botshot-models` implements it;
//!   [`offline`] holds the test model's answers and a gateway with only the test model, and
//!   [`recorded`] the wrapper that records every call.
//! - [`rng`]: the seeded generator behind `ctx.rng(label)`; [`schema`]: the subset of JSON
//!   Schema answers are held to, the one implementation the real gateway and the test model
//!   share.
//! - `testing` (feature `testing`): an in-memory host for testing a game with no server.

pub mod ctx;
pub mod doc;
pub mod game;
pub mod models;
pub mod offline;
pub mod recorded;
pub mod rng;
pub mod schema;
pub mod settings;
#[cfg(feature = "testing")]
pub mod testing;
pub mod wire;

// The tools several games share (ledger, blind clock, commitments, chat room) are declared
// below by their own author.
pub mod blinds;
pub mod chat;
pub mod commit;
pub mod ledger;

pub use ctx::{
    ActResult, Actor, Flow, Host, Incoming, PublishedFile, Release, Spectator, StageCtx, StageSetup,
};
pub use doc::{DocEventDraft, DocWriter, Viewer, Visibility};
pub use game::{
    EntryCheck, EntryDraft, Env, FileData, Game, Layout, Loader, Policy, PolicyError,
    READER_CONTEXT_LEN, READER_CONTRACT, READER_FILE_LEN, READER_ROW_LEN, READER_TAPE_LEN,
    READER_TAPE_ROWS, Reader, SeatBrief, StageEnd, StageResult,
};
pub use rng::Rng;
pub use settings::Read;
pub use wire::*;
