#!/usr/bin/env bash
set -euo pipefail

# Pastikan ~/.cargo/bin masuk PATH (lokasi default cargo-ndk & rustup)
if [[ -d "${HOME}/.cargo/bin" ]]; then
    export PATH="${HOME}/.cargo/bin:${PATH}"
fi

# Auto-detect ANDROID_HOME & ANDROID_NDK_HOME jika belum di-export
if [[ -z "${ANDROID_HOME:-}" ]]; then
    if [[ -d "${HOME}/Android/Sdk" ]]; then
        export ANDROID_HOME="${HOME}/Android/Sdk"
    elif [[ -d "${HOME}/Library/Android/sdk" ]]; then
        export ANDROID_HOME="${HOME}/Library/Android/sdk"
    fi
fi

if [[ -z "${ANDROID_NDK_HOME:-}" && -n "${ANDROID_HOME:-}" && -d "${ANDROID_HOME}/ndk" ]]; then
    LATEST_NDK="$(ls -1 "${ANDROID_HOME}/ndk" | sort -V | tail -n 1 || true)"
    if [[ -n "${LATEST_NDK}" && -d "${ANDROID_HOME}/ndk/${LATEST_NDK}" ]]; then
        export ANDROID_NDK_HOME="${ANDROID_HOME}/ndk/${LATEST_NDK}"
        echo "==> Auto-detected ANDROID_NDK_HOME=${ANDROID_NDK_HOME}"
    fi
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
TARGET="aarch64-linux-android"
ANDROID_API_LEVEL="${ANDROID_API_LEVEL:-26}"
JNILIBS_DIR="${PROJECT_ROOT}/android-app/app/src/main/jniLibs/arm64-v8a"
OUTPUT_SO="${JNILIBS_DIR}/libpanel_core.so"

echo "==> [PocketVPS] Building Rust Core Engine (${TARGET}, release)..."

mkdir -p "${JNILIBS_DIR}"
cd "${SCRIPT_DIR}"

if command -v cargo-ndk >/dev/null 2>&1; then
    echo "==> Menggunakan cargo-ndk (API level ${ANDROID_API_LEVEL})..."
    cargo ndk -t arm64-v8a --platform "${ANDROID_API_LEVEL}" build --release
else
    echo "==> cargo-ndk tidak ditemukan, fallback ke cargo build --target ${TARGET} --release"
    if [[ -z "${ANDROID_NDK_HOME:-}" ]]; then
        echo "ERROR: ANDROID_NDK_HOME belum di-set."
        echo "Tips: Install cargo-ndk ('cargo install cargo-ndk') atau export ANDROID_NDK_HOME=/path/to/ndk"
        exit 1
    fi

    HOST_TAG="linux-x86_64"
    if [[ "$(uname -s)" == "Darwin" ]]; then
        if [[ "$(uname -m)" == "arm64" ]]; then
            HOST_TAG="darwin-arm64"
        else
            HOST_TAG="darwin-x86_64"
        fi
    fi

    LINKER="${ANDROID_NDK_HOME}/toolchains/llvm/prebuilt/${HOST_TAG}/bin/aarch64-linux-android${ANDROID_API_LEVEL}-clang"
    if [[ ! -x "${LINKER}" ]]; then
        echo "ERROR: NDK linker tidak ditemukan di ${LINKER}"
        exit 1
    fi

    export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="${LINKER}"
    cargo build --target "${TARGET}" --release
fi

BIN_PATH="${SCRIPT_DIR}/target/${TARGET}/release/panel_core"
if [[ ! -f "${BIN_PATH}" ]]; then
    echo "ERROR: Binary hasil kompilasi tidak ditemukan di ${BIN_PATH}"
    exit 1
fi

cp -f "${BIN_PATH}" "${OUTPUT_SO}"
chmod +x "${OUTPUT_SO}"

SIZE="$(du -h "${OUTPUT_SO}" | cut -f1)"
echo "==> Berhasil menyalin binary ke: ${OUTPUT_SO} (${SIZE})"

if [[ ! -f "${JNILIBS_DIR}/libcloudflared.so" ]]; then
    echo ""
    echo "[CATATAN] libcloudflared.so belum ditemukan di ${JNILIBS_DIR}/"
    echo "Untuk mengaktifkan fitur Cloudflare Tunnel, unduh cloudflared-linux-arm64 dan simpan sebagai:"
    echo "  ${JNILIBS_DIR}/libcloudflared.so"
    echo "Contoh:"
    echo "  curl -L https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-arm64 -o ${JNILIBS_DIR}/libcloudflared.so"
    echo "  chmod +x ${JNILIBS_DIR}/libcloudflared.so"
fi
