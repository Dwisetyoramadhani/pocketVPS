use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Multipart, Path as AxumPath, Query, Request, State};
use axum::http::header::AUTHORIZATION;
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use axum::Json;
use chrono::Local;
use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::broadcast;

use crate::models::{
    ApiMessage, ChangePasswordRequest, CreateSiteRequest, DeployZipResponse, FileContentResponse,
    FileEntry, FileListResponse, LogEntry, LoginRequest, LoginResponse, SaveFileRequest,
    SiteConfig, SiteType, StatusResponse, TunnelActionResponse, TunnelStartRequest,
    UpdateSiteRequest,
};
use crate::vhost::{normalize_host, sanitize_relative_path};
use crate::{generate_hex_token, hash_password, starter_site_html, AppState, TunnelHandle};

const PANEL_HTML: &str = include_str!("panel.html");
const MAX_TEXT_FILE_BYTES: u64 = 2 * 1024 * 1024; // 2 MB

/// GET / — Menyajikan Web Hosting Panel UI bawaan
pub async fn handle_panel_ui() -> Html<&'static str> {
    Html(PANEL_HTML)
}

/// Middleware autentikasi untuk semua endpoint `/api/*` (kecuali `/api/auth/login`).
/// Mendukung:
/// 1. Header `X-PocketVPS-Key` (khusus aplikasi Android lokal, tidak bisa dipalsukan via Cloudflare Tunnel)
/// 2. Header `Authorization: Bearer <session_token>` (dari Web Hosting Panel login)
/// 3. Query `?token=<session_token>` (khusus WebSocket browser)
pub async fn auth_middleware(
    State(state): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Response {
    if is_authorized(&state, &req) {
        return next.run(req).await;
    }

    (
        StatusCode::UNAUTHORIZED,
        Json(ApiMessage {
            success: false,
            message: "Unauthorized — silakan login ke PocketVPS Panel.".to_string(),
        }),
    )
        .into_response()
}

fn is_authorized(state: &AppState, req: &Request) -> bool {
    // 1. Cek internal key dari Android app
    if let Some(expected_key) = state.internal_api_key.as_deref() {
        if let Some(provided) = req
            .headers()
            .get("x-pocketvps-key")
            .and_then(|v| v.to_str().ok())
        {
            if provided == expected_key {
                return true;
            }
        }
    }

    // 2. Cek Bearer token dari header Authorization
    if let Some(auth_header) = req.headers().get(AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(token) = auth_header.strip_prefix("Bearer ").map(str::trim) {
            if state.is_valid_session(token) {
                return true;
            }
        }
    }

    // 3. Cek query `?token=...` (untuk WebSocket client dari browser)
    if let Some(query) = req.uri().query() {
        for pair in query.split('&') {
            if let Some(val) = pair.strip_prefix("token=") {
                if state.is_valid_session(val) {
                    return true;
                }
            }
        }
    }

    false
}

/// POST /api/auth/login
pub async fn handle_login(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<LoginRequest>,
) -> impl IntoResponse {
    let (valid, using_default) = {
        let cfg = state.panel_config.read().unwrap();
        let computed = hash_password(&cfg.password_salt, &payload.password);
        (computed == cfg.password_hash, cfg.using_default_password)
    };

    if !valid {
        state.emit_log("WARN", "auth", "Percobaan login Web Panel gagal (password salah).");
        return (
            StatusCode::UNAUTHORIZED,
            Json(LoginResponse {
                success: false,
                token: None,
                using_default_password: using_default,
                message: "Password salah.".to_string(),
            }),
        );
    }

    let token = generate_hex_token(32);
    state.insert_session(token.clone());
    state.emit_log("INFO", "auth", "Sesi login Web Panel baru dibuat.");

    (
        StatusCode::OK,
        Json(LoginResponse {
            success: true,
            token: Some(token),
            using_default_password: using_default,
            message: "Login berhasil.".to_string(),
        }),
    )
}

/// POST /api/auth/change-password
pub async fn handle_change_password(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ChangePasswordRequest>,
) -> impl IntoResponse {
    let new_pw = payload.new_password.trim();
    if new_pw.len() < 6 {
        return (
            StatusCode::BAD_REQUEST,
            Json(ApiMessage {
                success: false,
                message: "Password baru minimal 6 karakter.".to_string(),
            }),
        );
    }

    let current_ok = {
        let cfg = state.panel_config.read().unwrap();
        hash_password(&cfg.password_salt, &payload.current_password) == cfg.password_hash
    };

    if !current_ok {
        return (
            StatusCode::UNAUTHORIZED,
            Json(ApiMessage {
                success: false,
                message: "Password saat ini tidak cocok.".to_string(),
            }),
        );
    }

    let new_salt = generate_hex_token(16);
    let new_hash = hash_password(&new_salt, new_pw);
    let updated_cfg = {
        let mut cfg = state.panel_config.write().unwrap();
        cfg.password_salt = new_salt;
        cfg.password_hash = new_hash;
        cfg.using_default_password = false;
        cfg.clone()
    };

    if let Err(e) = state.save_panel_config(&updated_cfg).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiMessage {
                success: false,
                message: format!("Gagal menyimpan konfigurasi password: {}", e),
            }),
        );
    }

    state.emit_log("INFO", "auth", "Password Web Panel berhasil diperbarui.");
    (
        StatusCode::OK,
        Json(ApiMessage {
            success: true,
            message: "Password Web Panel berhasil diubah.".to_string(),
        }),
    )
}

/// GET /api/status
pub async fn handle_status(State(state): State<Arc<AppState>>) -> Json<StatusResponse> {
    let (tunnel_running, tunnel_pid) = state.refresh_tunnel_state().await;
    let metrics = state
        .metrics
        .read()
        .map(|m| m.clone())
        .unwrap_or_default();

    let (total_sites, active_sites) = state
        .sites
        .read()
        .map(|list| (list.len(), list.iter().filter(|s| s.enabled).count()))
        .unwrap_or((0, 0));

    let using_default_password = state
        .panel_config
        .read()
        .map(|c| c.using_default_password)
        .unwrap_or(true);

    Json(StatusResponse {
        status: "running".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        uptime_seconds: state.started_at.elapsed().as_secs(),
        web_port: state.web_port,
        api_port: state.api_port,
        www_dir: state.www_dir.display().to_string(),
        data_dir: state.data_dir.display().to_string(),
        cpu_usage_percent: metrics.cpu_usage_percent,
        ram_used_mb: metrics.ram_used_mb,
        ram_total_mb: metrics.ram_total_mb,
        ram_usage_percent: metrics.ram_usage_percent,
        tunnel_running,
        tunnel_pid,
        cloudflared_available: state.cloudflared_available(),
        total_sites,
        active_sites,
        using_default_password,
    })
}

/// GET /api/sites
pub async fn handle_list_sites(State(state): State<Arc<AppState>>) -> Json<Vec<SiteConfig>> {
    let sites = state
        .sites
        .read()
        .map(|s| s.clone())
        .unwrap_or_default();
    Json(sites)
}

/// POST /api/sites
pub async fn handle_create_site(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateSiteRequest>,
) -> impl IntoResponse {
    let name = payload.name.trim().to_string();
    let domain = normalize_host(&payload.domain);

    if name.is_empty() || domain.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "success": false,
                "message": "Nama website dan domain wajib diisi."
            })),
        );
    }

    if payload.site_type == SiteType::Proxy {
        let valid_target = payload
            .proxy_target
            .as_deref()
            .map(|t| t.starts_with("http://") || t.starts_with("https://"))
            .unwrap_or(false);
        if !valid_target {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "success": false,
                    "message": "Proxy target harus diawali http:// atau https:// (mis. http://127.0.0.1:8090)."
                })),
            );
        }
    }

    let id = format!("site_{}", generate_hex_token(6));
    let new_site = SiteConfig {
        id: id.clone(),
        name: name.clone(),
        domain: domain.clone(),
        site_type: payload.site_type.clone(),
        spa_mode: payload.spa_mode,
        proxy_target: payload.proxy_target.map(|t| t.trim().to_string()),
        enabled: true,
        is_default: payload.is_default,
        created_at: Local::now().format("%Y-%m-%d %H:%M").to_string(),
    };

    // Validasi duplikasi domain & tambahkan ke state
    let snapshot = {
        let mut sites = state.sites.write().unwrap();
        if sites.iter().any(|s| normalize_host(&s.domain) == domain) {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "success": false,
                    "message": format!("Domain '{}' sudah terdaftar.", domain)
                })),
            );
        }
        if new_site.is_default {
            for s in sites.iter_mut() {
                s.is_default = false;
            }
        }
        sites.push(new_site.clone());
        sites.clone()
    };

    // Jika Static, buat folder root + index.html awal
    if new_site.site_type == SiteType::Static {
        let dir = state.site_root_dir(&new_site);
        if let Err(e) = tokio::fs::create_dir_all(&dir).await {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "success": false,
                    "message": format!("Gagal membuat direktori site: {}", e)
                })),
            );
        }
        let idx = dir.join("index.html");
        let _ = tokio::fs::write(&idx, starter_site_html(&new_site.name, &new_site.domain)).await;
    }

    if let Err(e) = state.save_sites(&snapshot).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "success": false,
                "message": format!("Gagal menyimpan sites.json: {}", e)
            })),
        );
    }

    state.emit_log(
        "INFO",
        "vhost",
        format!("Website baru ditambahkan: {} ({})", new_site.name, new_site.domain),
    );

    (
        StatusCode::CREATED,
        Json(serde_json::json!({
            "success": true,
            "message": format!("Website '{}' ({}) berhasil dibuat.", new_site.name, new_site.domain),
            "site": new_site
        })),
    )
}

/// PUT /api/sites/:id
pub async fn handle_update_site(
    State(state): State<Arc<AppState>>,
    AxumPath(site_id): AxumPath<String>,
    Json(payload): Json<UpdateSiteRequest>,
) -> impl IntoResponse {
    let (updated_site, snapshot) = {
        let mut sites = state.sites.write().unwrap();

        // Cek konflik domain jika domain diubah
        if let Some(ref raw_dom) = payload.domain {
            let norm = normalize_host(raw_dom);
            if norm.is_empty() {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({
                        "success": false,
                        "message": "Domain tidak boleh kosong."
                    })),
                );
            }
            if sites
                .iter()
                .any(|s| s.id != site_id && normalize_host(&s.domain) == norm)
            {
                return (
                    StatusCode::CONFLICT,
                    Json(serde_json::json!({
                        "success": false,
                        "message": format!("Domain '{}' sudah dipakai website lain.", norm)
                    })),
                );
            }
        }

        if payload.is_default == Some(true) {
            for s in sites.iter_mut() {
                s.is_default = false;
            }
        }

        let Some(site) = sites.iter_mut().find(|s| s.id == site_id) else {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({
                    "success": false,
                    "message": "Website tidak ditemukan."
                })),
            );
        };

        if let Some(n) = payload.name {
            if !n.trim().is_empty() {
                site.name = n.trim().to_string();
            }
        }
        if let Some(d) = payload.domain {
            site.domain = normalize_host(&d);
        }
        if let Some(st) = payload.site_type {
            site.site_type = st;
        }
        if let Some(spa) = payload.spa_mode {
            site.spa_mode = spa;
        }
        if let Some(pt) = payload.proxy_target {
            let trimmed = pt.trim().to_string();
            site.proxy_target = if trimmed.is_empty() { None } else { Some(trimmed) };
        }
        if let Some(en) = payload.enabled {
            site.enabled = en;
        }
        if let Some(def) = payload.is_default {
            site.is_default = def;
        }

        (site.clone(), sites.clone())
    };

    if updated_site.site_type == SiteType::Static {
        let _ = tokio::fs::create_dir_all(state.site_root_dir(&updated_site)).await;
    }

    if let Err(e) = state.save_sites(&snapshot).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "success": false,
                "message": format!("Gagal menyimpan perubahan: {}", e)
            })),
        );
    }

    state.emit_log(
        "INFO",
        "vhost",
        format!(
            "Website diperbarui: {} ({}) [enabled={}]",
            updated_site.name, updated_site.domain, updated_site.enabled
        ),
    );

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "success": true,
            "message": "Pengaturan website diperbarui.",
            "site": updated_site
        })),
    )
}

/// DELETE /api/sites/:id
pub async fn handle_delete_site(
    State(state): State<Arc<AppState>>,
    AxumPath(site_id): AxumPath<String>,
) -> impl IntoResponse {
    if site_id == "default" {
        return (
            StatusCode::BAD_REQUEST,
            Json(ApiMessage {
                success: false,
                message: "Website default tidak dapat dihapus (Anda dapat mengubah domain atau file-nya)."
                    .to_string(),
            }),
        );
    }

    let (removed, snapshot) = {
        let mut sites = state.sites.write().unwrap();
        let Some(pos) = sites.iter().position(|s| s.id == site_id) else {
            return (
                StatusCode::NOT_FOUND,
                Json(ApiMessage {
                    success: false,
                    message: "Website tidak ditemukan.".to_string(),
                }),
            );
        };
        let removed = sites.remove(pos);
        // Pastikan selalu ada site default jika site yang dihapus tadinya default
        if removed.is_default {
            if let Some(first) = sites.first_mut() {
                first.is_default = true;
            }
        }
        (removed, sites.clone())
    };

    let dir = state.site_root_dir(&removed);
    let _ = tokio::fs::remove_dir_all(&dir).await;

    if let Err(e) = state.save_sites(&snapshot).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiMessage {
                success: false,
                message: format!("Gagal memperbarui sites.json: {}", e),
            }),
        );
    }

    state.emit_log(
        "INFO",
        "vhost",
        format!("Website dihapus: {} ({})", removed.name, removed.domain),
    );

    (
        StatusCode::OK,
        Json(ApiMessage {
            success: true,
            message: format!("Website '{}' telah dihapus.", removed.name),
        }),
    )
}

/// GET /api/sites/:id/files?path=subdir
pub async fn handle_list_files(
    State(state): State<Arc<AppState>>,
    AxumPath(site_id): AxumPath<String>,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let Some(site) = state.find_site(&site_id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "success": false, "message": "Website tidak ditemukan." })),
        )
            .into_response();
    };

    let raw_rel = params.get("path").map(String::as_str).unwrap_or("");
    let Some(rel_path) = sanitize_relative_path(raw_rel) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "message": "Path tidak valid." })),
        )
            .into_response();
    };

    let root = state.site_root_dir(&site);
    let _ = tokio::fs::create_dir_all(&root).await;
    let target_dir = root.join(&rel_path);

    let mut read_dir = match tokio::fs::read_dir(&target_dir).await {
        Ok(rd) => rd,
        Err(e) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({
                    "success": false,
                    "message": format!("Direktori tidak ditemukan: {}", e)
                })),
            )
                .into_response();
        }
    };

    let mut entries = Vec::new();
    while let Ok(Some(entry)) = read_dir.next_entry().await {
        let name = entry.file_name().to_string_lossy().to_string();
        let meta = match entry.metadata().await {
            Ok(m) => m,
            Err(_) => continue,
        };
        let entry_rel = if rel_path.as_os_str().is_empty() {
            name.clone()
        } else {
            format!("{}/{}", rel_path.to_string_lossy().replace('\\', "/"), name)
        };
        entries.push(FileEntry {
            name,
            path: entry_rel,
            is_dir: meta.is_dir(),
            size: if meta.is_dir() { 0 } else { meta.len() },
        });
    }

    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Json(FileListResponse {
        site_id,
        current_path: rel_path.to_string_lossy().replace('\\', "/"),
        entries,
    })
    .into_response()
}

/// GET /api/sites/:id/file?path=index.html
pub async fn handle_read_file(
    State(state): State<Arc<AppState>>,
    AxumPath(site_id): AxumPath<String>,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let Some(site) = state.find_site(&site_id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "success": false, "message": "Website tidak ditemukan." })),
        )
            .into_response();
    };

    let Some(raw_rel) = params.get("path").map(String::as_str).filter(|s| !s.is_empty()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "message": "Parameter path wajib diisi." })),
        )
            .into_response();
    };

    let Some(rel_path) = sanitize_relative_path(raw_rel) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "message": "Path tidak valid." })),
        )
            .into_response();
    };

    let file_path = state.site_root_dir(&site).join(&rel_path);
    let meta = match tokio::fs::metadata(&file_path).await {
        Ok(m) if m.is_file() => m,
        _ => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "success": false, "message": "File tidak ditemukan." })),
            )
                .into_response();
        }
    };

    if meta.len() > MAX_TEXT_FILE_BYTES {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(serde_json::json!({
                "success": false,
                "message": "File terlalu besar untuk dibuka di editor (maksimal 2 MB)."
            })),
        )
            .into_response();
    }

    match tokio::fs::read_to_string(&file_path).await {
        Ok(content) => Json(FileContentResponse {
            path: rel_path.to_string_lossy().replace('\\', "/"),
            content,
        })
        .into_response(),
        Err(_) => (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Json(serde_json::json!({
                "success": false,
                "message": "File biner tidak dapat diedit sebagai teks UTF-8."
            })),
        )
            .into_response(),
    }
}

/// PUT /api/sites/:id/file
pub async fn handle_save_file(
    State(state): State<Arc<AppState>>,
    AxumPath(site_id): AxumPath<String>,
    Json(payload): Json<SaveFileRequest>,
) -> impl IntoResponse {
    let Some(site) = state.find_site(&site_id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(ApiMessage {
                success: false,
                message: "Website tidak ditemukan.".to_string(),
            }),
        );
    };

    let Some(rel_path) = sanitize_relative_path(&payload.path).filter(|p| !p.as_os_str().is_empty()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(ApiMessage {
                success: false,
                message: "Path file tidak valid.".to_string(),
            }),
        );
    };

    let full_path = state.site_root_dir(&site).join(&rel_path);
    if let Some(parent) = full_path.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }

    match tokio::fs::write(&full_path, payload.content.as_bytes()).await {
        Ok(_) => {
            state.emit_log(
                "INFO",
                "files",
                format!("File disimpan: [{}] {}", site.domain, rel_path.display()),
            );
            (
                StatusCode::OK,
                Json(ApiMessage {
                    success: true,
                    message: format!("File '{}' berhasil disimpan.", rel_path.display()),
                }),
            )
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiMessage {
                success: false,
                message: format!("Gagal menyimpan file: {}", e),
            }),
        ),
    }
}

/// DELETE /api/sites/:id/file?path=...
pub async fn handle_delete_file(
    State(state): State<Arc<AppState>>,
    AxumPath(site_id): AxumPath<String>,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let Some(site) = state.find_site(&site_id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(ApiMessage {
                success: false,
                message: "Website tidak ditemukan.".to_string(),
            }),
        );
    };

    let Some(rel_path) = params
        .get("path")
        .and_then(|p| sanitize_relative_path(p))
        .filter(|p| !p.as_os_str().is_empty())
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(ApiMessage {
                success: false,
                message: "Path file tidak valid.".to_string(),
            }),
        );
    };

    let full_path = state.site_root_dir(&site).join(&rel_path);
    let res = match tokio::fs::metadata(&full_path).await {
        Ok(m) if m.is_dir() => tokio::fs::remove_dir_all(&full_path).await,
        Ok(_) => tokio::fs::remove_file(&full_path).await,
        Err(_) => {
            return (
                StatusCode::NOT_FOUND,
                Json(ApiMessage {
                    success: false,
                    message: "File/folder tidak ditemukan.".to_string(),
                }),
            );
        }
    };

    match res {
        Ok(_) => {
            state.emit_log(
                "INFO",
                "files",
                format!("Dihapus: [{}] {}", site.domain, rel_path.display()),
            );
            (
                StatusCode::OK,
                Json(ApiMessage {
                    success: true,
                    message: format!("'{}' berhasil dihapus.", rel_path.display()),
                }),
            )
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiMessage {
                success: false,
                message: format!("Gagal menghapus: {}", e),
            }),
        ),
    }
}

/// POST /api/sites/:id/upload-zip
/// Multipart fields: `file` (ZIP), optional `clean` ("true"/"false"), optional `unwrap` ("true"/"false")
pub async fn handle_upload_zip(
    State(state): State<Arc<AppState>>,
    AxumPath(site_id): AxumPath<String>,
    mut multipart: Multipart,
) -> impl IntoResponse {
    let Some(site) = state.find_site(&site_id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(DeployZipResponse {
                success: false,
                message: "Website tidak ditemukan.".to_string(),
                extracted_files: 0,
            }),
        );
    };

    let mut zip_bytes: Option<Vec<u8>> = None;
    let mut clean_before = true;
    let mut unwrap_single_dir = true;

    while let Ok(Some(field)) = multipart.next_field().await {
        let field_name = field.name().unwrap_or_default().to_string();
        match field_name.as_str() {
            "file" => match field.bytes().await {
                Ok(b) => zip_bytes = Some(b.to_vec()),
                Err(e) => {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(DeployZipResponse {
                            success: false,
                            message: format!("Gagal membaca file ZIP: {}", e),
                            extracted_files: 0,
                        }),
                    );
                }
            },
            "clean" => {
                if let Ok(txt) = field.text().await {
                    clean_before = txt.trim().eq_ignore_ascii_case("true") || txt.trim() == "1";
                }
            }
            "unwrap" => {
                if let Ok(txt) = field.text().await {
                    unwrap_single_dir =
                        txt.trim().eq_ignore_ascii_case("true") || txt.trim() == "1";
                }
            }
            _ => {}
        }
    }

    let Some(bytes) = zip_bytes else {
        return (
            StatusCode::BAD_REQUEST,
            Json(DeployZipResponse {
                success: false,
                message: "Field multipart 'file' (.zip) tidak ditemukan.".to_string(),
                extracted_files: 0,
            }),
        );
    };

    let dest_root = state.site_root_dir(&site);
    let result = tokio::task::spawn_blocking(move || {
        extract_zip_safely(&bytes, &dest_root, clean_before, unwrap_single_dir)
    })
    .await;

    match result {
        Ok(Ok(count)) => {
            state.emit_log(
                "INFO",
                "deploy",
                format!(
                    "Deploy ZIP sukses untuk {} ({} file diekstrak)",
                    site.domain, count
                ),
            );
            (
                StatusCode::OK,
                Json(DeployZipResponse {
                    success: true,
                    message: format!("Berhasil mengekstrak {} file ke '{}'.", count, site.domain),
                    extracted_files: count,
                }),
            )
        }
        Ok(Err(e)) => {
            state.emit_log("ERROR", "deploy", format!("Deploy ZIP gagal: {}", e));
            (
                StatusCode::BAD_REQUEST,
                Json(DeployZipResponse {
                    success: false,
                    message: format!("Ekstraksi ZIP gagal: {}", e),
                    extracted_files: 0,
                }),
            )
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(DeployZipResponse {
                success: false,
                message: format!("Worker ekstraksi gagal: {}", e),
                extracted_files: 0,
            }),
        ),
    }
}

fn extract_zip_safely(
    bytes: &[u8],
    dest_root: &Path,
    clean_before: bool,
    unwrap_single_dir: bool,
) -> Result<usize, String> {
    let reader = Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(reader).map_err(|e| format!("ZIP tidak valid: {}", e))?;

    // Deteksi apakah seluruh isi ZIP berada dalam satu folder root tunggal (mis. dist/ atau repo-main/)
    let mut common_top_dir: Option<String> = None;
    let mut single_top = unwrap_single_dir;

    if single_top {
        for i in 0..archive.len() {
            let entry = archive.by_index(i).map_err(|e| e.to_string())?;
            let Some(enclosed) = entry.enclosed_name() else {
                continue;
            };
            let Some(clean) = sanitize_relative_path(&enclosed.to_string_lossy()) else {
                continue;
            };
            let mut comps = clean.components();
            let Some(first) = comps.next() else {
                continue;
            };
            let first_str = first.as_os_str().to_string_lossy().to_string();
            if first_str == "__MACOSX" || first_str.starts_with('.') {
                continue;
            }
            // Jika ada file langsung di root ZIP (tanpa folder), jangan unwrap
            if comps.next().is_none() && !entry.is_dir() {
                single_top = false;
                break;
            }
            match &common_top_dir {
                None => common_top_dir = Some(first_str),
                Some(existing) if existing != &first_str => {
                    single_top = false;
                    break;
                }
                _ => {}
            }
        }
    }

    let strip_prefix = if single_top { common_top_dir } else { None };

    if clean_before && dest_root.exists() {
        for item in std::fs::read_dir(dest_root).map_err(|e| e.to_string())? {
            let item = item.map_err(|e| e.to_string())?;
            let p = item.path();
            if p.is_dir() {
                let _ = std::fs::remove_dir_all(&p);
            } else {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
    std::fs::create_dir_all(dest_root).map_err(|e| e.to_string())?;

    let mut extracted_files = 0usize;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(enclosed) = entry.enclosed_name() else {
            continue;
        };
        let Some(mut rel) = sanitize_relative_path(&enclosed.to_string_lossy()) else {
            continue;
        };

        // Skip junk macOS
        if rel
            .components()
            .next()
            .map(|c| c.as_os_str() == "__MACOSX")
            .unwrap_or(false)
        {
            continue;
        }

        if let Some(ref prefix) = strip_prefix {
            if let Ok(stripped) = rel.strip_prefix(prefix) {
                rel = stripped.to_path_buf();
            }
        }

        if rel.as_os_str().is_empty() {
            continue;
        }

        let out_path: PathBuf = dest_root.join(&rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out_file = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
            extracted_files += 1;
        }
    }

    Ok(extracted_files)
}

/// POST /api/tunnel/start
pub async fn handle_tunnel_start(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<TunnelStartRequest>,
) -> impl IntoResponse {
    let token = payload.token.trim().to_string();
    if token.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(TunnelActionResponse {
                success: false,
                message: "Token Cloudflare Tunnel tidak boleh kosong.".to_string(),
                tunnel_running: false,
                tunnel_pid: None,
            }),
        );
    }

    let Some(bin_path) = state.cloudflared_bin.clone() else {
        state.emit_log(
            "ERROR",
            "tunnel",
            "Argumen --cloudflared-bin belum dikonfigurasi.",
        );
        return (
            StatusCode::PRECONDITION_FAILED,
            Json(TunnelActionResponse {
                success: false,
                message: "Binary cloudflared belum dikonfigurasi (--cloudflared-bin).".to_string(),
                tunnel_running: false,
                tunnel_pid: None,
            }),
        );
    };

    if !bin_path.is_file() {
        let msg = format!(
            "Binary cloudflared tidak ditemukan di: {}",
            bin_path.display()
        );
        state.emit_log("ERROR", "tunnel", &msg);
        return (
            StatusCode::NOT_FOUND,
            Json(TunnelActionResponse {
                success: false,
                message: msg,
                tunnel_running: false,
                tunnel_pid: None,
            }),
        );
    }

    let _ = state.stop_tunnel_process().await;

    // Workaround bug Go DNS di Android (tidak ada /etc/resolv.conf sehingga cloudflared
    // query ke [::1]:53 dan gagal). Rust me-resolve edge Cloudflare via Bionic/UDP 1.1.1.1
    // lalu meneruskannya langsung lewat flag `--edge`.
    let edges = resolve_cloudflare_edges(&state).await;

    state.emit_log(
        "INFO",
        "tunnel",
        format!(
            "Menjalankan Cloudflare Tunnel ({}) via {} edge -> target http://127.0.0.1:{}",
            bin_path.display(),
            edges.len(),
            state.web_port
        ),
    );

    let mut cmd = Command::new(&bin_path);
    cmd.args([
        "tunnel",
        "--no-autoupdate",
        "--protocol",
        "http2",
        "--edge-ip-version",
        "4",
    ]);
    for edge in &edges {
        cmd.args(["--edge", edge]);
    }
    cmd.args(["run", "--token", &token])
        .env("SSL_CERT_DIR", "/system/etc/security/cacerts")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    match cmd.spawn() {
        Ok(mut child) => {
            let pid = child.id();

            if let Some(stdout) = child.stdout.take() {
                let st = Arc::clone(&state);
                tokio::spawn(async move {
                    let mut reader = BufReader::new(stdout).lines();
                    while let Ok(Some(line)) = reader.next_line().await {
                        if !line.trim().is_empty() {
                            st.emit_log("TUNNEL", "cloudflared", line);
                        }
                    }
                });
            }

            if let Some(stderr) = child.stderr.take() {
                let st = Arc::clone(&state);
                tokio::spawn(async move {
                    let mut reader = BufReader::new(stderr).lines();
                    while let Ok(Some(line)) = reader.next_line().await {
                        if !line.trim().is_empty() {
                            let level = if line.contains("ERR") || line.contains("error") {
                                "ERROR"
                            } else {
                                "TUNNEL"
                            };
                            st.emit_log(level, "cloudflared", line);
                        }
                    }
                });
            }

            {
                let mut guard = state.tunnel.lock().await;
                *guard = Some(TunnelHandle { child, pid });
            }

            state.emit_log(
                "INFO",
                "tunnel",
                format!(
                    "Cloudflare Tunnel berhasil dijalankan (PID: {})",
                    pid.map(|p| p.to_string())
                        .unwrap_or_else(|| "unknown".into())
                ),
            );

            (
                StatusCode::OK,
                Json(TunnelActionResponse {
                    success: true,
                    message: "Cloudflare Tunnel berhasil dimulai.".to_string(),
                    tunnel_running: true,
                    tunnel_pid: pid,
                }),
            )
        }
        Err(e) => {
            let msg = format!("Gagal menjalankan cloudflared: {}", e);
            state.emit_log("ERROR", "tunnel", &msg);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(TunnelActionResponse {
                    success: false,
                    message: msg,
                    tunnel_running: false,
                    tunnel_pid: None,
                }),
            )
        }
    }
}

/// POST /api/tunnel/stop
pub async fn handle_tunnel_stop(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    match state.stop_tunnel_process().await {
        Ok(was_running) => {
            let msg = if was_running {
                "Cloudflare Tunnel berhasil dihentikan."
            } else {
                "Cloudflare Tunnel memang sedang tidak aktif."
            };
            (
                StatusCode::OK,
                Json(TunnelActionResponse {
                    success: true,
                    message: msg.to_string(),
                    tunnel_running: false,
                    tunnel_pid: None,
                }),
            )
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(TunnelActionResponse {
                success: false,
                message: e,
                tunnel_running: false,
                tunnel_pid: None,
            }),
        ),
    }
}

/// WS /api/logs
pub async fn handle_logs_ws(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| stream_logs(socket, state))
}

async fn stream_logs(socket: WebSocket, state: Arc<AppState>) {
    let (mut ws_sender, mut ws_receiver) = socket.split();

    for entry in state.recent_logs() {
        if let Ok(json) = serde_json::to_string(&entry) {
            if ws_sender.send(Message::Text(json)).await.is_err() {
                return;
            }
        }
    }

    let mut rx = state.log_tx.subscribe();

    loop {
        tokio::select! {
            recv_res = rx.recv() => {
                match recv_res {
                    Ok(entry) => {
                        if let Ok(json) = serde_json::to_string(&entry) {
                            if ws_sender.send(Message::Text(json)).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(skipped)) => {
                        let warn_entry = LogEntry {
                            timestamp: Local::now().format("%H:%M:%S").to_string(),
                            level: "WARN".to_string(),
                            source: "ws".to_string(),
                            message: format!("Melewati {} baris log karena buffer penuh", skipped),
                        };
                        if let Ok(json) = serde_json::to_string(&warn_entry) {
                            if ws_sender.send(Message::Text(json)).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            client_msg = ws_receiver.next() => {
                match client_msg {
                    Some(Ok(Message::Ping(payload))) => {
                        if ws_sender.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

/// Me-resolve alamat IPv4 Edge Cloudflare (`region1/region2.v2.argotunnel.com:7844`)
/// dari sisi Rust (Bionic native DNS -> fallback UDP DNS 1.1.1.1 / 8.8.8.8 -> fallback anycast)
/// untuk mem-bypass bug Go DNS `[::1]:53 connection refused` pada binary Linux `cloudflared` di Android.
async fn resolve_cloudflare_edges(state: &AppState) -> Vec<String> {
    const EDGE_HOSTS: [&str; 2] = [
        "region1.v2.argotunnel.com",
        "region2.v2.argotunnel.com",
    ];
    const EDGE_PORT: u16 = 7844;

    let mut edges: Vec<String> = Vec::new();

    // 1. Coba DNS native Android (Bionic libc via tokio::net::lookup_host)
    for host in EDGE_HOSTS {
        if let Ok(Ok(addrs)) = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            tokio::net::lookup_host((host, EDGE_PORT)),
        )
        .await
        {
            let mut per_region = 0usize;
            for addr in addrs {
                if let std::net::SocketAddr::V4(v4) = addr {
                    let s = format!("{}:{}", v4.ip(), EDGE_PORT);
                    if !edges.contains(&s) {
                        edges.push(s);
                        per_region += 1;
                        if per_region >= 2 {
                            break;
                        }
                    }
                }
            }
        }
    }

    // 2. Fallback: raw UDP DNS A-record langsung ke 1.1.1.1:53 dan 8.8.8.8:53
    if edges.is_empty() {
        for dns_server in ["1.1.1.1:53", "8.8.8.8:53"] {
            for host in EDGE_HOSTS {
                if let Ok(ips) = udp_dns_lookup_a(dns_server, host).await {
                    for ip in ips.into_iter().take(2) {
                        let s = format!("{}:{}", ip, EDGE_PORT);
                        if !edges.contains(&s) {
                            edges.push(s);
                        }
                    }
                }
            }
            if !edges.is_empty() {
                break;
            }
        }
    }

    // 3. Fallback terakhir: Cloudflare official tunnel anycast edge IPs
    if edges.is_empty() {
        edges = vec![
            "198.41.192.167:7844".to_string(),
            "198.41.192.67:7844".to_string(),
            "198.41.200.193:7844".to_string(),
            "198.41.200.13:7844".to_string(),
        ];
        state.emit_log(
            "WARN",
            "tunnel",
            "Menggunakan fallback Cloudflare anycast edge IPs.",
        );
    } else {
        state.emit_log(
            "INFO",
            "tunnel",
            format!("Resolved Cloudflare Edge: {}", edges.join(", ")),
        );
    }

    edges
}

/// Query DNS A-record (IPv4) minimal lewat UDP langsung tanpa bergantung pada `/etc/resolv.conf`.
async fn udp_dns_lookup_a(dns_server: &str, domain: &str) -> Result<Vec<std::net::Ipv4Addr>, String> {
    let socket = tokio::net::UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(|e| e.to_string())?;
    socket.connect(dns_server).await.map_err(|e| e.to_string())?;

    // Header DNS (12 byte): ID=0x1337, RD=1 (0x0100), QDCOUNT=1
    let mut query: Vec<u8> = vec![
        0x13, 0x37, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ];
    for label in domain.split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            return Err("Invalid DNS label".to_string());
        }
        query.push(bytes.len() as u8);
        query.extend_from_slice(bytes);
    }
    query.push(0x00); // root label
    query.extend_from_slice(&[0x00, 0x01]); // QTYPE = A (1)
    query.extend_from_slice(&[0x00, 0x01]); // QCLASS = IN (1)

    socket.send(&query).await.map_err(|e| e.to_string())?;

    let mut buf = [0u8; 512];
    let n = tokio::time::timeout(std::time::Duration::from_secs(3), socket.recv(&mut buf))
        .await
        .map_err(|_| "DNS timeout".to_string())?
        .map_err(|e| e.to_string())?;

    if n < 12 {
        return Err("DNS response too short".to_string());
    }

    let qdcount = u16::from_be_bytes([buf[4], buf[5]]);
    let ancount = u16::from_be_bytes([buf[6], buf[7]]);

    let mut pos = 12usize;
    for _ in 0..qdcount {
        pos = skip_dns_name(&buf[..n], pos).ok_or("Malformed question")?;
        if pos + 4 > n {
            return Err("Truncated question".to_string());
        }
        pos += 4;
    }

    let mut results = Vec::new();
    for _ in 0..ancount {
        pos = skip_dns_name(&buf[..n], pos).ok_or("Malformed answer")?;
        if pos + 10 > n {
            break;
        }
        let rtype = u16::from_be_bytes([buf[pos], buf[pos + 1]]);
        let rdlen = u16::from_be_bytes([buf[pos + 8], buf[pos + 9]]) as usize;
        pos += 10;
        if pos + rdlen > n {
            break;
        }
        if rtype == 1 && rdlen == 4 {
            results.push(std::net::Ipv4Addr::new(
                buf[pos],
                buf[pos + 1],
                buf[pos + 2],
                buf[pos + 3],
            ));
        }
        pos += rdlen;
    }

    Ok(results)
}

fn skip_dns_name(packet: &[u8], mut pos: usize) -> Option<usize> {
    let mut jumps = 0;
    while pos < packet.len() {
        let len = packet[pos];
        if len == 0 {
            return Some(pos + 1);
        }
        // Compression pointer (2 MSB = 11)
        if (len & 0xC0) == 0xC0 {
            if pos + 1 >= packet.len() {
                return None;
            }
            return Some(pos + 2);
        }
        pos += 1 + (len as usize);
        jumps += 1;
        if jumps > 128 {
            return None;
        }
    }
    None
}
