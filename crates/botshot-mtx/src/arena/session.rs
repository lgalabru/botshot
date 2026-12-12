//! One MTX session on its own thread, with botshot as its turn host.
//!
//! `mtx_grader::session::run` owns the whole loop and returns only when the session is over.
//! It runs here on a thread of its own, on a runtime of its own. Given a [`TurnHost`], MTX loads
//! no strategy and starts no process: it calls [`TurnHost::connect`] once, on its own async
//! task, and then speaks its turn protocol over the stream `connect` returned. The host here
//! makes a socket pair, hands the other end back to the arena through a channel, and returns at
//! once, so nothing blocks MTX's task.

use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use mtx_grader::keys::SessionKeys;
use mtx_grader::scenario::Scenario;
use mtx_grader::session::{Rules, SessionOptions, SessionReport, TurnHost};
use mtx_kit::BotEnv;

/// What the session thread tells the arena.
pub(crate) enum Event {
    /// MTX has set the world up and wants a turn player: the arena's end of the turn socket,
    /// and the environment a bot would be given (its endpoint, its keypair file, its limits).
    Connected(UnixStream, Box<BotEnv>),
    /// `session::run` returned. An error before `Connected` is a set-up failure.
    Finished(Box<Result<SessionReport, String>>),
}

struct Host {
    events: Mutex<Sender<Event>>,
}

impl TurnHost for Host {
    fn connect(&self, env: &BotEnv, _vars: &[(String, String)]) -> std::io::Result<UnixStream> {
        let (mtx_end, arena_end) = UnixStream::pair()?;
        self.events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .send(Event::Connected(arena_end, Box::new(env.clone())))
            .map_err(|_| std::io::Error::other("the arena is gone"))?;
        Ok(mtx_end)
    }
}

/// Everything one session needs, owned, so the thread can outlive the caller's borrows.
pub(crate) struct Launch {
    pub scenario: Scenario,
    pub snapshot_dir: PathBuf,
    pub keys: SessionKeys,
}

/// Worker threads for a session's runtime. MTX's blocking RPC client needs a multi-threaded
/// runtime; two workers keep the thread count per arena small.
const SESSION_WORKERS: usize = 2;

/// Starts the session and returns the channel its events arrive on.
pub(crate) fn launch(launch: Launch) -> std::io::Result<Receiver<Event>> {
    let (events, received) = channel();
    let host = Arc::new(Host {
        events: Mutex::new(events.clone()),
    });
    std::thread::Builder::new()
        .name(format!("mtx-{}", launch.scenario.name))
        .spawn(move || {
            let result = run(launch, host);
            // Nobody may be listening any more (the arena was dropped); the session is over
            // either way.
            let _ = events.send(Event::Finished(Box::new(result)));
        })?;
    Ok(received)
}

fn run(launch: Launch, host: Arc<Host>) -> Result<SessionReport, String> {
    // MTX reads the bot directory only to look for a strategy component, and only when it has
    // no host. An empty directory of our own keeps it from ever finding one.
    let bot_dir = PrivateDir::create().map_err(|e| format!("the session directory: {e}"))?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(SESSION_WORKERS)
        .thread_name("mtx-session")
        .enable_all()
        .build()
        .map_err(|e| format!("the session runtime: {e}"))?;
    let keys = launch.keys.role("bot").session(0, &launch.scenario.name);
    runtime
        .block_on(mtx_grader::session::run(SessionOptions {
            snapshot_dir: &launch.snapshot_dir,
            scenario: &launch.scenario,
            bot_dir: &bot_dir.0,
            bot_log: &bot_dir.0.join("bot.log"),
            slot: None,
            regime: None,
            cranks: None,
            // MTX then waits up to 120 seconds for each turn, with no budget for the session:
            // the only setting under which a turn can be held long enough to pace a show.
            trusted: true,
            keys,
            observer: None,
            rules: Rules::default(),
            host: Some(host),
        }))
        .map_err(|e| e.to_string())
}

struct PrivateDir(PathBuf);

impl PrivateDir {
    fn create() -> std::io::Result<Self> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("botshot-mtx-{}-{n}", std::process::id()));
        std::os::unix::fs::DirBuilderExt::mode(std::fs::DirBuilder::new().recursive(true), 0o700)
            .create(&path)?;
        Ok(Self(path))
    }
}

impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
