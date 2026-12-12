use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use botshot_engine::catalog::{Registry, TraderLoader};
use botshot_models::{ConfiguredModel, LlmConfig, PromptModel};
use botshot_proto::arena::ArenaFactory;
use botshot_server::{AdminAuth, App, Build, Config, MTX_REV, RunnerLoader, router};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    tracing_subscriber::fmt().with_ansi(false).init();

    // Cloud Run tells the container which port to listen on.
    let port: u16 = match std::env::var("PORT") {
        Ok(value) => value.parse().map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("PORT is not a port number: {value:?}"),
            )
        })?,
        Err(_) => 8080,
    };
    let data_dir = PathBuf::from(var("BOTSHOT_DATA_DIR").unwrap_or_else(|| "./data".into()));
    let archive_dir = var("BOTSHOT_ARCHIVE_DIR").map(PathBuf::from);
    let web_dir = var("BOTSHOT_WEB_DIR").map(PathBuf::from);
    let auth = AdminAuth::from_env();

    // ---- Arena factories ----------------------------------------------------------------------
    // Every simulator the server can run is registered here, and nowhere else. The practice
    // market is built in. MTX is linked only in a build with the `mtx` feature, and registered
    // only when its data is found; otherwise the catalog reports the `mtx` market as
    // unavailable.
    #[allow(unused_mut)]
    let mut factories: Vec<Arc<dyn ArenaFactory>> = vec![botshot_practice::factory()];
    #[cfg(feature = "mtx")]
    match botshot_mtx::arena::factory() {
        Ok(factory) => {
            tracing::info!(
                max_arenas = factory.capacity(),
                scenarios = factory.scenarios().len(),
                "the MTX market is registered"
            );
            factories.push(factory);
        }
        Err(error) => tracing::warn!(%error, "the MTX market is not available"),
    }
    // ---------------------------------------------------------------------------------------------

    let configured = match LlmConfig::from_env() {
        Ok(Some(config)) => {
            // The host only: the key, if any, is never logged.
            tracing::info!(model = %config.model, host = %config.host(), "prompt model configured");
            ConfiguredModel::new(config)
                .map(|model| Arc::new(model) as Arc<dyn PromptModel>)
                .map_err(|reason| format!("the model client could not be built: {reason}"))
        }
        Ok(None) => {
            tracing::warn!("BOTSHOT_LLM_URL is not set: Fine Print can use only the test model");
            Err("no model is configured on this server (BOTSHOT_LLM_URL is not set)".to_string())
        }
        Err(reason) => {
            tracing::error!(%reason, "the prompt model's settings are not valid");
            Err(format!("the model's settings are not valid: {reason}"))
        }
    };
    let traders: Arc<dyn TraderLoader> = Arc::new(RunnerLoader);
    let registry = Registry::new(factories, configured, Some(traders));

    let build = Build::from_env();
    tracing::info!(
        revision = build.revision.as_deref().unwrap_or("unrecorded"),
        mtx_revision = MTX_REV,
        data_dir = %data_dir.display(),
        archive_dir = archive_dir.as_ref().map(|dir| dir.display().to_string()).unwrap_or_else(|| "none".into()),
        web_dir = web_dir.as_ref().map(|dir| dir.display().to_string()).unwrap_or_else(|| "none".into()),
        admin_auth = if auth.is_open() { "open" } else { "required" },
        port,
        "botshot-server starting"
    );
    if auth.is_open() {
        tracing::warn!(
            "neither BOTSHOT_ADMIN_KEY nor BOTSHOT_ADMIN_EMAILS is set: everyone is an organizer"
        );
    }

    let app = App::load(Config {
        data_dir,
        archive_dir,
        web_dir,
        auth,
        build,
        registry,
    })?;
    let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, port))).await?;
    axum::serve(listener, router(app.clone()))
        .with_graceful_shutdown(shutdown())
        .await?;
    // Cloud Run allows ten seconds between SIGTERM and the kill; leave some for the exit.
    if !app.hub().flush_archive(std::time::Duration::from_secs(6)) {
        tracing::warn!("the archive did not catch up before the server stopped");
    }
    Ok(())
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Cloud Run stops an instance with SIGTERM and then waits a few seconds. Requests in flight
/// finish; new ones are not accepted. A stage that is live is voided when the server comes back.
async fn shutdown() {
    let mut terminate = signal(SignalKind::terminate()).expect("a SIGTERM handler");
    let mut interrupt = signal(SignalKind::interrupt()).expect("a SIGINT handler");
    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
    }
    tracing::info!("shutting down");
}
