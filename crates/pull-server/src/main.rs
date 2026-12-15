//! `pull-server`: one binary. `serve` runs everything; the other commands
//! manage hubs and the owner, like `pocketbase hub-add` did.

mod confirm;
mod seed;

use std::{convert::Infallible, net::SocketAddr, path::PathBuf, time::Duration};

use axum::{
    Router,
    body::{Body, Bytes},
    http::{HeaderValue, header},
    response::{IntoResponse, Response},
    routing::get,
};
use clap::{Parser, Subcommand};
use pull_service::{Event, Pull};
use topcoat::router::tower::TowerService;

#[derive(Parser)]
#[command(version, about = "PULL server: hub API, phone API and web pages")]
struct Cli {
    /// Data directory (pull.db, files/, backups/).
    #[arg(long, env = "PULL_DATA", default_value = "./data", global = true)]
    data: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Serve everything on one port.
    Serve {
        #[arg(long, env = "PULL_LISTEN", default_value = "127.0.0.1:8091")]
        listen: SocketAddr,
        /// Session cookie without `Secure`, for testing over plain HTTP on the LAN.
        #[arg(long, env = "PULL_INSECURE_COOKIES")]
        insecure_cookies: bool,
        /// The external base URL, like https://pull.example.org (OAuth
        /// metadata and the MCP resource use it). Without it, the request's
        /// Host over plain http.
        #[arg(long, env = "PULL_PUBLIC_URL")]
        public_url: Option<String>,
    },
    /// Register a hub and print its token (shown once): hub-add <name> [tz_offset_s] [tz].
    HubAdd { name: String, tz_offset_s: Option<i64>, tz: Option<String> },
    /// Set a hub's POSIX TZ rule, e.g. "CET-1CEST,M3.5.0,M10.5.0/3".
    HubTz { name: String, tz: String },
    /// Set the owner's username and password for the web UI.
    OwnerPassword { username: String, password: String },
    /// Add made-up sample bags and shots (for trying it out).
    Seed,
    /// Write a consistent copy of the database (VACUUM INTO).
    Backup { path: PathBuf },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into())).init();
    let cli = Cli::parse();
    let pull = Pull::open(&cli.data).await.map_err(|e| anyhow::anyhow!("{e}"))?;
    match cli.cmd {
        Cmd::Serve { listen, insecure_cookies, public_url } => {
            pull.set_public_url(public_url);
            serve(pull, listen, !insecure_cookies).await?
        }
        Cmd::HubAdd { name, tz_offset_s, tz } => {
            let (d, token) = pull.create_hub(&name, tz_offset_s.unwrap_or(0), tz.as_deref().unwrap_or("")).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            // Same line as `pocketbase hub-add`, so scripts and tests keep working.
            println!("hub {} \"{}\" token: {token}", d.id, d.name);
        }
        Cmd::HubTz { name, tz } => {
            let h = pull.set_hub_tz(&name, &tz).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("hub {} \"{}\" tz: {}", h.id, h.name, if tz.is_empty() { "(none)" } else { &tz });
        }
        Cmd::OwnerPassword { username, password } => {
            pull.set_owner(&username, &password).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("owner \"{username}\" set");
        }
        Cmd::Seed => seed::run(&pull).await?,
        Cmd::Backup { path } => {
            pull.store().backup_to(&path).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("backup written to {}", path.display());
        }
    }
    Ok(())
}

macro_rules! asset {
    ($path:literal, $mime:literal) => {
        get(|| async {
            let mut r = Response::new(Body::from(&include_bytes!(concat!("../../../static/", $path))[..]));
            r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static($mime));
            r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=300"));
            r
        })
    };
}

async fn serve(pull: Pull, listen: SocketAddr, secure: bool) -> anyhow::Result<()> {
    let web = pull_ui::router(pull.clone(), secure);
    let web_events = pull.clone();
    let app = Router::new()
        .merge(pull_http::router(pull.clone()))
        .route("/static/pull.css", asset!("pull.css", "text/css; charset=utf-8"))
        .route("/static/pull.js", asset!("pull.js", "text/javascript; charset=utf-8"))
        .route("/static/theme.js", asset!("theme.js", "text/javascript; charset=utf-8"))
        .route("/static/drop.svg", asset!("drop.svg", "image/svg+xml"))
        .route("/static/icon-180.png", asset!("icon-180.png", "image/png"))
        .route("/static/icon-192.png", asset!("icon-192.png", "image/png"))
        .route("/static/icon-512.png", asset!("icon-512.png", "image/png"))
        .route("/manifest.webmanifest", asset!("manifest.webmanifest", "application/manifest+json"))
        .route("/sw.js", asset!("sw.js", "text/javascript; charset=utf-8"))
        .route("/static/Inter-Regular-tnum.ttf", asset!("Inter-Regular-tnum.ttf", "font/ttf"))
        .route("/static/Inter-Medium-tnum.ttf", asset!("Inter-Medium-tnum.ttf", "font/ttf"))
        .route("/events", get(move || web_shot_events(web_events.clone())))
        .fallback_service(Router::new().fallback_service(TowerService::new(web)).layer(axum::middleware::from_fn(confirm::step)));
    // Weight curves derived by an older algorithm: derive them again.
    match pull.refresh_curves().await {
        Ok(0) => {}
        Ok(n) => tracing::info!("derived {n} weight curves again"),
        Err(e) => tracing::warn!("weight curves: {e}"),
    }
    // One notification per shot a hub saves.
    tokio::spawn(pull.clone().push_shots());
    // Another La Marzocco server (tests, a dev setup that must not reach the real one).
    if let Ok(url) = std::env::var("PULL_LM_URL") {
        pull.set_lm_base(&url);
    }
    tokio::spawn(pull.clone().poll_pre_extraction());
    // Session, sign-in and undo cleanup, hourly.
    let p = pull.clone();
    tokio::spawn(async move {
        loop {
            let _ = p.store().purge_sessions().await;
            let _ = p.store().purge_oauth().await;
            let _ = p.purge_trash().await;
            let _ = p.store().purge_hub_runs().await;
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    });
    let listener = tokio::net::TcpListener::bind(listen).await?;
    tracing::info!("PULL on http://{listen} (secure cookies: {secure})");
    // The peer address reaches handlers (the update host logs it).
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(async { let _ = tokio::signal::ctrl_c().await; }).await?;
    Ok(())
}

/// For the web's brew list: a bare `shot` event whenever a shot arrives or a
/// filter brew arrives or changes (no data, so it needs no sign-in).
async fn web_shot_events(pull: Pull) -> impl IntoResponse {
    let mut rx = pull.subscribe();
    let (tx, body) = tokio::sync::mpsc::channel::<Result<Bytes, Infallible>>(4);
    tokio::spawn(async move {
        let _ = tx.send(Ok(Bytes::from_static(b"retry: 5000\n\n"))).await;
        loop {
            tokio::select! {
                ev = rx.recv() => match ev {
                    Ok(Event::ShotCreated(_) | Event::BrewChanged(_)) => { if tx.send(Ok(Bytes::from_static(b"event: shot\ndata: {}\n\n"))).await.is_err() { break } }
                    Ok(_) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(_) => break,
                },
                _ = tokio::time::sleep(Duration::from_secs(15)) => { if tx.send(Ok(Bytes::from_static(b": ping\n\n"))).await.is_err() { break } }
            }
        }
    });
    let mut r = Response::new(Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(body)));
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    r
}
