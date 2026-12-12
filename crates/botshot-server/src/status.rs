//! What a running instance can say about itself.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use botshot_engine::api::GatewayModel;
use serde::Serialize;

/// Facts fixed when the process starts.
#[derive(Debug, Clone)]
pub struct Build {
    /// The botshot commit this binary was built from. The container image sets
    /// `BOTSHOT_REVISION`; a local `cargo run` has none.
    pub revision: Option<String>,
    /// Set by Cloud Run. Absent anywhere else.
    pub cloud_run_service: Option<String>,
    pub cloud_run_revision: Option<String>,
    pub memory_limit_bytes: Option<u64>,
    pub started: Instant,
    pub started_at: SystemTime,
}

impl Build {
    /// Reads the environment once, at start-up.
    pub fn from_env() -> Self {
        Self {
            revision: var("BOTSHOT_REVISION"),
            cloud_run_service: var("K_SERVICE"),
            cloud_run_revision: var("K_REVISION"),
            memory_limit_bytes: memory_limit_bytes(),
            started: Instant::now(),
            started_at: SystemTime::now(),
        }
    }

    /// `admin_open`: whether everyone who can reach the server is an organizer. `models`: the
    /// model gateway's menu, as module games see it.
    pub fn status(&self, admin_open: bool, models: Vec<GatewayModel>) -> Status {
        Status {
            service: "botshot",
            stage: STAGE,
            version: env!("CARGO_PKG_VERSION"),
            revision: self.revision.clone(),
            mtx_revision: crate::MTX_REV,
            started_at_unix: unix_seconds(self.started_at),
            uptime_seconds: self.started.elapsed().as_secs(),
            runs_matches: true,
            admin_auth: if admin_open { "open" } else { "required" },
            models,
            runtime: Runtime {
                cloud_run_service: self.cloud_run_service.clone(),
                cloud_run_revision: self.cloud_run_revision.clone(),
                memory_limit_bytes: self.memory_limit_bytes,
            },
        }
    }
}

/// What this build is, in one line. Shown on the status page so nobody mistakes a test
/// deployment for a running competition.
pub const STAGE: &str = "Control plane and match engine: Fine Print, the first stage of Stop \
     Hunt and the module games compiled in, on the markets registered at start-up. Play money; \
     no on-chain part.";

/// The status page's data, and the body of `GET /api/status`.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub service: &'static str,
    pub stage: &'static str,
    pub version: &'static str,
    /// The botshot commit, when the build recorded one.
    pub revision: Option<String>,
    /// The MTX commit this workspace is pinned to (`Cargo.toml`, checked by `botshot-mtx`'s
    /// tests). Whether MTX is actually registered as a market is in the catalog.
    pub mtx_revision: &'static str,
    pub started_at_unix: u64,
    pub uptime_seconds: u64,
    /// Whether this build runs matches. A client can rely on this instead of parsing `stage`.
    pub runs_matches: bool,
    /// `open`: anyone who can reach the server is an organizer.
    pub admin_auth: &'static str,
    /// The model gateway's menu, the default first. Never the endpoint or a key.
    pub models: Vec<GatewayModel>,
    pub runtime: Runtime,
}

#[derive(Debug, Clone, Serialize)]
pub struct Runtime {
    pub cloud_run_service: Option<String>,
    pub cloud_run_revision: Option<String>,
    /// The container's memory limit, when the kernel reports one. There is no CPU figure: the
    /// count Cloud Run shows a process changes between start-up and serving, and matches the
    /// configured limit at neither.
    pub memory_limit_bytes: Option<u64>,
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

fn unix_seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

/// The container's memory limit from the control group, version 2 first, then version 1.
/// `None` when there is no limit or the files are not there (for example outside Linux).
fn memory_limit_bytes() -> Option<u64> {
    [
        "/sys/fs/cgroup/memory.max",
        "/sys/fs/cgroup/memory/memory.limit_in_bytes",
    ]
    .iter()
    .find_map(|path| parse_limit(&std::fs::read_to_string(path).ok()?))
}

/// A control-group memory limit: a byte count, or `max` for none. Version 1 reports "no limit"
/// as a number near `i64::MAX`, which is treated as none.
fn parse_limit(text: &str) -> Option<u64> {
    const NO_LIMIT_FROM: u64 = 1 << 60;
    text.trim()
        .parse::<u64>()
        .ok()
        .filter(|bytes| *bytes < NO_LIMIT_FROM)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_memory_limit_is_a_byte_count_or_nothing() {
        assert_eq!(parse_limit("4294967296\n"), Some(4 << 30));
        assert_eq!(parse_limit("max\n"), None);
        assert_eq!(parse_limit("9223372036854771712\n"), None);
        assert_eq!(parse_limit(""), None);
    }
}
