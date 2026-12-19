//! Save listing, download, upload, and rolling version backups.

use crate::auth::User;
use crate::state::{hex, now, valid, write_json_atomic, App, Meta, KEEP_VERSIONS};
use axum::{
    body::Bytes,
    extract::{Extension, Path as UrlPath, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};

fn header_str(h: &HeaderMap, name: &str) -> String {
    h.get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .trim()
        .to_string()
}

pub async fn list(State(app): State<App>, Extension(user): Extension<User>) -> Json<Vec<Meta>> {
    let out = tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        let base = app.root.join("users").join(&user.0).join("saves");
        if let Ok(kinds) = fs::read_dir(&base) {
            for kind in kinds.flatten() {
                if let Ok(files) = fs::read_dir(kind.path()) {
                    for f in files.flatten() {
                        let p = f.path();
                        if p.extension().is_some_and(|e| e == "json") {
                            if let Some(m) = fs::read(&p)
                                .ok()
                                .and_then(|b| serde_json::from_slice::<Meta>(&b).ok())
                            {
                                out.push(m);
                            }
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| a.key.cmp(&b.key));
        out
    })
    .await
    .unwrap_or_default();
    Json(out)
}

pub async fn download(
    State(app): State<App>,
    Extension(user): Extension<User>,
    UrlPath((kind, name)): UrlPath<(String, String)>,
) -> Response {
    if !valid(&kind) || !valid(&name) {
        return (StatusCode::BAD_REQUEST, "bad name").into_response();
    }
    let path = app.blob(&user.0, &kind, &name);
    let read = tokio::task::spawn_blocking(move || fs::read(path)).await;
    match read {
        Ok(Ok(bytes)) => bytes.into_response(),
        _ => (StatusCode::NOT_FOUND, "no such save").into_response(),
    }
}

pub async fn upload(
    State(app): State<App>,
    Extension(user): Extension<User>,
    UrlPath((kind, name)): UrlPath<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !valid(&kind) || !valid(&name) {
        return (StatusCode::BAD_REQUEST, "bad name").into_response();
    }
    let claimed = header_str(&headers, "x-nano-hash");
    let base = header_str(&headers, "x-nano-base");
    let device = header_str(&headers, "x-nano-device");
    let dir = header_str(&headers, "x-nano-dir") == "1";

    let res = tokio::task::spawn_blocking(move || {
        let hash = hex(&Sha256::digest(&body));
        if !claimed.is_empty() && !claimed.eq_ignore_ascii_case(&hash) {
            return (StatusCode::BAD_REQUEST, "upload was damaged (hash mismatch)").into_response();
        }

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
            .and_then(|_| write_json_atomic(&app.meta_path(&user.0, &kind, &name), &meta));
        match result {
            Ok(()) => (StatusCode::OK, Json(meta)).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        }
    })
    .await;

    res.unwrap_or_else(|_| (StatusCode::INTERNAL_SERVER_ERROR, "upload failed").into_response())
}

/// Copy the current save into versions/ and drop the oldest beyond KEEP_VERSIONS.
fn keep_version(app: &App, user: &str, kind: &str, name: &str) {
    let dir = app
        .root
        .join("users")
        .join(user)
        .join("versions")
        .join(kind)
        .join(name);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let _ = fs::copy(app.blob(user, kind, name), dir.join(format!("{}.zip", now())));
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .map(|rd| rd.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    files.sort();
    while files.len() > KEEP_VERSIONS {
        let _ = fs::remove_file(files.remove(0));
    }
}
