mod models;
mod panel_api;
mod vhost;

use std::collections::{HashSet, VecDeque};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::header::HOST;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::Router;
use chrono::Local;
use clap::Parser;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use rand::RngCore;
use sha2::{Digest, Sha256};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};
use tokio::net::TcpListener;
use tokio::process::Child;
use tokio::sync::{broadcast, Mutex};
use tower_http::compression::CompressionLayer;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing::{error, info, warn};

use crate::models::{LogEntry, PanelConfig, SiteConfig, SiteType, SystemMetrics};

const LOG_BROADCAST_CAPACITY: usize = 256;
const LOG_HISTORY_LIMIT: usize = 200;
const MAX_UPLOAD_ZIP_BYTES: usize = 100 * 1024 * 1024; // 100 MB
const DEFAULT_PANEL_PASSWORD: &str = "pocketvps";

/// Argumen CLI untuk PocketVPS Core Engine v2
#[derive(Parser, Debug)]
#[command(
    name = "panel_core",
    version,
    about = "PocketVPS v2: Multi-Site Virtual Host, Reverse Proxy & Built-in Web Hosting Panel"
)]
struct Args {
    /// Direktori root bawaan untuk website default
    #[arg(long, default_value = "./www")]
    www_dir: PathBuf,

    /// Direktori data untuk konfigurasi sites.json, panel_config.json, dan folder multi-site
    #[arg(long)]
    data_dir: Option<PathBuf>,

    /// Path menuju binary cloudflared (mis. <nativeLibraryDir>/libcloudflared.so)
    #[arg(long)]
    cloudflared_bin: Option<PathBuf>,

    /// Port untuk public multi-site web server (default non-root: 8080)
    #[arg(long, default_value_t = 8080)]
    web_port: u16,

    /// Port untuk Web Hosting Panel & API (default: 9090)
    #[arg(long, default_value_t = 9090)]
    api_port: u16,
}

pub struct TunnelHandle {
    pub child: Child,
    pub pid: Option<u32>,
}

pub struct AppState {
    pub started_at: Instant,
    pub www_dir: PathBuf,
    pub data_dir: PathBuf,
    pub web_port: u16,
    pub api_port: u16,
    pub cloudflared_bin: Option<PathBuf>,
    pub internal_api_key: Option<String>,
    pub metrics: RwLock<SystemMetrics>,
    pub tunnel: Mutex<Option<TunnelHandle>>,
    pub log_tx: broadcast::Sender<LogEntry>,
    pub log_history: RwLock<VecDeque<LogEntry>>,
    pub sites: RwLock<Vec<SiteConfig>>,
    pub panel_config: RwLock<PanelConfig>,
    pub sessions: RwLock<HashSet<String>>,
    pub http_client: Client<HttpConnector, Body>,
}

impl AppState {
    fn new(
        args: &Args,
        data_dir: PathBuf,
        sites: Vec<SiteConfig>,
        panel_config: PanelConfig,
        internal_api_key: Option<String>,
    ) -> Arc<Self> {
        let (log_tx, _) = broadcast::channel(LOG_BROADCAST_CAPACITY);
        let http_client = Client::builder(TokioExecutor::new()).build_http();

        Arc::new(Self {
            started_at: Instant::now(),
            www_dir: args.www_dir.clone(),
            data_dir,
            web_port: args.web_port,
            api_port: args.api_port,
            cloudflared_bin: args.cloudflared_bin.clone(),
            internal_api_key,
            metrics: RwLock::new(SystemMetrics::default()),
            tunnel: Mutex::new(None),
            log_tx,
            log_history: RwLock::new(VecDeque::with_capacity(LOG_HISTORY_LIMIT)),
            sites: RwLock::new(sites),
            panel_config: RwLock::new(panel_config),
            sessions: RwLock::new(HashSet::new()),
            http_client,
        })
    }

    pub fn emit_log(&self, level: &str, source: &str, message: impl Into<String>) {
        let msg = message.into();
        let entry = LogEntry {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            level: level.to_string(),
            source: source.to_string(),
            message: msg.clone(),
        };

        match level {
            "ERROR" => error!("[{}] {}", source, msg),
            "WARN" => warn!("[{}] {}", source, msg),
            _ => info!("[{}] {}", source, msg),
        }

        if let Ok(mut history) = self.log_history.write() {
            if history.len() >= LOG_HISTORY_LIMIT {
                history.pop_front();
            }
            history.push_back(entry.clone());
        }

        let _ = self.log_tx.send(entry);
    }

    pub fn recent_logs(&self) -> Vec<LogEntry> {
        self.log_history
            .read()
            .map(|h| h.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn cloudflared_available(&self) -> bool {
        self.cloudflared_bin
            .as_ref()
            .map(|p| p.is_file())
            .unwrap_or(false)
    }

    pub fn site_root_dir(&self, site: &SiteConfig) -> PathBuf {
        if site.id == "default" {
            self.www_dir.clone()
        } else {
            self.data_dir.join("sites").join(&site.id)
        }
    }

    pub fn find_site(&self, site_id: &str) -> Option<SiteConfig> {
        self.sites
            .read()
            .ok()?
            .iter()
            .find(|s| s.id == site_id)
            .cloned()
    }

    pub async fn save_sites(&self, sites: &[SiteConfig]) -> std::io::Result<()> {
        let path = self.data_dir.join("sites.json");
        let json = serde_json::to_string_pretty(sites)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        tokio::fs::write(path, json).await
    }

    pub async fn save_panel_config(&self, cfg: &PanelConfig) -> std::io::Result<()> {
        let path = self.data_dir.join("panel_config.json");
        let json = serde_json::to_string_pretty(cfg)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        tokio::fs::write(path, json).await
    }

    pub fn insert_session(&self, token: String) {
        if let Ok(mut set) = self.sessions.write() {
            if set.len() > 64 {
                set.clear();
            }
            set.insert(token);
        }
    }

    pub fn is_valid_session(&self, token: &str) -> bool {
        self.sessions
            .read()
            .map(|set| set.contains(token))
            .unwrap_or(false)
    }

    pub async fn refresh_tunnel_state(&self) -> (bool, Option<u32>) {
        let mut guard = self.tunnel.lock().await;
        if let Some(handle) = guard.as_mut() {
            match handle.child.try_wait() {
                Ok(Some(exit_status)) => {
                    let msg = format!(
                        "Proses cloudflared berhenti secara tidak terduga (status: {})",
                        exit_status
                    );
                    *guard = None;
                    drop(guard);
                    self.emit_log("WARN", "tunnel", msg);
                    return (false, None);
                }
                Ok(None) => return (true, handle.pid),
                Err(e) => {
                    let msg = format!("Gagal membaca status proses cloudflared: {}", e);
                    *guard = None;
                    drop(guard);
                    self.emit_log("ERROR", "tunnel", msg);
                    return (false, None);
                }
            }
        }
        (false, None)
    }

    pub async fn stop_tunnel_process(&self) -> Result<bool, String> {
        let mut guard = self.tunnel.lock().await;
        let Some(mut handle) = guard.take() else {
            return Ok(false);
        };
        drop(guard);

        let pid_str = handle
            .pid
            .map(|p| p.to_string())
            .unwrap_or_else(|| "unknown".to_string());

        if let Err(e) = handle.child.kill().await {
            warn!("cloudflared kill notice (pid {}): {}", pid_str, e);
        }

        match tokio::time::timeout(Duration::from_secs(3), handle.child.wait()).await {
            Ok(Ok(status)) => {
                self.emit_log(
                    "INFO",
                    "tunnel",
                    format!(
                        "Cloudflare Tunnel (PID {}) dihentikan (exit: {})",
                        pid_str, status
                    ),
                );
            }
            Ok(Err(e)) => {
                return Err(format!("Gagal menunggu terminasi cloudflared: {}", e));
            }
            Err(_) => {
                self.emit_log(
                    "WARN",
                    "tunnel",
                    format!("Timeout menunggu terminasi cloudflared (PID {})", pid_str),
                );
            }
        }

        Ok(true)
    }
}

pub fn generate_hex_token(num_bytes: usize) -> String {
    let mut buf = vec![0u8; num_bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    buf.iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn hash_password(salt: &str, password: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update(b":");
    hasher.update(password.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect()
}

async fn ensure_www_dir(www_dir: &Path) -> std::io::Result<bool> {
    tokio::fs::create_dir_all(www_dir).await?;
    let mut entries = tokio::fs::read_dir(www_dir).await?;
    if entries.next_entry().await?.is_none() {
        let index_path = www_dir.join("index.html");
        tokio::fs::write(&index_path, starter_site_html("PocketVPS Default", "localhost")).await?;
        return Ok(true);
    }
    Ok(false)
}

async fn load_or_init_sites(data_dir: &Path) -> std::io::Result<Vec<SiteConfig>> {
    tokio::fs::create_dir_all(data_dir.join("sites")).await?;
    let sites_file = data_dir.join("sites.json");

    if let Ok(raw) = tokio::fs::read_to_string(&sites_file).await {
        if let Ok(parsed) = serde_json::from_str::<Vec<SiteConfig>>(&raw) {
            if !parsed.is_empty() {
                return Ok(parsed);
            }
        }
    }

    let default_site = SiteConfig {
        id: "default".to_string(),
        name: "Default Website".to_string(),
        domain: "localhost".to_string(),
        site_type: SiteType::Static,
        spa_mode: true,
        proxy_target: None,
        enabled: true,
        is_default: true,
        created_at: Local::now().format("%Y-%m-%d %H:%M").to_string(),
    };
    let sites = vec![default_site];
    let json = serde_json::to_string_pretty(&sites)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    tokio::fs::write(&sites_file, json).await?;
    Ok(sites)
}

async fn load_or_init_panel_config(data_dir: &Path) -> std::io::Result<PanelConfig> {
    let cfg_file = data_dir.join("panel_config.json");
    if let Ok(raw) = tokio::fs::read_to_string(&cfg_file).await {
        if let Ok(parsed) = serde_json::from_str::<PanelConfig>(&raw) {
            return Ok(parsed);
        }
    }

    let salt = generate_hex_token(16);
    let hash = hash_password(&salt, DEFAULT_PANEL_PASSWORD);
    let cfg = PanelConfig {
        password_salt: salt,
        password_hash: hash,
        using_default_password: true,
    };
    let json = serde_json::to_string_pretty(&cfg)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    tokio::fs::write(&cfg_file, json).await?;
    Ok(cfg)
}

fn spawn_metrics_collector(state: Arc<AppState>) {
    tokio::spawn(async move {
        let refresh = RefreshKind::new()
            .with_cpu(CpuRefreshKind::new().with_cpu_usage())
            .with_memory(MemoryRefreshKind::everything());
        let mut sys = System::new_with_specifics(refresh);

        sys.refresh_cpu_usage();
        sys.refresh_memory();

        let mut interval = tokio::time::interval(Duration::from_secs(2));
        loop {
            interval.tick().await;
            sys.refresh_cpu_usage();
            sys.refresh_memory();

            let cpu = sys.global_cpu_usage();
            let total_bytes = sys.total_memory();
            let used_bytes = sys.used_memory();

            let total_mb = total_bytes / (1024 * 1024);
            let used_mb = used_bytes / (1024 * 1024);
            let ram_pct = if total_bytes > 0 {
                (used_bytes as f64 / total_bytes as f64 * 100.0) as f32
            } else {
                0.0
            };

            if let Ok(mut guard) = state.metrics.write() {
                guard.cpu_usage_percent = (cpu * 10.0).round() / 10.0;
                guard.ram_used_mb = used_mb;
                guard.ram_total_mb = total_mb;
                guard.ram_usage_percent = (ram_pct * 10.0).round() / 10.0;
            }
        }
    });
}

async fn access_log_middleware(
    State(state): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Response {
    let method = req.method().clone();
    let uri = req.uri().clone();
    let host = req
        .headers()
        .get(HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("-")
        .to_string();
    let start = Instant::now();

    let response = next.run(req).await;

    let status = response.status();
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let level = if status.is_server_error() {
        "ERROR"
    } else if status.is_client_error() {
        "WARN"
    } else {
        "ACCESS"
    };

    state.emit_log(
        level,
        "http",
        format!(
            "[{}] {} {} -> {} ({:.2}ms)",
            host,
            method,
            uri,
            status.as_u16(),
            elapsed_ms
        ),
    );

    response
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "panel_core=info,tower_http=info".into()),
        )
        .with_target(false)
        .init();

    let args = Args::parse();
    let data_dir = args.data_dir.clone().unwrap_or_else(|| {
        args.www_dir
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("pocketvps-data")
    });

    if let Err(e) = tokio::fs::create_dir_all(&data_dir).await {
        error!("Gagal menyiapkan --data-dir ({}): {}", data_dir.display(), e);
        std::process::exit(1);
    }

    let created_default_html = match ensure_www_dir(&args.www_dir).await {
        Ok(created) => created,
        Err(e) => {
            error!(
                "Gagal menyiapkan --www-dir ({}): {}",
                args.www_dir.display(),
                e
            );
            std::process::exit(1);
        }
    };

    let sites = match load_or_init_sites(&data_dir).await {
        Ok(s) => s,
        Err(e) => {
            error!("Gagal memuat sites.json: {}", e);
            std::process::exit(1);
        }
    };

    let panel_config = match load_or_init_panel_config(&data_dir).await {
        Ok(c) => c,
        Err(e) => {
            error!("Gagal memuat panel_config.json: {}", e);
            std::process::exit(1);
        }
    };

    let internal_api_key = std::env::var("POCKETVPS_INTERNAL_KEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let state = AppState::new(&args, data_dir.clone(), sites, panel_config, internal_api_key);

    if created_default_html {
        state.emit_log(
            "INFO",
            "core",
            format!(
                "Direktori kosong terdeteksi; index.html bawaan dibuat di {}",
                args.www_dir.display()
            ),
        );
    }

    spawn_metrics_collector(Arc::clone(&state));

    // --- Router 1: Public Virtual Host & Reverse Proxy Server (0.0.0.0:8080) ---
    let public_router = Router::new()
        .fallback(vhost::handle_vhost)
        .with_state(Arc::clone(&state))
        .layer(middleware::from_fn_with_state(
            Arc::clone(&state),
            access_log_middleware,
        ))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http());

    // --- Router 2: Web Hosting Panel UI + Authenticated API (0.0.0.0:9090) ---
    let protected_api = Router::new()
        .route("/api/status", get(panel_api::handle_status))
        .route("/api/auth/change-password", post(panel_api::handle_change_password))
        .route(
            "/api/sites",
            get(panel_api::handle_list_sites).post(panel_api::handle_create_site),
        )
        .route(
            "/api/sites/:id",
            put(panel_api::handle_update_site).delete(panel_api::handle_delete_site),
        )
        .route("/api/sites/:id/files", get(panel_api::handle_list_files))
        .route(
            "/api/sites/:id/file",
            get(panel_api::handle_read_file)
                .put(panel_api::handle_save_file)
                .delete(panel_api::handle_delete_file),
        )
        .route(
            "/api/sites/:id/upload-zip",
            post(panel_api::handle_upload_zip)
                .layer(DefaultBodyLimit::max(MAX_UPLOAD_ZIP_BYTES)),
        )
        .route("/api/tunnel/start", post(panel_api::handle_tunnel_start))
        .route("/api/tunnel/stop", post(panel_api::handle_tunnel_stop))
        .route("/api/logs", get(panel_api::handle_logs_ws))
        .route_layer(middleware::from_fn_with_state(
            Arc::clone(&state),
            panel_api::auth_middleware,
        ))
        .with_state(Arc::clone(&state));

    let panel_router = Router::new()
        .route("/", get(panel_api::handle_panel_ui))
        .route("/api/auth/login", post(panel_api::handle_login))
        .with_state(Arc::clone(&state))
        .merge(protected_api)
        .layer(CorsLayer::permissive())
        .layer(CompressionLayer::new());

    let web_addr = SocketAddr::from(([0, 0, 0, 0], args.web_port));
    let api_addr = SocketAddr::from(([0, 0, 0, 0], args.api_port));

    let web_listener = match TcpListener::bind(web_addr).await {
        Ok(l) => l,
        Err(e) => {
            state.emit_log(
                "ERROR",
                "core",
                format!("Gagal bind public server di {}: {}", web_addr, e),
            );
            std::process::exit(1);
        }
    };

    let api_listener = match TcpListener::bind(api_addr).await {
        Ok(l) => l,
        Err(e) => {
            state.emit_log(
                "ERROR",
                "core",
                format!("Gagal bind Web Panel di {}: {}", api_addr, e),
            );
            std::process::exit(1);
        }
    };

    state.emit_log(
        "INFO",
        "core",
        format!(
            "PocketVPS v{} aktif — Public vHost: http://{} | Web Panel: http://{}",
            env!("CARGO_PKG_VERSION"),
            web_addr,
            api_addr
        ),
    );

    if state.cloudflared_available() {
        state.emit_log(
            "INFO",
            "core",
            format!(
                "Binary cloudflared siap: {}",
                state.cloudflared_bin.as_ref().unwrap().display()
            ),
        );
    } else {
        state.emit_log(
            "WARN",
            "core",
            "Binary cloudflared belum ditemukan (mode LAN lokal & Multi-Site tetap aktif penuh).",
        );
    }

    let (shutdown_tx, _) = broadcast::channel::<()>(1);
    let mut web_rx = shutdown_tx.subscribe();
    let mut api_rx = shutdown_tx.subscribe();

    let web_server = axum::serve(web_listener, public_router).with_graceful_shutdown(async move {
        let _ = web_rx.recv().await;
    });

    let api_server = axum::serve(api_listener, panel_router).with_graceful_shutdown(async move {
        let _ = api_rx.recv().await;
    });

    tokio::select! {
        res = web_server => {
            if let Err(e) = res {
                state.emit_log("ERROR", "core", format!("Public web server berhenti: {}", e));
            }
        }
        res = api_server => {
            if let Err(e) = res {
                state.emit_log("ERROR", "core", format!("Web Panel server berhenti: {}", e));
            }
        }
        _ = shutdown_signal() => {
            state.emit_log("INFO", "core", "Menerima sinyal shutdown, membersihkan resource...");
            let _ = shutdown_tx.send(());
        }
    }

    let _ = state.stop_tunnel_process().await;
    state.emit_log("INFO", "core", "PocketVPS Core berhenti dengan bersih.");
}

pub fn starter_site_html(site_name: &str, domain: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="id">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>{site_name} — PocketVPS</title>
  <style>
    :root {{
      color-scheme: dark;
      --bg: #0b0f17;
      --card: #131b29;
      --border: #223047;
      --accent: #10b981;
      --cyan: #38bdf8;
      --text: #e5ecf6;
      --muted: #93a4bd;
    }}
    * {{ box-sizing: border-box; margin: 0; padding: 0; }}
    body {{
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
      background: radial-gradient(circle at top, #162338, var(--bg) 60%);
      color: var(--text);
      min-height: 100vh;
      display: grid;
      place-items: center;
      padding: 24px;
    }}
    .card {{
      max-width: 560px;
      width: 100%;
      background: var(--card);
      border: 1px solid var(--border);
      border-radius: 18px;
      padding: 32px;
      box-shadow: 0 20px 50px rgba(0, 0, 0, 0.45);
    }}
    .badge {{
      display: inline-flex;
      align-items: center;
      gap: 8px;
      background: rgba(16, 185, 129, 0.14);
      color: var(--accent);
      border: 1px solid rgba(16, 185, 129, 0.35);
      border-radius: 999px;
      padding: 6px 14px;
      font-size: 13px;
      font-weight: 600;
      margin-bottom: 18px;
    }}
    .dot {{
      width: 8px; height: 8px; border-radius: 50%;
      background: var(--accent); box-shadow: 0 0 10px var(--accent);
    }}
    h1 {{ font-size: 26px; margin-bottom: 10px; }}
    p {{ color: var(--muted); line-height: 1.6; margin-bottom: 14px; }}
    code {{
      background: #090d14; border: 1px solid var(--border);
      border-radius: 8px; padding: 3px 8px; color: var(--cyan); font-size: 13px;
    }}
    .footer {{
      margin-top: 20px; padding-top: 14px; border-top: 1px solid var(--border);
      font-size: 12px; color: var(--muted); display: flex; justify-content: space-between;
    }}
  </style>
</head>
<body>
  <main class="card">
    <div class="badge"><span class="dot"></span> PocketVPS Site Online</div>
    <h1>{site_name}</h1>
    <p>
      Domain <code>{domain}</code> aktif dan dilayani langsung oleh <strong>PocketVPS</strong> (Rust + Axum Virtual Host).
    </p>
    <p>
      Buka <strong>PocketVPS Web Hosting Panel</strong> di port <code>9090</code> untuk mengunggah file <code>.zip</code> website Anda atau mengedit <code>index.html</code> langsung dari browser.
    </p>
    <div class="footer">
      <span>Engine: Rust / Axum vHost</span>
      <span>Domain: {domain}</span>
    </div>
  </main>
</body>
</html>
"#
    )
}
