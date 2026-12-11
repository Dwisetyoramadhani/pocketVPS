use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, HOST};
use axum::http::{HeaderName, HeaderValue, StatusCode, Uri};
use axum::response::{Html, IntoResponse, Response};

use crate::models::{SiteConfig, SiteType};
use crate::AppState;

/// Router utama Virtual Host untuk port 8080.
/// Menentukan situs tujuan berdasarkan HTTP `Host` header (exact match -> wildcard -> default).
pub async fn handle_vhost(State(state): State<Arc<AppState>>, req: Request) -> Response {
    let raw_host = req
        .headers()
        .get(HOST)
        .and_then(|v| v.to_str().ok())
        .or_else(|| req.uri().host())
        .unwrap_or_default()
        .to_string();

    let host = normalize_host(&raw_host);
    let site = resolve_site(&state, &host);

    let Some(site) = site else {
        return (
            StatusCode::NOT_FOUND,
            Html(not_found_html(
                "Domain Belum Terdaftar",
                &format!(
                    "Host <code>{}</code> belum dikonfigurasi atau sedang dinonaktifkan di PocketVPS Panel.",
                    escape_html(&host)
                ),
            )),
        )
            .into_response();
    };

    match site.site_type {
        SiteType::Static => serve_static_site(&state, &site, req).await,
        SiteType::Proxy => serve_proxy_site(&state, &site, &host, req).await,
    }
}

pub fn normalize_host(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    // Hapus port jika ada (mis. "example.com:8080" -> "example.com")
    if let Some(stripped) = trimmed.strip_prefix('[') {
        // IPv6 literal [::1]:8080
        if let Some(end) = stripped.find(']') {
            return stripped[..end].to_string();
        }
    }
    trimmed
        .split(':')
        .next()
        .unwrap_or_default()
        .trim_end_matches('.')
        .to_string()
}

fn resolve_site(state: &AppState, host: &str) -> Option<SiteConfig> {
    let sites = state.sites.read().ok()?;

    // 1. Exact domain match
    if !host.is_empty() {
        if let Some(exact) = sites
            .iter()
            .find(|s| s.enabled && normalize_host(&s.domain) == host)
        {
            return Some(exact.clone());
        }

        // 2. Wildcard match (*.example.com)
        if let Some(wild) = sites.iter().find(|s| {
            if !s.enabled {
                return false;
            }
            let pattern = normalize_host(&s.domain);
            if let Some(suffix) = pattern.strip_prefix("*.") {
                host.ends_with(&format!(".{}", suffix)) && host.len() > suffix.len() + 1
            } else {
                false
            }
        }) {
            return Some(wild.clone());
        }
    }

    // 3. Default site fallback (mis. akses langsung lewat IP LAN 192.168.x.x:8080)
    sites
        .iter()
        .find(|s| s.enabled && s.is_default)
        .or_else(|| sites.iter().find(|s| s.enabled))
        .cloned()
}

async fn serve_static_site(state: &AppState, site: &SiteConfig, req: Request) -> Response {
    let method = req.method().clone();
    if method != axum::http::Method::GET && method != axum::http::Method::HEAD {
        return (StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed").into_response();
    }

    let root = state.site_root_dir(site);
    let raw_path = req.uri().path();
    let decoded = percent_decode(raw_path);

    let Some(rel_path) = sanitize_relative_path(&decoded) else {
        return (StatusCode::BAD_REQUEST, "Invalid path").into_response();
    };

    let candidate = root.join(&rel_path);
    let target_file = match tokio::fs::metadata(&candidate).await {
        Ok(meta) if meta.is_file() => Some(candidate),
        Ok(meta) if meta.is_dir() => {
            let idx = candidate.join("index.html");
            if tokio::fs::metadata(&idx)
                .await
                .map(|m| m.is_file())
                .unwrap_or(false)
            {
                Some(idx)
            } else {
                None
            }
        }
        _ => None,
    };

    let (file_to_serve, status) = if let Some(path) = target_file {
        (path, StatusCode::OK)
    } else if site.spa_mode && should_spa_fallback(&rel_path) {
        let idx = root.join("index.html");
        if tokio::fs::metadata(&idx)
            .await
            .map(|m| m.is_file())
            .unwrap_or(false)
        {
            (idx, StatusCode::OK)
        } else {
            return render_site_404(&root, &site.name).await;
        }
    } else {
        return render_site_404(&root, &site.name).await;
    };

    // Proteksi path traversal (canonical check)
    let Ok(canon_root) = tokio::fs::canonicalize(&root).await else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Site root tidak ditemukan").into_response();
    };
    let Ok(canon_file) = tokio::fs::canonicalize(&file_to_serve).await else {
        return render_site_404(&root, &site.name).await;
    };
    if !canon_file.starts_with(&canon_root) {
        return (StatusCode::FORBIDDEN, "Forbidden").into_response();
    }

    let bytes = match tokio::fs::read(&canon_file).await {
        Ok(b) => b,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "Gagal membaca file").into_response(),
    };

    let mime = mime_guess::from_path(&canon_file).first_or_octet_stream();
    let is_html = mime.type_() == "text" && mime.subtype() == "html";
    let cache_header = if is_html {
        "no-cache"
    } else {
        "public, max-age=3600"
    };

    let body = if method == axum::http::Method::HEAD {
        Body::empty()
    } else {
        Body::from(bytes)
    };

    let mut res = Response::new(body);
    *res.status_mut() = status;
    if let Ok(val) = HeaderValue::from_str(mime.as_ref()) {
        res.headers_mut().insert(CONTENT_TYPE, val);
    }
    res.headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static(cache_header));
    res
}

fn should_spa_fallback(rel_path: &Path) -> bool {
    // Jika tidak punya ekstensi file (mis. /dashboard/users), arahkan ke index.html (SPA)
    match rel_path.extension().and_then(|e| e.to_str()) {
        None => true,
        Some(ext) => ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"),
    }
}

async fn render_site_404(root: &Path, site_name: &str) -> Response {
    let custom_404 = root.join("404.html");
    if let Ok(bytes) = tokio::fs::read(&custom_404).await {
        let mut res = Response::new(Body::from(bytes));
        *res.status_mut() = StatusCode::NOT_FOUND;
        res.headers_mut()
            .insert(CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
        return res;
    }

    (
        StatusCode::NOT_FOUND,
        Html(not_found_html(
            "404 — Halaman Tidak Ditemukan",
            &format!(
                "File yang diminta tidak ditemukan pada website <strong>{}</strong>.",
                escape_html(site_name)
            ),
        )),
    )
        .into_response()
}

async fn serve_proxy_site(
    state: &AppState,
    site: &SiteConfig,
    original_host: &str,
    mut req: Request,
) -> Response {
    let Some(base_target) = site.proxy_target.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return (
            StatusCode::BAD_GATEWAY,
            Html(not_found_html(
                "502 — Proxy Target Belum Diatur",
                "Site bertipe Reverse Proxy belum memiliki URL target (mis. <code>http://127.0.0.1:8090</code>).",
            )),
        )
            .into_response();
    };

    let base_trimmed = base_target.trim_end_matches('/');
    let path_and_query = req
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/");
    let target_uri_str = format!("{}{}", base_trimmed, path_and_query);

    let target_uri: Uri = match target_uri_str.parse() {
        Ok(u) => u,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                format!("Invalid proxy target URI '{}': {}", target_uri_str, e),
            )
                .into_response();
        }
    };

    *req.uri_mut() = target_uri.clone();
    *req.version_mut() = axum::http::Version::HTTP_11;

    // Hapus hop-by-hop headers dan set header Host upstream + X-Forwarded-Host
    strip_hop_by_hop_headers(req.headers_mut());
    if let Some(authority) = target_uri.authority() {
        if let Ok(hv) = HeaderValue::from_str(authority.as_str()) {
            req.headers_mut().insert(HOST, hv);
        }
    }
    if !original_host.is_empty() {
        if let Ok(hv) = HeaderValue::from_str(original_host) {
            req.headers_mut()
                .insert(HeaderName::from_static("x-forwarded-host"), hv);
        }
    }

    match state.http_client.request(req).await {
        Ok(upstream) => {
            let (mut parts, incoming) = upstream.into_parts();
            strip_hop_by_hop_headers(&mut parts.headers);
            Response::from_parts(parts, Body::new(incoming))
        }
        Err(e) => {
            state.emit_log(
                "ERROR",
                "proxy",
                format!(
                    "Upstream proxy {} gagal ({}): {}",
                    site.domain, target_uri_str, e
                ),
            );
            (
                StatusCode::BAD_GATEWAY,
                Html(not_found_html(
                    "502 — Backend Tidak Merespons",
                    &format!(
                        "Reverse Proxy ke <code>{}</code> gagal terhubung. Pastikan service backend lokal sedang berjalan.",
                        escape_html(base_target)
                    ),
                )),
            )
                .into_response()
        }
    }
}

fn strip_hop_by_hop_headers(headers: &mut axum::http::HeaderMap) {
    const HOP_HEADERS: &[&str] = &[
        "connection",
        "keep-alive",
        "proxy-authenticate",
        "proxy-authorization",
        "te",
        "trailers",
        "transfer-encoding",
        "upgrade",
    ];
    for name in HOP_HEADERS {
        headers.remove(*name);
    }
}

pub fn sanitize_relative_path(raw: &str) -> Option<PathBuf> {
    if raw.contains('\0') {
        return None;
    }
    let trimmed = raw.trim_start_matches('/');
    let mut clean = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(clean)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn not_found_html(title: &str, message: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="id">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>{title} — PocketVPS</title>
  <style>
    body {{
      margin: 0; min-height: 100vh; display: grid; place-items: center; padding: 24px;
      background: #0b0f17; color: #e5ecf6;
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
    }}
    .box {{
      max-width: 520px; width: 100%; background: #131b29; border: 1px solid #25344d;
      border-radius: 16px; padding: 28px;
    }}
    h1 {{ margin: 0 0 10px; font-size: 22px; color: #f87171; }}
    p {{ margin: 0; color: #93a4bd; line-height: 1.6; }}
    code {{ background: #070a0f; color: #38bdf8; padding: 2px 6px; border-radius: 6px; }}
  </style>
</head>
<body>
  <div class="box">
    <h1>{title}</h1>
    <p>{message}</p>
  </div>
</body>
</html>"#
    )
}
