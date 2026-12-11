package com.pocketvps.app.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
data class ServerStatus(
    val status: String = "stopped",
    val version: String = "0.2.0",
    @SerialName("uptime_seconds")
    val uptimeSeconds: Long = 0L,
    @SerialName("web_port")
    val webPort: Int = 8080,
    @SerialName("api_port")
    val apiPort: Int = 9090,
    @SerialName("www_dir")
    val wwwDir: String = "",
    @SerialName("data_dir")
    val dataDir: String = "",
    @SerialName("cpu_usage_percent")
    val cpuUsagePercent: Float = 0f,
    @SerialName("ram_used_mb")
    val ramUsedMb: Long = 0L,
    @SerialName("ram_total_mb")
    val ramTotalMb: Long = 0L,
    @SerialName("ram_usage_percent")
    val ramUsagePercent: Float = 0f,
    @SerialName("tunnel_running")
    val tunnelRunning: Boolean = false,
    @SerialName("tunnel_pid")
    val tunnelPid: Long? = null,
    @SerialName("cloudflared_available")
    val cloudflaredAvailable: Boolean = false,
    @SerialName("total_sites")
    val totalSites: Int = 0,
    @SerialName("active_sites")
    val activeSites: Int = 0,
    @SerialName("using_default_password")
    val usingDefaultPassword: Boolean = true,
)

@Serializable
data class SiteConfig(
    val id: String,
    val name: String,
    val domain: String,
    @SerialName("site_type")
    val siteType: String = "static",
    @SerialName("spa_mode")
    val spaMode: Boolean = true,
    @SerialName("proxy_target")
    val proxyTarget: String? = null,
    val enabled: Boolean = true,
    @SerialName("is_default")
    val isDefault: Boolean = false,
    @SerialName("created_at")
    val createdAt: String = "",
)

@Serializable
data class CreateSiteRequest(
    val name: String,
    val domain: String,
    @SerialName("site_type")
    val siteType: String = "static",
    @SerialName("spa_mode")
    val spaMode: Boolean = true,
    @SerialName("proxy_target")
    val proxyTarget: String? = null,
    @SerialName("is_default")
    val isDefault: Boolean = false,
)

@Serializable
data class ApiMessage(
    val success: Boolean = false,
    val message: String = "",
)

@Serializable
data class TunnelStartRequest(
    val token: String,
)

@Serializable
data class TunnelActionResponse(
    val success: Boolean,
    val message: String,
    @SerialName("tunnel_running")
    val tunnelRunning: Boolean = false,
    @SerialName("tunnel_pid")
    val tunnelPid: Long? = null,
)

@Serializable
data class LogEntry(
    val timestamp: String,
    val level: String,
    val source: String,
    val message: String,
)

data class BatteryInfo(
    val temperatureC: Float = 0f,
    val levelPercent: Int = 0,
    val isCharging: Boolean = false,
) {
    val isOverheating: Boolean
        get() = temperatureC > OVERHEAT_THRESHOLD_C

    companion object {
        const val OVERHEAT_THRESHOLD_C = 42.0f
    }
}

sealed interface ServiceRuntimeState {
    data object Stopped : ServiceRuntimeState
    data object Starting : ServiceRuntimeState
    data class Running(val wwwDir: String) : ServiceRuntimeState
    data class Error(val message: String) : ServiceRuntimeState
}
