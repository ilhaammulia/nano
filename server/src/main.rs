//! Nano cloud save server.
//!
//! A tiny self-hosted service: devices upload a save (memory card, save state, PSP save folder)
//! as a zip and download the newest one before playing. One shared token protects it.
//!
//! Every person has their own account and their own saves, so one server can serve a whole
//! household. Accounts are created from the Nano app: it sends a username and password, and
//! if the username is new the server creates the account (turn that off with NANO_SIGNUP=off).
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
//!   POST /v1/login                  {"username","password","device"} -> {"token","created"}
//!                                   creates the account when the username is free
//!   GET  /v1/saves                  list your saves          (Authorization: Bearer <token>)
//!   GET  /v1/saves/{kind}/{name}    download one save
//!   PUT  /v1/saves/{kind}/{name}    upload one save (headers below)
//!
//! PUT headers: X-Nano-Hash (sha256 of the body), X-Nano-Base (hash the device last synced,
//! optional), X-Nano-Device, X-Nano-Dir ("1" when the save is a folder).
//! If the server copy changed since X-Nano-Base the answer is 409 and nothing is overwritten.

use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Extension, Path as UrlPath, Request, State},
    http::{header, HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

/// Older versions kept per save, so a bad upload can always be rolled back by hand.
const KEEP_VERSIONS: usize = 5;
const MAX_BODY: usize = 1024 * 1024 * 1024;

#[derive(Clone)]
struct App {
    root: Arc<PathBuf>,
    signup: bool,
    /// Serializes writes so two devices cannot interleave on one save.
    write_lock: Arc<Mutex<()>>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Meta {
    key: String,
    hash: String,
    size: u64,
    modified: u64,
    device: String,
    dir: bool,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Kinds and names become folder and file names, so keep them plain.
fn valid(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= 200
        && part != "."
        && part != ".."
        && !part.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

/// The signed-in user, put on the request by `auth`.
#[derive(Clone)]
struct User(String);

fn sha(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

/// One account: an argon2 password hash and the hashes of its device tokens.
#[derive(Serialize, Deserialize, Default, Clone)]
struct Account {
    password: String,
    #[serde(default)]
    tokens: Vec<String>,
}

fn accounts_file(root: &Path) -> PathBuf {
    root.join("accounts.json")
}

fn read_accounts(root: &Path) -> BTreeMap<String, Account> {
    fs::read(accounts_file(root)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write_accounts(root: &Path, accounts: &BTreeMap<String, Account>) -> std::io::Result<()> {
    let tmp = root.join("accounts.json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(accounts).unwrap_or_default())?;
    fs::rename(tmp, accounts_file(root))
}

impl App {
    fn folder(&self, user: &str, kind: &str) -> PathBuf {
        self.root.join("users").join(user).join("saves").join(kind)
    }
    fn blob(&self, user: &str, kind: &str, name: &str) -> PathBuf {
        self.folder(user, kind).join(format!("{name}.zip"))
    }
    fn meta_path(&self, user: &str, kind: &str, name: &str) -> PathBuf {
        self.folder(user, kind).join(format!("{name}.json"))
    }
    fn read_meta(&self, user: &str, kind: &str, name: &str) -> Option<Meta> {
        serde_json::from_slice(&fs::read(self.meta_path(user, kind, name)).ok()?).ok()
    }
    /// Who owns this token? Accounts are re-read on every request.
    fn who(&self, token: &str) -> Option<String> {
        let digest = sha(token);
        read_accounts(&self.root).into_iter().find(|(_, a)| a.tokens.contains(&digest)).map(|(name, _)| name)
    }
}

async fn auth(State(app): State<App>, mut req: Request, next: Next) -> Response {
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

#[derive(Deserialize)]
struct LoginBody {
    username: String,
    password: String,
}

fn check_password(hash: &str, password: &str) -> bool {
    use argon2::password_hash::{PasswordHash, PasswordVerifier};
    PasswordHash::new(hash).map(|h| argon2::Argon2::default().verify_password(password.as_bytes(), &h).is_ok()).unwrap_or(false)
}

fn hash_password(password: &str) -> Option<String> {
    use argon2::password_hash::{rand_core::OsRng, PasswordHasher, SaltString};
    let salt = SaltString::generate(&mut OsRng);
    argon2::Argon2::default().hash_password(password.as_bytes(), &salt).ok().map(|h| h.to_string())
}

/// Sign in, or create the account when the username is free. Returns a token for this device.
async fn login(State(app): State<App>, Json(body): Json<LoginBody>) -> Response {
    let name = body.username.trim().to_string();
    if !valid(&name) || name.len() > 32 {
        return (StatusCode::BAD_REQUEST, "username: 1 to 32 characters, no slashes or special symbols").into_response();
    }
    if body.password.chars().count() < 8 {
        return (StatusCode::BAD_REQUEST, "password must be at least 8 characters").into_response();
    }
    let password = body.password;
    // Hashing is slow on purpose: keep it off the async threads.
    let result = tokio::task::spawn_blocking(move || {
        let _guard = app.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut accounts = read_accounts(&app.root);
        let created = match accounts.get(&name) {
            Some(acc) => {
                if !check_password(&acc.password, &password) {
                    std::thread::sleep(std::time::Duration::from_millis(700));
                    return (StatusCode::UNAUTHORIZED, "wrong password for that username".to_string()).into_response();
                }
                false
            }
            None => {
                if !app.signup {
                    return (StatusCode::FORBIDDEN, "new accounts are turned off on this server".to_string()).into_response();
                }
                let Some(hash) = hash_password(&password) else {
                    return (StatusCode::INTERNAL_SERVER_ERROR, "could not create the account".to_string()).into_response();
                };
                accounts.insert(name.clone(), Account { password: hash, tokens: Vec::new() });
                true
            }
        };
        let token = new_token();
        let acc = accounts.get_mut(&name).expect("account exists");
        acc.tokens.push(sha(&token));
        // One token per signed-in device; forget the oldest beyond 20.
        while acc.tokens.len() > 20 {
            acc.tokens.remove(0);
        }
        match write_accounts(&app.root, &accounts) {
            Ok(()) => Json(serde_json::json!({ "token": token, "created": created })).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        }
    })
    .await;
    result.unwrap_or_else(|_| (StatusCode::INTERNAL_SERVER_ERROR, "login failed").into_response())
}

async fn list(State(app): State<App>, Extension(user): Extension<User>) -> Json<Vec<Meta>> {
    let mut out = Vec::new();
    let base = app.root.join("users").join(&user.0).join("saves");
    if let Ok(kinds) = fs::read_dir(&base) {
        for kind in kinds.flatten() {
            if let Ok(files) = fs::read_dir(kind.path()) {
                for f in files.flatten() {
                    let p = f.path();
                    if p.extension().map(|e| e == "json").unwrap_or(false) {
                        if let Some(m) = fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Meta>(&b).ok()) {
                            out.push(m);
                        }
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    Json(out)
}

async fn download(
    State(app): State<App>,
    Extension(user): Extension<User>,
    UrlPath((kind, name)): UrlPath<(String, String)>,
) -> Response {
    if !valid(&kind) || !valid(&name) {
        return (StatusCode::BAD_REQUEST, "bad name").into_response();
    }
    match fs::read(app.blob(&user.0, &kind, &name)) {
        Ok(bytes) => bytes.into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "no such save").into_response(),
    }
}

fn header_str(h: &HeaderMap, name: &str) -> String {
    h.get(name).and_then(|v| v.to_str().ok()).unwrap_or("").trim().to_string()
}

async fn upload(
    State(app): State<App>,
    Extension(user): Extension<User>,
    UrlPath((kind, name)): UrlPath<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !valid(&kind) || !valid(&name) {
        return (StatusCode::BAD_REQUEST, "bad name").into_response();
    }
    let hash = hex(&Sha256::digest(&body));
    let claimed = header_str(&headers, "x-nano-hash");
    if !claimed.is_empty() && !claimed.eq_ignore_ascii_case(&hash) {
        return (StatusCode::BAD_REQUEST, "upload was damaged (hash mismatch)").into_response();
    }
    let base = header_str(&headers, "x-nano-base");
    let device = header_str(&headers, "x-nano-device");
    let dir = header_str(&headers, "x-nano-dir") == "1";

    let _guard = app.write_lock.lock().unwrap_or_else(|e| e.into_inner());
    let current = app.read_meta(&user.0, &kind, &name);
    if let Some(cur) = &current {
        if cur.hash == hash {
            return (StatusCode::OK, Json(cur.clone())).into_response();
        }
        if cur.hash != base {
            return (StatusCode::CONFLICT, Json(cur.clone())).into_response();
        }
    }

    let folder = app.folder(&user.0, &kind);
    if let Err(e) = fs::create_dir_all(&folder) {
        return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
    }
    if current.is_some() {
        keep_version(&app, &user.0, &kind, &name);
    }
    let meta = Meta {
        key: format!("{kind}/{name}"),
        hash,
        size: body.len() as u64,
        modified: now(),
        device,
        dir,
    };
    let tmp = folder.join(format!("{name}.zip.tmp"));
    let result = fs::write(&tmp, &body)
        .and_then(|_| fs::rename(&tmp, app.blob(&user.0, &kind, &name)))
        .and_then(|_| fs::write(app.meta_path(&user.0, &kind, &name), serde_json::to_vec_pretty(&meta).unwrap_or_default()));
    match result {
        Ok(()) => (StatusCode::OK, Json(meta)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// Copy the current save into versions/ and drop the oldest beyond KEEP_VERSIONS.
fn keep_version(app: &App, user: &str, kind: &str, name: &str) {
    let dir = app.root.join("users").join(user).join("versions").join(kind).join(name);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let _ = fs::copy(app.blob(user, kind, name), dir.join(format!("{}.zip", now())));
    let mut files: Vec<PathBuf> = fs::read_dir(&dir).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    files.sort();
    while files.len() > KEEP_VERSIONS {
        let _ = fs::remove_file(files.remove(0));
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn router(app: App) -> Router {
    Router::new()
        .route("/v1/health", get(|| async { "ok" }))
        .route("/v1/login", axum::routing::post(login))
        .route("/v1/saves", get(list))
        .route("/v1/saves/:kind/:name", get(download).put(upload))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(app.clone(), auth))
        .with_state(app)
}

/// `nano-server user list|remove`. Returns true when it handled the command line.
fn user_command(root: &Path, args: &[String]) -> bool {
    if args.first().map(String::as_str) != Some("user") {
        return false;
    }
    let mut accounts = read_accounts(root);
    match (args.get(1).map(String::as_str), args.get(2)) {
        (Some("remove"), Some(name)) => {
            if accounts.remove(name.as_str()).is_some() {
                let _ = write_accounts(root, &accounts);
                println!("Removed '{name}'. Their saves are still in {}/users/{name}.", root.display());
            } else {
                eprintln!("no user called '{name}'");
                std::process::exit(1);
            }
        }
        (Some("list"), _) => {
            if accounts.is_empty() {
                println!("No users yet. They are created from the Nano app.");
            }
            for (name, acc) in &accounts {
                println!("{name}  ({} signed-in device(s))", acc.tokens.len());
            }
        }
        _ => {
            eprintln!("usage: nano-server user list | remove <name>");
            std::process::exit(2);
        }
    }
    true
}

/// 192 random bits as hex, from the operating system.
fn new_token() -> String {
    let mut buf = [0u8; 24];
    let ok = fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut buf)).is_ok();
    if !ok {
        // Windows: mix clock, process id and a fresh hasher seed.
        use std::hash::{BuildHasher, Hasher};
        for chunk in buf.chunks_mut(8) {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
            h.write_u32(std::process::id());
            let v = h.finish().to_le_bytes();
            chunk.copy_from_slice(&v[..chunk.len()]);
        }
    }
    hex(&buf)
}

#[tokio::main]
async fn main() {
    let root = PathBuf::from(std::env::var("NANO_DATA").unwrap_or_else(|_| "nano-data".into()));
    let args: Vec<String> = std::env::args().skip(1).collect();
    if user_command(&root, &args) {
        return;
    }
    fs::create_dir_all(&root).expect("cannot create data folder");
    let signup = !std::env::var("NANO_SIGNUP").map(|v| v.eq_ignore_ascii_case("off")).unwrap_or(false);
    let bind = std::env::var("NANO_BIND").unwrap_or_else(|_| "0.0.0.0:8787".into());
    let app = App { root: Arc::new(root.clone()), signup, write_lock: Arc::new(Mutex::new(())) };
    let listener = tokio::net::TcpListener::bind(&bind).await.unwrap_or_else(|e| {
        eprintln!("cannot listen on {bind}: {e}");
        std::process::exit(1);
    });
    println!("nano-server listening on {bind}, data in {}, sign-up {}", root.display(), if signup { "on" } else { "off" });
    axum::serve(listener, router(app)).await.expect("server stopped");
}
