//! Bearer token auth middleware, account login/signup, and OS-RNG tokens.

use crate::state::{hex, sha, valid, write_accounts, Account, App, MAX_TOKENS_PER_USER};
use argon2::password_hash::{
    rand_core::{OsRng, RngCore},
    PasswordHash, PasswordHasher, PasswordVerifier, SaltString,
};
use axum::{
    extract::{Request, State},
    http::{header, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;

/// The signed-in user, attached to request extensions by [`auth`].
#[derive(Clone)]
pub struct User(pub String);

#[derive(Deserialize)]
pub struct LoginBody {
    username: String,
    password: String,
}

pub async fn auth(State(app): State<App>, mut req: Request, next: Next) -> Response {
    if matches!(req.uri().path(), "/v1/health" | "/v1/login") {
        return next.run(req).await;
    }
    let user = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .and_then(|t| app.who(t));
    match user {
        Some(name) => {
            req.extensions_mut().insert(User(name));
            next.run(req).await
        }
        None => (StatusCode::UNAUTHORIZED, "wrong or missing token").into_response(),
    }
}

/// Sign in, or create the account when the username is free. Returns a token for this device.
pub async fn login(State(app): State<App>, Json(body): Json<LoginBody>) -> Response {
    let name = body.username.trim().to_string();
    if !valid(&name) || name.len() > 32 {
        return (
            StatusCode::BAD_REQUEST,
            "username: 1 to 32 characters, no slashes or special symbols",
        )
            .into_response();
    }
    if body.password.chars().count() < 8 {
        return (
            StatusCode::BAD_REQUEST,
            "password must be at least 8 characters",
        )
            .into_response();
    }

    let password = body.password;
    // Argon2 hashing is intentionally slow: run it on the blocking pool.
    let result = tokio::task::spawn_blocking(move || {
        let _guard = app.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut accounts = app.accounts.read().unwrap_or_else(|e| e.into_inner()).clone();
        let created = match accounts.get(&name) {
            Some(acc) => {
                if !check_password(&acc.password, &password) {
                    std::thread::sleep(std::time::Duration::from_millis(700));
                    return (
                        StatusCode::UNAUTHORIZED,
                        "wrong password for that username".to_string(),
                    )
                        .into_response();
                }
                false
            }
            None => {
                if !app.signup {
                    return (
                        StatusCode::FORBIDDEN,
                        "new accounts are turned off on this server".to_string(),
                    )
                        .into_response();
                }
                let Some(hash) = hash_password(&password) else {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "could not create the account".to_string(),
                    )
                        .into_response();
                };
                accounts.insert(
                    name.clone(),
                    Account {
                        password: hash,
                        tokens: Vec::new(),
                    },
                );
                true
            }
        };

        let token = new_token();
        if let Some(acc) = accounts.get_mut(&name) {
            acc.tokens.push(sha(&token));
            if acc.tokens.len() > MAX_TOKENS_PER_USER {
                let excess = acc.tokens.len() - MAX_TOKENS_PER_USER;
                acc.tokens.drain(..excess);
            }
        }
        match write_accounts(&app.root, &accounts) {
            Ok(()) => {
                *app.accounts.write().unwrap_or_else(|e| e.into_inner()) = accounts;
                Json(serde_json::json!({ "token": token, "created": created })).into_response()
            }
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        }
    })
    .await;

    result.unwrap_or_else(|_| (StatusCode::INTERNAL_SERVER_ERROR, "login failed").into_response())
}

fn check_password(hash: &str, password: &str) -> bool {
    PasswordHash::new(hash)
        .is_ok_and(|h| argon2::Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
}

fn hash_password(password: &str) -> Option<String> {
    let salt = SaltString::generate(&mut OsRng);
    argon2::Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .ok()
        .map(|h| h.to_string())
}

/// 192 cryptographically random bits as hex, directly from the OS RNG.
fn new_token() -> String {
    let mut buf = [0u8; 24];
    OsRng.fill_bytes(&mut buf);
    hex(&buf)
}
