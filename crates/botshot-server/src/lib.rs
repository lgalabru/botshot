//! The botshot service: the control plane, the host of the match engine, the live feed and the
//! web app, as `docs/api.md` describes them.

mod archive;
mod auth;
mod error;
mod feed;
mod hub;
mod loader;
mod module_host;
mod page;
mod routes;
mod state;
mod status;
mod store;

use std::sync::Arc;

pub use auth::AdminAuth;
pub use hub::{Config, Hub};
pub use loader::RunnerLoader;
pub use routes::router;
pub use status::{Build, Status};

/// The MTX commit this build is pinned to, read from the workspace's `Cargo.toml` by the build
/// script, so the server reports it without linking MTX.
pub const MTX_REV: &str = env!("BOTSHOT_MTX_REV");

/// Everything the handlers share.
#[derive(Clone)]
pub struct App(Arc<Hub>);

impl App {
    /// Loads every stored match. Must be called inside a Tokio runtime: model calls run on it.
    pub fn load(config: Config) -> std::io::Result<Self> {
        let hub = Hub::load(config, tokio::runtime::Handle::current())?;
        Ok(Self(Arc::new(hub)))
    }

    pub fn hub(&self) -> &Hub {
        &self.0
    }
}
