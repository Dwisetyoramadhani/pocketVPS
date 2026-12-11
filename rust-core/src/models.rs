use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SiteType {
    Static,
    Proxy,
}

impl Default for SiteType {
    fn default() -> Self {
        Self::Static
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SiteConfig {
    pub id: String,
    pub name: String,
    /// Domain atau subdomain, misal "portfolio.domainku.com", "*.domainku.com", atau "default"
    pub domain: String,
    #[serde(default)]
    pub site_type: SiteType,
    /// Jika true (untuk Static), route yang tidak ditemukan diarahkan ke /index.html (React/Vue/Vite/Astro)
    #[serde(default = "default_true")]
    pub spa_mode: bool,
    /// Target URL lokal untuk mode Reverse Proxy, misal "http://127.0.0.1:8090"
    #[serde(default)]
    pub proxy_target: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Jika true, situs ini melayani request yang Host-nya tidak cocok dengan domain lain (mis. akses IP LAN)
    #[serde(default)]
    pub is_default: bool,
    pub created_at: String,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PanelConfig {
    pub password_salt: String,
    pub password_hash: String,
    pub using_default_password: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: String,
    pub source: String,
    pub message: String,
}

#[derive(Clone, Debug, Default)]
pub struct SystemMetrics {
    pub cpu_usage_percent: f32,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub ram_usage_percent: f32,
}

#[derive(Serialize)]
pub struct StatusResponse {
    pub status: String,
    pub version: String,
    pub uptime_seconds: u64,
    pub web_port: u16,
    pub api_port: u16,
    pub www_dir: String,
    pub data_dir: String,
    pub cpu_usage_percent: f32,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub ram_usage_percent: f32,
    pub tunnel_running: bool,
    pub tunnel_pid: Option<u32>,
    pub cloudflared_available: bool,
    pub total_sites: usize,
    pub active_sites: usize,
    pub using_default_password: bool,
}

#[derive(Deserialize)]
pub struct TunnelStartRequest {
    pub token: String,
}

#[derive(Serialize)]
pub struct TunnelActionResponse {
    pub success: bool,
    pub message: String,
    pub tunnel_running: bool,
    pub tunnel_pid: Option<u32>,
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub password: String,
}

#[derive(Serialize)]
pub struct LoginResponse {
    pub success: bool,
    pub token: Option<String>,
    pub using_default_password: bool,
    pub message: String,
}

#[derive(Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Serialize)]
pub struct ApiMessage {
    pub success: bool,
    pub message: String,
}

#[derive(Deserialize)]
pub struct CreateSiteRequest {
    pub name: String,
    pub domain: String,
    #[serde(default)]
    pub site_type: SiteType,
    #[serde(default = "default_true")]
    pub spa_mode: bool,
    pub proxy_target: Option<String>,
    #[serde(default)]
    pub is_default: bool,
}

#[derive(Deserialize)]
pub struct UpdateSiteRequest {
    pub name: Option<String>,
    pub domain: Option<String>,
    pub site_type: Option<SiteType>,
    pub spa_mode: Option<bool>,
    pub proxy_target: Option<String>,
    pub enabled: Option<bool>,
    pub is_default: Option<bool>,
}

#[derive(Serialize)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Serialize)]
pub struct FileListResponse {
    pub site_id: String,
    pub current_path: String,
    pub entries: Vec<FileEntry>,
}

#[derive(Serialize)]
pub struct FileContentResponse {
    pub path: String,
    pub content: String,
}

#[derive(Deserialize)]
pub struct SaveFileRequest {
    pub path: String,
    pub content: String,
}

#[derive(Serialize)]
pub struct DeployZipResponse {
    pub success: bool,
    pub message: String,
    pub extracted_files: usize,
}
