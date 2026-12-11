package com.pocketvps.app.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import com.pocketvps.app.MainActivity
import com.pocketvps.app.R
import com.pocketvps.app.model.ServiceRuntimeState
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import java.io.BufferedReader
import java.io.File
import java.io.InputStreamReader
import java.security.SecureRandom
import java.util.concurrent.TimeUnit

class ServerForegroundService : Service() {

    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private var coreProcess: Process? = null
    private var outputReaderJob: Job? = null
    private var wakeLock: PowerManager.WakeLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        createNotificationChannel()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                stopDaemonAndService()
                return START_NOT_STICKY
            }
            ACTION_START, null -> {
                startForegroundWithNotification("Memulai PocketVPS Core Engine...")
                startCoreDaemon()
            }
        }
        return START_STICKY
    }

    private fun startCoreDaemon() {
        val currentProc = coreProcess
        if (currentProc != null && currentProc.isAlive) {
            Log.i(TAG, "Core daemon sudah berjalan.")
            return
        }

        _runtimeState.value = ServiceRuntimeState.Starting

        val nativeLibDir = applicationInfo.nativeLibraryDir
        val coreBinary = File(nativeLibDir, CORE_BINARY_NAME)
        val cloudflaredBinary = File(nativeLibDir, CLOUDFLARED_BINARY_NAME)
        val wwwDir = File(filesDir, "www").apply { mkdirs() }
        val dataDir = File(filesDir, "pocketvps-data").apply { mkdirs() }

        if (!coreBinary.exists()) {
            val err = "Binary $CORE_BINARY_NAME tidak ditemukan di $nativeLibDir. " +
                "Jalankan rust-core/build_android.sh terlebih dahulu."
            Log.e(TAG, err)
            _runtimeState.value = ServiceRuntimeState.Error(err)
            stopSelf()
            return
        }

        // Buat kunci internal acak 256-bit untuk autentikasi aplikasi Android -> Rust API
        val sessionApiKey = generateRandomHexKey()
        internalApiKey = sessionApiKey

        acquireWakeLock()

        try {
            val command = buildList {
                add(coreBinary.absolutePath)
                add("--www-dir")
                add(wwwDir.absolutePath)
                add("--data-dir")
                add(dataDir.absolutePath)
                add("--web-port")
                add(WEB_PORT.toString())
                add("--api-port")
                add(API_PORT.toString())
                add("--cloudflared-bin")
                add(cloudflaredBinary.absolutePath)
            }

            val pb = ProcessBuilder(command)
                .directory(filesDir)
                .redirectErrorStream(true)
            pb.environment()["POCKETVPS_INTERNAL_KEY"] = sessionApiKey

            val process = pb.start()

            coreProcess = process
            _runtimeState.value = ServiceRuntimeState.Running(wwwDir.absolutePath)
            updateNotification("Server Aktif — Web :$WEB_PORT | Panel :$API_PORT")

            outputReaderJob?.cancel()
            outputReaderJob = serviceScope.launch {
                var lastLine = ""
                try {
                    BufferedReader(InputStreamReader(process.inputStream)).use { reader ->
                        var line: String?
                        while (reader.readLine().also { line = it } != null) {
                            lastLine = line.orEmpty()
                            Log.d(TAG, "[rust-core] $lastLine")
                        }
                    }
                } catch (e: Exception) {
                    Log.w(TAG, "Stream reader ditutup: ${e.message}")
                }

                val exitCode = runCatching { process.waitFor() }.getOrDefault(-1)
                Log.i(TAG, "libpanel_core.so berhenti dengan exitCode=$exitCode")

                if (coreProcess === process) {
                    coreProcess = null
                    releaseWakeLock()
                    if (_runtimeState.value is ServiceRuntimeState.Running && exitCode != 0) {
                        _runtimeState.value = ServiceRuntimeState.Error(
                            "Core engine berhenti (exit $exitCode): $lastLine"
                        )
                    } else if (_runtimeState.value !is ServiceRuntimeState.Error) {
                        _runtimeState.value = ServiceRuntimeState.Stopped
                    }
                    stopSelf()
                }
            }
        } catch (e: Exception) {
            val err = "Gagal mengeksekusi $CORE_BINARY_NAME: ${e.message}"
            Log.e(TAG, err, e)
            releaseWakeLock()
            _runtimeState.value = ServiceRuntimeState.Error(err)
            stopSelf()
        }
    }

    private fun stopDaemonAndService() {
        terminateCoreProcess()
        releaseWakeLock()
        _runtimeState.value = ServiceRuntimeState.Stopped
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    private fun terminateCoreProcess() {
        val proc = coreProcess ?: return
        coreProcess = null
        outputReaderJob?.cancel()
        outputReaderJob = null

        try {
            proc.destroy()
            val exited = proc.waitFor(3, TimeUnit.SECONDS)
            if (!exited && proc.isAlive) {
                Log.w(TAG, "Core daemon tidak berhenti dalam 3 detik, memaksa terminasi...")
                proc.destroyForcibly()
            }
        } catch (e: Exception) {
            Log.e(TAG, "Error saat menghentikan core daemon", e)
            runCatching { proc.destroyForcibly() }
        }
    }

    private fun acquireWakeLock() {
        if (wakeLock?.isHeld == true) return
        val powerManager = getSystemService(Context.POWER_SERVICE) as PowerManager
        wakeLock = powerManager.newWakeLock(
            PowerManager.PARTIAL_WAKE_LOCK,
            WAKELOCK_TAG
        ).apply {
            setReferenceCounted(false)
            acquire()
        }
        Log.i(TAG, "PARTIAL_WAKE_LOCK aktif.")
    }

    private fun releaseWakeLock() {
        wakeLock?.let { lock ->
            if (lock.isHeld) {
                runCatching { lock.release() }
                Log.i(TAG, "PARTIAL_WAKE_LOCK dilepas.")
            }
        }
        wakeLock = null
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "PocketVPS Server Service",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = "Menjaga PocketVPS Rust Web Server & Tunnel tetap berjalan di latar belakang"
                setShowBadge(false)
            }
            val manager = getSystemService(NotificationManager::class.java)
            manager.createNotificationChannel(channel)
        }
    }

    private fun buildNotification(contentText: String): Notification {
        val openAppIntent = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
            },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        val stopIntent = PendingIntent.getService(
            this,
            1,
            Intent(this, ServerForegroundService::class.java).apply {
                action = ACTION_STOP
            },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle("PocketVPS Running")
            .setContentText(contentText)
            .setSmallIcon(R.drawable.ic_launcher_foreground)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(openAppIntent)
            .addAction(0, "Stop Server", stopIntent)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .build()
    }

    private fun startForegroundWithNotification(text: String) {
        val notification = buildNotification(text)
        val fgsType = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE
        } else {
            0
        }
        ServiceCompat.startForeground(this, NOTIFICATION_ID, notification, fgsType)
    }

    private fun updateNotification(text: String) {
        val manager = getSystemService(NotificationManager::class.java)
        manager.notify(NOTIFICATION_ID, buildNotification(text))
    }

    override fun onDestroy() {
        terminateCoreProcess()
        releaseWakeLock()
        serviceScope.cancel()
        if (_runtimeState.value is ServiceRuntimeState.Running ||
            _runtimeState.value is ServiceRuntimeState.Starting
        ) {
            _runtimeState.value = ServiceRuntimeState.Stopped
        }
        super.onDestroy()
    }

    private fun generateRandomHexKey(): String {
        val bytes = ByteArray(32)
        SecureRandom().nextBytes(bytes)
        return bytes.joinToString("") { "%02x".format(it) }
    }

    companion object {
        private const val TAG = "PocketVPSService"
        private const val CHANNEL_ID = "pocketvps_server_channel"
        private const val NOTIFICATION_ID = 1001
        private const val WAKELOCK_TAG = "PocketVPS::ServerWakeLock"

        private const val CORE_BINARY_NAME = "libpanel_core.so"
        private const val CLOUDFLARED_BINARY_NAME = "libcloudflared.so"

        const val WEB_PORT = 8080
        const val API_PORT = 9090

        const val ACTION_START = "com.pocketvps.app.action.START_SERVER"
        const val ACTION_STOP = "com.pocketvps.app.action.STOP_SERVER"

        @Volatile
        var internalApiKey: String = ""
            private set

        private val _runtimeState = MutableStateFlow<ServiceRuntimeState>(ServiceRuntimeState.Stopped)
        val runtimeState: StateFlow<ServiceRuntimeState> = _runtimeState.asStateFlow()

        fun startServer(context: Context) {
            val intent = Intent(context, ServerForegroundService::class.java).apply {
                action = ACTION_START
            }
            ContextCompat.startForegroundService(context, intent)
        }

        fun stopServer(context: Context) {
            val intent = Intent(context, ServerForegroundService::class.java).apply {
                action = ACTION_STOP
            }
            context.startService(intent)
        }
    }
}
