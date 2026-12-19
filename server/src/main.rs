//! Nano cloud save server.
//!
//! Settings come from environment variables:
//!   NANO_DATA    where accounts and saves are stored (default ./nano-data)
//!   NANO_BIND    address to listen on (default 0.0.0.0:8787)
//!   NANO_SIGNUP  "off" stops new accounts from being created (default on)
//!
//! Admin: `nano-server user list` and `nano-server user remove <name>`.
//!
//! API:
//!   GET  /v1/health                 no auth, answers "ok"
//!   POST /v1/login                  {"username","password"} -> {"token","created"}
//!   GET  /v1/saves                  list your saves          (Authorization: Bearer <token>)
//!   GET  /v1/saves/:kind/:name      download one save
//!   PUT  /v1/saves/:kind/:name      upload one save (X-Nano-Hash/Base/Device/Dir)

mod auth;
mod cli;
mod saves;
mod state;

use axum::{
    extract::DefaultBodyLimit,
    middleware,
    routing::{get, post},
    Router,
};
use state::{App, MAX_BODY};
use std::{fs, path::PathBuf};

fn router(app: App) -> Router {
    Router::new()
        .route("/v1/health", get(|| async { "ok" }))
        .route("/v1/login", post(auth::login))
        .route("/v1/saves", get(saves::list))
        .route("/v1/saves/:kind/:name", get(saves::download).put(saves::upload))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(app.clone(), auth::auth))
        .with_state(app)
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let root = PathBuf::from(std::env::var("NANO_DATA").unwrap_or_else(|_| "nano-data".into()));
    let args: Vec<String> = std::env::args().skip(1).collect();
    if cli::user_command(&root, &args) {
        return;
    }

    fs::create_dir_all(&root).expect("cannot create data folder");
    let signup = !std::env::var("NANO_SIGNUP")
        .is_ok_and(|v| v.eq_ignore_ascii_case("off"));
    let bind = std::env::var("NANO_BIND").unwrap_or_else(|_| "0.0.0.0:8787".into());
    let app = App::load(root.clone(), signup);
    let listener = tokio::net::TcpListener::bind(&bind).await.unwrap_or_else(|e| {
        eprintln!("cannot listen on {bind}: {e}");
        std::process::exit(1);
    });
    println!(
        "nano-server listening on {bind}, data in {}, sign-up {}",
        root.display(),
        if signup { "on" } else { "off" }
    );
    axum::serve(listener, router(app))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .expect("server stopped");
}
