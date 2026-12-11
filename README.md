# PocketVPS

**All-in-One Self-Hosted Mini VPS & Multi-Site Web Hosting Panel untuk Android (Non-Root).**

Mengubah HP Android bekas menjadi web server lokal dan publik yang super ringan menggunakan arsitektur **Hybrid: Rust (Axum + Tokio)** sebagai mesin server & process supervisor, serta **Kotlin (Jetpack Compose)** sebagai antarmuka kontrol native & penjaga layanan latar belakang Android.

![Rust](https://img.shields.io/badge/Core-Rust%20(Axum%20%2B%20Tokio)-orange?logo=rust)
![Android](https://img.shields.io/badge/App-Kotlin%20%2B%20Jetpack%20Compose-3DDC84?logo=android)
![Architecture](https://img.shields.io/badge/Target-ARM64%20(aarch64)-blue)
![Non-Root](https://img.shields.io/badge/Access-Non--Root-10B981)

---

## Fitur Utama

### 1. Rust Core Engine (`rust-core/`)
- **Multi-Site Virtual Host Router (Port `8080`):**
  - Routing banyak custom domain dan subdomain sekaligus dalam 1 perangkat berdasarkan HTTP `Host` header (exact match, wildcard `*.domain.com`, serta fallback website default untuk IP LAN).
  - Mendukung website **Static & SPA** (HTML/CSS/JS, React, Vue, Vite, Svelte, Astro, Next.js Static Export) dengan kompresi Gzip/Brotli/Deflate, custom `404.html`, dan proteksi *path traversal*.
  - Mendukung **HTTP/1.1 Reverse Proxy** untuk meneruskan domain ke backend lokal (seperti PocketBase, Go, Rust, Node.js, dll.).
- **Built-in Web Hosting Panel & API (Port `9090`):**
  - Web Panel modern tertanam langsung di dalam binary Rust (`include_str!`), dapat diakses dari browser laptop/HP via LAN maupun subdomain Cloudflare Tunnel.
  - **Deploy ZIP (maks. 100 MB):** Upload & extract arsitektur website `.zip` langsung dari browser dengan proteksi *Zip-Slip* dan fitur *auto-unwrap* folder root tunggal (mis. `dist/`).
  - **File Manager & Code Editor:** Jelajahi direktori, buat, edit, dan hapus file teks langsung dari browser.
  - **Autentikasi Berlapis:** Login berbasis password (SHA-256 + salt) untuk akses browser/remote, dan kunci internal acak 256-bit (`X-PocketVPS-Key`) khusus komunikasi aplikasi Android lokal.
  - **Live Logs WebSocket (`WS /api/logs`):** Streaming real-time access log, error, dan output `cloudflared` menggunakan `tokio::sync::broadcast`.
- **Cloudflare Tunnel Supervisor + Android DNS Workaround:**
  - Menjalankan & mematikan child process `cloudflared` secara bersih (`kill_on_drop` + penanganan `SIGTERM`).
  - Dilengkapi **Cloudflare Edge DNS Resolver** di sisi Rust (Bionic native DNS → fallback UDP `1.1.1.1`/`8.8.8.8` → fallback anycast) untuk mem-bypass bug Go DNS `[::1]:53 connection refused` pada Android non-root.

### 2. Android App Shell (`android-app/`)
- **Android 10+ `noexec` Bypass (Non-Root):** Binary `libpanel_core.so` dan `libcloudflared.so` dikemas di `jniLibs/arm64-v8a/` dengan `useLegacyPackaging = true` & `extractNativeLibs = true`, lalu dieksekusi langsung dari `nativeLibraryDir` via `ProcessBuilder`.
- **Lifecycle Protection:** `ForegroundService` (`specialUse` untuk Android 14+) + `PARTIAL_WAKE_LOCK` + notifikasi persisten agar daemon Rust tidak dimatikan saat layar terkunci.
- **Hardware Safety Monitor:** Membaca sensor suhu baterai (`BatteryManager.EXTRA_TEMPERATURE`) secara real-time dan menampilkan banner peringatan visual otomatis saat suhu melebihi **42°C**.
- **Material 3 Dark Dashboard:** Menampilkan status server, IP lokal LAN, URL Web Hosting Panel, daftar website, penggunaan CPU/RAM real-time, kontrol Cloudflare Tunnel, serta mini console WebSocket.

---

## Arsitektur Sistem

```text
Internet (HTTPS otomatis via Cloudflare Edge)
  ├── domainanda.com          ──┐
  ├── project.domainanda.com  ──┼──► 1 Cloudflare Tunnel (libcloudflared.so)
  └── panel.domainanda.com    ──┘                │
                                                 ▼
                           ┌──────────────────────────────────────────┐
                           │     PocketVPS Core (libpanel_core.so)    │
                           │            Rust • Tokio • Axum           │
                           ├────────────────────┬─────────────────────┤
                           │  Port 8080 (vHost) │  Port 9090 (Panel)  │
                           │  • Static / SPA    │  • Web Hosting UI   │
                           │  • Reverse Proxy   │  • ZIP Deploy API   │
                           │  • Access Logging  │  • File Editor API  │
                           │                    │  • WS Live Logs     │
                           └────────────────────┴─────────────────────┘
                                                 ▲
                                                 │ ProcessBuilder + X-PocketVPS-Key
                           ┌─────────────────────┴────────────────────┐
                           │    PocketVPS Android (Jetpack Compose)   │
                           │  • ForegroundService + PARTIAL_WAKE_LOCK │
                           │  • Thermal Guard (>42°C Battery Alert)   │
                           │  • Native Dashboard & Live Terminal      │
                           └──────────────────────────────────────────┘
```

---

## Struktur Proyek

```text
pocketvps/
├── rust-core/                          # Mesin server utama (Rust aarch64-linux-android)
│   ├── Cargo.toml                      # Dependensi & profil release ukuran minimal
│   ├── build_android.sh                # Skrip cross-compile otomatis ke jniLibs Android
│   └── src/
│       ├── main.rs                     # Entrypoint, CLI parser, metrics collector & router
│       ├── models.rs                   # Struct JSON API, SiteConfig & PanelConfig
│       ├── vhost.rs                    # Virtual Host router (Static/SPA & Reverse Proxy)
│       ├── panel_api.rs                # Auth, CRUD sites, ZIP deploy, tunnel & DNS resolver
│       └── panel.html                  # Embedded Web Hosting Panel UI
├── android-app/                        # Aplikasi Android native (Kotlin + Jetpack Compose)
│   ├── build.gradle.kts
│   ├── settings.gradle.kts
│   └── app/
│       ├── build.gradle.kts            # Min SDK 26, Target SDK 35, useLegacyPackaging = true
│       └── src/main/
│           ├── AndroidManifest.xml
│           ├── jniLibs/arm64-v8a/      # Lokasi libpanel_core.so & libcloudflared.so
│           ├── java/com/pocketvps/app/
│           │   ├── MainActivity.kt
│           │   ├── model/PanelModels.kt
│           │   ├── network/PanelApiClient.kt
│           │   ├── service/ServerForegroundService.kt
│           │   ├── util/DeviceMonitor.kt
│           │   ├── viewmodel/DashboardViewModel.kt
│           │   └── ui/{DashboardScreen.kt, theme/Theme.kt}
│           └── res/xml/network_security_config.xml
└── sites-templates/                    # Template website statis siap deploy
    └── portfolio-tyoramadhani/
```

---

## Prasyarat Build

- **Rust** via `rustup` dengan target `aarch64-linux-android` & `cargo-ndk`
- **Android SDK** (API 35) & **Android NDK** (r26+)
- **JDK 17** & **Gradle** (atau **Android Studio**)
- Perangkat Android berarsitektur **ARM64 (`arm64-v8a`)**, Android 8.0+ (API 26+)

```bash
rustup target add aarch64-linux-android
cargo install cargo-ndk
```

---

## Cara Kompilasi (Rust → APK)

### 1. Build Binary Rust Core (`libpanel_core.so`)
```bash
cd rust-core
./build_android.sh
```
Skrip otomatis mendeteksi `ANDROID_NDK_HOME` dan menyalin hasil kompilasi ke:
`android-app/app/src/main/jniLibs/arm64-v8a/libpanel_core.so`

### 2. Unduh Binary `cloudflared` (`libcloudflared.so`)
```bash
curl -L https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-arm64 \
  -o android-app/app/src/main/jniLibs/arm64-v8a/libcloudflared.so
chmod +x android-app/app/src/main/jniLibs/arm64-v8a/libcloudflared.so
```

### 3. Build & Install APK Android
Buka folder `android-app/` di **Android Studio**, atau build langsung lewat terminal:
```bash
echo "sdk.dir=$HOME/Android/Sdk" > android-app/local.properties
cd android-app
gradle assembleDebug
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

---

## Panduan Singkat Penggunaan

### A. Akses Web Hosting Panel (LAN)
1. Buka aplikasi **PocketVPS** di HP → izinkan notifikasi → matikan optimasi baterai (*Battery → Unrestricted*).
2. Tekan **Nyalakan Server Utama** hingga status **AKTIF**.
3. Buka browser di laptop (Wi-Fi sama) ke `http://<IP-LOKAL-HP>:9090`.
4. Login dengan password awal **`pocketvps`**, lalu **segera ubah password** di tab **Settings**.
5. Buka tab **Websites & Domains** → tambah custom domain Anda → klik **Deploy ZIP** untuk mengunggah website statis/SPA.

### B. Ekspos Multi-Domain dengan Cloudflare Tunnel
1. Hubungkan domain Anda ke [Cloudflare](https://dash.cloudflare.com/) (SSL/TLS: **Full**, Always Use HTTPS: **ON**).
2. Di Cloudflare Tunnel (`Networks → Tunnels → Create a tunnel → Cloudflared`), salin token (`eyJ...`) lalu jalankan melalui tombol **Hubungkan Tunnel** di PocketVPS.
3. Tambahkan **Routes / Public Hostname** pada 1 tunnel yang sama:

| Custom Domain | Service Type | URL | Keterangan |
| :--- | :--- | :--- | :--- |
| `domainanda.com` | `HTTP` | `127.0.0.1:8080` | Website Utama |
| `project.domainanda.com` | `HTTP` | `127.0.0.1:8080` | Website Subdomain |
| `panel.domainanda.com` *(opsional)* | `HTTP` | `127.0.0.1:9090` | Web Hosting Panel Jarak Jauh |

> **Rekomendasi Keamanan:** Jika mengekspos `panel.domainanda.com` ke internet publik, ganti password default Panel dan tambahkan proteksi **Cloudflare Access (OTP Email gratis)**.

---

## Referensi Endpoint Internal API (`:9090`)

| Method | Endpoint | Auth | Deskripsi |
| :--- | :--- | :---: | :--- |
| `GET` | `/` | Publik | Web Hosting Panel UI |
| `POST` | `/api/auth/login` | Publik | Login Web Panel (mengembalikan Bearer token) |
| `POST` | `/api/auth/change-password` | Wajib | Mengubah password Web Panel |
| `GET` | `/api/status` | Wajib | Metrik CPU, RAM, uptime, status tunnel & jumlah site |
| `GET / POST` | `/api/sites` | Wajib | Daftar & tambah website Virtual Host |
| `PUT / DELETE` | `/api/sites/:id` | Wajib | Edit & hapus website |
| `GET` | `/api/sites/:id/files` | Wajib | Daftar file/folder dalam direktori website |
| `GET / PUT / DELETE` | `/api/sites/:id/file` | Wajib | Baca, simpan, dan hapus file teks |
| `POST` | `/api/sites/:id/upload-zip` | Wajib | Upload & extract arsitektur `.zip` ke website |
| `POST` | `/api/tunnel/start` | Wajib | Menjalankan `cloudflared` dengan token & edge resolver |
| `POST` | `/api/tunnel/stop` | Wajib | Menghentikan proses `cloudflared` |
| `WS` | `/api/logs` | Wajib | Stream live log real-time (`?token=` atau `X-PocketVPS-Key`) |

---

## Tips Keamanan Hardware 24/7
- Lepas casing HP agar pembuangan panas optimal.
- Gunakan charger standar 5V 1A (hindari *fast charging* terus-menerus).
- Pantau indikator suhu baterai pada aplikasi PocketVPS (peringatan merah otomatis aktif saat **>42°C**).

---

## Lisensi
Proyek ini bebas dikembangkan dan dimodifikasi untuk keperluan pembelajaran maupun *self-hosting* pribadi (MIT License).
