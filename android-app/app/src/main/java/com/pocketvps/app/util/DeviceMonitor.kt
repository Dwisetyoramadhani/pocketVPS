package com.pocketvps.app.util

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.BatteryManager
import com.pocketvps.app.model.BatteryInfo
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import java.net.Inet4Address
import java.net.NetworkInterface

object DeviceMonitor {

    /**
     * Memantau suhu & status baterai Android secara real-time via ACTION_BATTERY_CHANGED.
     * EXTRA_TEMPERATURE bernilai per-sepuluh derajat Celsius (mis. 425 = 42.5°C).
     */
    fun observeBattery(context: Context): Flow<BatteryInfo> = callbackFlow {
        val appContext = context.applicationContext

        fun parseIntent(intent: Intent?): BatteryInfo {
            if (intent == null) return BatteryInfo()
            val tempTenths = intent.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, 0)
            val level = intent.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
            val scale = intent.getIntExtra(BatteryManager.EXTRA_SCALE, 100).coerceAtLeast(1)
            val status = intent.getIntExtra(BatteryManager.EXTRA_STATUS, -1)
            val isCharging = status == BatteryManager.BATTERY_STATUS_CHARGING ||
                status == BatteryManager.BATTERY_STATUS_FULL

            return BatteryInfo(
                temperatureC = tempTenths / 10.0f,
                levelPercent = if (level >= 0) (level * 100) / scale else 0,
                isCharging = isCharging,
            )
        }

        val receiver = object : BroadcastReceiver() {
            override fun onReceive(ctx: Context?, intent: Intent?) {
                trySend(parseIntent(intent))
            }
        }

        val initialSticky = appContext.registerReceiver(
            receiver,
            IntentFilter(Intent.ACTION_BATTERY_CHANGED)
        )
        trySend(parseIntent(initialSticky))

        awaitClose {
            runCatching { appContext.unregisterReceiver(receiver) }
        }
    }

    /**
     * Mengambil IPv4 lokal perangkat pada jaringan Wi-Fi / LAN tanpa API WiFiManager yang deprecated.
     */
    fun getLocalIpAddress(): String {
        return try {
            val interfaces = NetworkInterface.getNetworkInterfaces()?.toList().orEmpty()
            var fallbackIp: String? = null

            for (iface in interfaces) {
                if (!iface.isUp || iface.isLoopback || iface.isVirtual) continue
                val name = iface.name.lowercase()
                val isPreferred = name.startsWith("wlan") || name.startsWith("eth") || name.startsWith("ap")

                for (addr in iface.inetAddresses.toList()) {
                    if (addr.isLoopbackAddress || addr !is Inet4Address) continue
                    val hostAddress = addr.hostAddress ?: continue
                    if (isPreferred && addr.isSiteLocalAddress) {
                        return hostAddress
                    }
                    if (fallbackIp == null && addr.isSiteLocalAddress) {
                        fallbackIp = hostAddress
                    }
                }
            }
            fallbackIp ?: "127.0.0.1"
        } catch (_: Exception) {
            "127.0.0.1"
        }
    }
}
