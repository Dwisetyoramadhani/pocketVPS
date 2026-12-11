package com.pocketvps.app.viewmodel

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.pocketvps.app.model.BatteryInfo
import com.pocketvps.app.model.CreateSiteRequest
import com.pocketvps.app.model.LogEntry
import com.pocketvps.app.model.ServerStatus
import com.pocketvps.app.model.ServiceRuntimeState
import com.pocketvps.app.model.SiteConfig
import com.pocketvps.app.network.PanelApiClient
import com.pocketvps.app.service.ServerForegroundService
import com.pocketvps.app.util.DeviceMonitor
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

data class DashboardUiState(
    val serviceState: ServiceRuntimeState = ServiceRuntimeState.Stopped,
    val serverStatus: ServerStatus? = null,
    val sites: List<SiteConfig> = emptyList(),
    val battery: BatteryInfo = BatteryInfo(),
    val localIp: String = "127.0.0.1",
    val logs: List<LogEntry> = emptyList(),
    val isTunnelBusy: Boolean = false,
    val bannerMessage: String? = null,
) {
    val isServerRunning: Boolean
        get() = serviceState is ServiceRuntimeState.Running

    val isServerStarting: Boolean
        get() = serviceState is ServiceRuntimeState.Starting
}

class DashboardViewModel(application: Application) : AndroidViewModel(application) {

    private val apiClient = PanelApiClient()

    private val _uiState = MutableStateFlow(
        DashboardUiState(localIp = DeviceMonitor.getLocalIpAddress())
    )
    val uiState: StateFlow<DashboardUiState> = _uiState.asStateFlow()

    private var statusPollingJob: Job? = null
    private var logStreamJob: Job? = null

    init {
        observeBattery()
        observeServiceLifecycle()
        refreshLocalIpPeriodically()
    }

    private fun observeBattery() {
        viewModelScope.launch {
            DeviceMonitor.observeBattery(getApplication()).collect { info ->
                _uiState.update { it.copy(battery = info) }
            }
        }
    }

    private fun refreshLocalIpPeriodically() {
        viewModelScope.launch {
            while (isActive) {
                val ip = DeviceMonitor.getLocalIpAddress()
                _uiState.update { it.copy(localIp = ip) }
                delay(5_000)
            }
        }
    }

    private fun observeServiceLifecycle() {
        viewModelScope.launch {
            ServerForegroundService.runtimeState.collect { state ->
                _uiState.update { current ->
                    current.copy(
                        serviceState = state,
                        serverStatus = if (state is ServiceRuntimeState.Running) current.serverStatus else null,
                        sites = if (state is ServiceRuntimeState.Running) current.sites else emptyList(),
                        bannerMessage = if (state is ServiceRuntimeState.Error) state.message else current.bannerMessage,
                    )
                }

                when (state) {
                    is ServiceRuntimeState.Running -> {
                        startStatusPolling()
                        startLogStreaming()
                    }
                    is ServiceRuntimeState.Stopped,
                    is ServiceRuntimeState.Error -> {
                        stopApiCollectors()
                    }
                    is ServiceRuntimeState.Starting -> Unit
                }
            }
        }
    }

    private fun startStatusPolling() {
        statusPollingJob?.cancel()
        statusPollingJob = viewModelScope.launch {
            delay(400)
            var tick = 0
            while (isActive) {
                apiClient.getStatus().onSuccess { status ->
                    _uiState.update { it.copy(serverStatus = status) }
                }
                if (tick % 3 == 0) {
                    apiClient.getSites().onSuccess { list ->
                        _uiState.update { it.copy(sites = list) }
                    }
                }
                tick++
                delay(2_000)
            }
        }
    }

    private fun startLogStreaming() {
        logStreamJob?.cancel()
        logStreamJob = viewModelScope.launch {
            delay(500)
            while (isActive && _uiState.value.isServerRunning) {
                apiClient.streamLogs()
                    .catch { }
                    .collect { entry ->
                        _uiState.update { state ->
                            val updated = (state.logs + entry).takeLast(MAX_LOG_LINES)
                            state.copy(logs = updated)
                        }
                    }
                delay(2_000)
            }
        }
    }

    private fun stopApiCollectors() {
        statusPollingJob?.cancel()
        statusPollingJob = null
        logStreamJob?.cancel()
        logStreamJob = null
    }

    fun startServer() {
        _uiState.update { it.copy(bannerMessage = null) }
        ServerForegroundService.startServer(getApplication())
    }

    fun stopServer() {
        _uiState.update { it.copy(bannerMessage = null) }
        ServerForegroundService.stopServer(getApplication())
    }

    fun createSite(
        name: String,
        domain: String,
        siteType: String,
        spaMode: Boolean,
        proxyTarget: String?,
    ) {
        viewModelScope.launch {
            val req = CreateSiteRequest(
                name = name.trim(),
                domain = domain.trim(),
                siteType = siteType,
                spaMode = spaMode,
                proxyTarget = proxyTarget?.trim()?.ifBlank { null },
            )
            apiClient.createSite(req).fold(
                onSuccess = { resp ->
                    _uiState.update { it.copy(bannerMessage = resp.message) }
                    apiClient.getSites().onSuccess { list ->
                        _uiState.update { it.copy(sites = list) }
                    }
                },
                onFailure = { err ->
                    _uiState.update { it.copy(bannerMessage = "Gagal membuat site: ${err.message}") }
                }
            )
        }
    }

    fun deleteSite(siteId: String) {
        viewModelScope.launch {
            apiClient.deleteSite(siteId).fold(
                onSuccess = { resp ->
                    _uiState.update { it.copy(bannerMessage = resp.message) }
                    apiClient.getSites().onSuccess { list ->
                        _uiState.update { it.copy(sites = list) }
                    }
                },
                onFailure = { err ->
                    _uiState.update { it.copy(bannerMessage = "Gagal menghapus site: ${err.message}") }
                }
            )
        }
    }

    fun startTunnel(token: String) {
        if (!_uiState.value.isServerRunning) {
            _uiState.update { it.copy(bannerMessage = "Nyalakan server utama terlebih dahulu.") }
            return
        }
        viewModelScope.launch {
            _uiState.update { it.copy(isTunnelBusy = true, bannerMessage = null) }
            val result = apiClient.startTunnel(token)
            result.fold(
                onSuccess = { resp ->
                    _uiState.update { it.copy(isTunnelBusy = false, bannerMessage = resp.message) }
                    apiClient.getStatus().onSuccess { status ->
                        _uiState.update { it.copy(serverStatus = status) }
                    }
                },
                onFailure = { err ->
                    _uiState.update {
                        it.copy(
                            isTunnelBusy = false,
                            bannerMessage = "Gagal menghubungi Panel API: ${err.message}"
                        )
                    }
                }
            )
        }
    }

    fun stopTunnel() {
        viewModelScope.launch {
            _uiState.update { it.copy(isTunnelBusy = true, bannerMessage = null) }
            val result = apiClient.stopTunnel()
            result.fold(
                onSuccess = { resp ->
                    _uiState.update { it.copy(isTunnelBusy = false, bannerMessage = resp.message) }
                    apiClient.getStatus().onSuccess { status ->
                        _uiState.update { it.copy(serverStatus = status) }
                    }
                },
                onFailure = { err ->
                    _uiState.update {
                        it.copy(
                            isTunnelBusy = false,
                            bannerMessage = "Gagal menghentikan tunnel: ${err.message}"
                        )
                    }
                }
            )
        }
    }

    fun clearLogs() {
        _uiState.update { it.copy(logs = emptyList()) }
    }

    fun dismissBanner() {
        _uiState.update { it.copy(bannerMessage = null) }
    }

    override fun onCleared() {
        stopApiCollectors()
        apiClient.close()
        super.onCleared()
    }

    companion object {
        private const val MAX_LOG_LINES = 250
    }
}
