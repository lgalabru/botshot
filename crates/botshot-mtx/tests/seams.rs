//! Compile-time proof of the MTX seams the design relies on (`docs/mtx.md`).
//!
//! Nothing here starts a session. Each item fails to compile if the seam it names is renamed,
//! made private or changes shape at the pinned revision, which is what a pin bump needs to know.

use std::os::unix::net::UnixStream;
use std::sync::Arc;

use botshot_mtx::hosted::{BotEnv, Trader, TurnHost, Turns};
use botshot_mtx::referee::{ForcedClose, StepRecord, Timeline};
use botshot_mtx::session::{SessionOptions, SessionReport};

/// A turn host that lives in our process: no bot process, no bot user, no Wasm component.
struct InProcessHost;

impl TurnHost for InProcessHost {
    fn connect(&self, _env: &BotEnv, _vars: &[(String, String)]) -> std::io::Result<UnixStream> {
        let (grader_end, _our_end) = UnixStream::pair()?;
        Ok(grader_end)
    }
}

/// `SessionOptions` takes a host and a `trusted` flag, with these types.
#[allow(dead_code)]
fn hosted<'a>(mut opts: SessionOptions<'a>, host: Arc<dyn TurnHost>) -> SessionOptions<'a> {
    opts.host = Some(host);
    opts.trusted = true;
    opts
}

/// The report carries the step-by-step timeline and the forced closes a knockout is confirmed
/// against. Both are only available once the session has ended.
#[allow(dead_code)]
fn what_a_report_carries(report: &SessionReport) -> (&Timeline, &[StepRecord], &[ForcedClose]) {
    (
        &report.timeline,
        &report.timeline.steps,
        &report.forced_closes,
    )
}

#[test]
fn a_turn_host_can_be_implemented_outside_mtx() {
    let host: Arc<dyn TurnHost> = Arc::new(InProcessHost);
    let _fits_session_options: Option<Arc<dyn TurnHost>> = Some(host);
}

#[test]
fn the_bot_side_of_the_turn_protocol_is_public() {
    // The bridge speaks `mtx-turn-1` over its end of the socket pair and signs with the kit's
    // trader, so both constructors have to be reachable from here.
    let _over: fn(UnixStream) -> _ = Turns::over;
    let _connect: fn(&BotEnv) -> _ = Trader::connect;
}
