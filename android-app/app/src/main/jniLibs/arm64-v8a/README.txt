Tempatkan dua binary ARM64 (aarch64) di folder ini sebelum membuild APK:

1. libpanel_core.so
   Dihasilkan otomatis dengan menjalankan:
   cd rust-core && ./build_android.sh

2. libcloudflared.so (opsional, diperlukan untuk fitur Cloudflare Tunnel)
   Unduh binary resmi cloudflared-linux-arm64 dan ubah namanya menjadi libcloudflared.so:
   curl -L https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-arm64 \
     -o android-app/app/src/main/jniLibs/arm64-v8a/libcloudflared.so
   chmod +x android-app/app/src/main/jniLibs/arm64-v8a/libcloudflared.so

Catatan:
Dengan `packaging { jniLibs { useLegacyPackaging = true } }` dan `android:extractNativeLibs="true"`,
Android akan mengekstrak kedua file `.so` ini ke `context.applicationInfo.nativeLibraryDir`
dengan izin eksekusi (mem-bypass batasan `noexec` pada folder data internal Android 10+).
