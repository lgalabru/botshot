use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use botshot_engine::catalog::{Registry, TraderLoader};
use botshot_kit::{Env, models::Models};
use botshot_models::{ConfiguredModel, Gateway, LlmConfig, PromptModel};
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
        // A server set up for module games only names its models in BOTSHOT_LLM_MENU; Fine
        // Print then has no model of its own, which is not an error.
        Err(_) if var("BOTSHOT_LLM_MENU").is_some() && var("BOTSHOT_LLM_MODEL").is_none() => {
            tracing::warn!(
                "BOTSHOT_LLM_MODEL is not set: Fine Print can use only the test model; module \
                 games use BOTSHOT_LLM_MENU"
            );
            Err("no model is configured for Fine Print on this server (BOTSHOT_LLM_MODEL is not set)".to_string())
        }
        Err(reason) => {
            tracing::error!(%reason, "the prompt model's settings are not valid");
            Err(format!("the model's settings are not valid: {reason}"))
        }
    };
    let traders: Arc<dyn TraderLoader> = Arc::new(RunnerLoader);

    // ---- The model gateway for module games -----------------------------------------------------
    // The menu comes from BOTSHOT_LLM_URL, BOTSHOT_LLM_API_KEY and BOTSHOT_LLM_MENU; with none of
    // them set it holds only the `test` model, which answers with no network.
    let gateway = Gateway::from_env(tokio::runtime::Handle::current());
    log_menu(&gateway, "model gateway menu");
    {
        // Prices and availability arrive from the endpoint's model list in the background; log
        // the menu again once they have, without holding up start-up.
        let gateway = gateway.clone();
        std::thread::spawn(move || {
            if gateway.wait_for_catalog(std::time::Duration::from_secs(15))
                && gateway
                    .menu()
                    .iter()
                    .any(|model| model.provider_model.is_some())
            {
                log_menu(&gateway, "model gateway menu, with the endpoint's prices");
            }
        });
    }
    let models: Arc<dyn Models> = gateway;
    // ---------------------------------------------------------------------------------------------

    let env = Env {
        models,
        loader: Some(Arc::new(RunnerLoader)),
        data_dir: Some(data_dir.clone()),
    };
    let registry = Registry::new(factories, configured, Some(traders))
        .with_modules(botshot_games::games(), env);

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
    // The peer address reaches the crowd's join, which keeps only a salted digest of it.
    axum::serve(
        listener,
        router(app.clone()).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown())
    .await?;
    // Cloud Run allows ten seconds between SIGTERM and the kill; leave some for the exit.
    if !app.hub().flush_archive(std::time::Duration::from_secs(6)) {
        tracing::warn!("the archive did not catch up before the server stopped");
    }
    Ok(())
}

/// One line per model: its id, the endpoint's name for it, whether it can be called, and its
/// prices. Never the endpoint's URL or a key.
fn log_menu(gateway: &Gateway, message: &str) {
    let default = gateway.default_model();
    for model in gateway.menu() {
        tracing::info!(
            id = %model.id,
            provider_model = model.provider_model.as_deref().unwrap_or("none (no network)"),
            available = model.available,
            default = model.id == default,
            note = model.note.as_deref().unwrap_or(""),
            input_usd_per_mtok = model.input_price.map(|p| p.to_string()).unwrap_or_else(|| "unknown".into()),
            output_usd_per_mtok = model.output_price.map(|p| p.to_string()).unwrap_or_else(|| "unknown".into()),
            "{message}"
        );
    }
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
