package com.pocketvps.app.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Cloud
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.DeviceThermostat
import androidx.compose.material.icons.rounded.Language
import androidx.compose.material.icons.rounded.Memory
import androidx.compose.material.icons.rounded.OpenInBrowser
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Router
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.pocketvps.app.model.BatteryInfo
import com.pocketvps.app.model.LogEntry
import com.pocketvps.app.model.ServerStatus
import com.pocketvps.app.model.ServiceRuntimeState
import com.pocketvps.app.model.SiteConfig
import com.pocketvps.app.ui.theme.PocketAmber
import com.pocketvps.app.ui.theme.PocketBg
import com.pocketvps.app.ui.theme.PocketBorder
import com.pocketvps.app.ui.theme.PocketCyan
import com.pocketvps.app.ui.theme.PocketEmerald
import com.pocketvps.app.ui.theme.PocketRed
import com.pocketvps.app.ui.theme.PocketSurface
import com.pocketvps.app.ui.theme.PocketTerminalBg
import com.pocketvps.app.ui.theme.PocketTextMuted
import com.pocketvps.app.ui.theme.PocketTextPrimary
import com.pocketvps.app.viewmodel.DashboardUiState
import com.pocketvps.app.viewmodel.DashboardViewModel
import kotlinx.coroutines.launch
import java.util.Locale

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DashboardScreen(
    viewModel: DashboardViewModel,
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val snackbarHostState = remember { SnackbarHostState() }
    val coroutineScope = rememberCoroutineScope()
    val clipboard = LocalClipboardManager.current
    val uriHandler = LocalUriHandler.current

    var showTunnelDialog by rememberSaveable { mutableStateOf(false) }
    var showAddSiteDialog by rememberSaveable { mutableStateOf(false) }

    LaunchedEffect(state.bannerMessage) {
        val msg = state.bannerMessage ?: return@LaunchedEffect
        snackbarHostState.showSnackbar(msg)
        viewModel.dismissBanner()
    }

    Scaffold(
        containerColor = PocketBg,
        snackbarHost = { SnackbarHost(hostState = snackbarHostState) },
        topBar = {
            TopAppBar(
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = PocketBg,
                    titleContentColor = PocketTextPrimary,
                ),
                title = {
                    Column {
                        Text(
                            text = "PocketVPS",
                            style = MaterialTheme.typography.titleLarge,
                        )
                        Text(
                            text = "Mini VPS • Multi-Site Hosting Panel",
                            style = MaterialTheme.typography.labelMedium,
                            color = PocketTextMuted,
                        )
                    }
                },
                actions = {
                    ServerStatusPill(serviceState = state.serviceState)
                    Spacer(modifier = Modifier.width(12.dp))
                }
            )
        }
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            if (state.battery.isOverheating) {
                ThermalWarningBanner(temperatureC = state.battery.temperatureC)
            }

            MainServerControlCard(
                state = state,
                onStartServer = viewModel::startServer,
                onStopServer = viewModel::stopServer,
                onCopyUrl = { url ->
                    clipboard.setText(AnnotatedString(url))
                    coroutineScope.launch {
                        snackbarHostState.showSnackbar("URL disalin: $url")
                    }
                }
            )

            // Kartu Akses Web Hosting Panel (Buka dari Browser Laptop/HP untuk Deploy ZIP & Editor)
            WebHostingPanelCard(
                isServerRunning = state.isServerRunning,
                localIp = state.localIp,
                apiPort = state.serverStatus?.apiPort ?: 9090,
                usingDefaultPassword = state.serverStatus?.usingDefaultPassword ?: true,
                onOpenBrowser = { url ->
                    runCatching { uriHandler.openUri(url) }
                },
                onCopyUrl = { url ->
                    clipboard.setText(AnnotatedString(url))
                    coroutineScope.launch {
                        snackbarHostState.showSnackbar("URL Web Panel disalin: $url")
                    }
                }
            )

            MetricsSection(
                serverStatus = state.serverStatus,
                battery = state.battery,
                localIp = state.localIp,
            )

            // Daftar Website / Virtual Host
            SitesOverviewCard(
                isServerRunning = state.isServerRunning,
                sites = state.sites,
                onAddSite = { showAddSiteDialog = true },
                onDeleteSite = viewModel::deleteSite,
            )

            CloudflareTunnelCard(
                isServerRunning = state.isServerRunning,
                serverStatus = state.serverStatus,
                isTunnelBusy = state.isTunnelBusy,
                onOpenTokenDialog = { showTunnelDialog = true },
                onStopTunnel = viewModel::stopTunnel,
            )

            LiveLogTerminalCard(
                logs = state.logs,
                isServerRunning = state.isServerRunning,
                onClearLogs = viewModel::clearLogs,
            )

            Spacer(modifier = Modifier.height(16.dp))
        }
    }

    if (showTunnelDialog) {
        CloudflareTokenDialog(
            onDismiss = { showTunnelDialog = false },
            onConfirm = { token ->
                showTunnelDialog = false
                viewModel.startTunnel(token)
            }
        )
    }

    if (showAddSiteDialog) {
        AddSiteDialog(
            onDismiss = { showAddSiteDialog = false },
            onConfirm = { name, domain, type, spaMode, proxyTarget ->
                showAddSiteDialog = false
                viewModel.createSite(name, domain, type, spaMode, proxyTarget)
            }
        )
    }
}

@Composable
private fun ServerStatusPill(serviceState: ServiceRuntimeState) {
    val (label, dotColor) = when (serviceState) {
        is ServiceRuntimeState.Running -> "AKTIF" to PocketEmerald
        is ServiceRuntimeState.Starting -> "MEMULAI" to PocketAmber
        is ServiceRuntimeState.Error -> "ERROR" to PocketRed
        is ServiceRuntimeState.Stopped -> "MATI" to PocketTextMuted
    }

    Surface(
        color = dotColor.copy(alpha = 0.14f),
        shape = RoundedCornerShape(999.dp),
        border = BorderStroke(1.dp, dotColor.copy(alpha = 0.45f)),
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(8.dp)
                    .clip(CircleShape)
                    .background(dotColor)
            )
            Text(
                text = label,
                color = dotColor,
                fontSize = 11.sp,
                fontWeight = FontWeight.Bold,
            )
        }
    }
}

@Composable
private fun ThermalWarningBanner(temperatureC: Float) {
    Card(
        colors = CardDefaults.cardColors(containerColor = Color(0xFF450A0A)),
        border = BorderStroke(1.dp, PocketRed),
        shape = RoundedCornerShape(14.dp),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Row(
            modifier = Modifier.padding(14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Icon(
                imageVector = Icons.Rounded.WarningAmber,
                contentDescription = "Peringatan Suhu Tinggi",
                tint = PocketRed,
                modifier = Modifier.size(28.dp),
            )
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = String.format(
                        Locale.US,
                        "PERINGATAN SUHU TINGGI (%.1f°C > 42°C)",
                        temperatureC
                    ),
                    color = Color(0xFFFECACA),
                    fontWeight = FontWeight.Bold,
                    fontSize = 13.sp,
                )
                Spacer(modifier = Modifier.height(2.dp))
                Text(
                    text = "Suhu baterai melampaui batas aman. Lepaskan charger, tingkatkan ventilasi, atau hentikan server sementara.",
                    color = Color(0xFFFCA5A5),
                    fontSize = 12.sp,
                    lineHeight = 16.sp,
                )
            }
        }
    }
}

@Composable
private fun MainServerControlCard(
    state: DashboardUiState,
    onStartServer: () -> Unit,
    onStopServer: () -> Unit,
    onCopyUrl: (String) -> Unit,
) {
    val webPort = state.serverStatus?.webPort ?: 8080
    val localUrl = "http://${state.localIp}:$webPort"

    Card(
        colors = CardDefaults.cardColors(containerColor = PocketSurface),
        border = BorderStroke(1.dp, PocketBorder),
        shape = RoundedCornerShape(16.dp),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Column {
                Text(
                    text = "Core Engine (Rust / Axum vHost)",
                    style = MaterialTheme.typography.titleMedium,
                    color = PocketTextPrimary,
                )
                Text(
                    text = if (state.isServerRunning) {
                        "Multi-Site Web :$webPort  •  Web Panel :9090"
                    } else {
                        "Virtual Host Static/SPA, Reverse Proxy & Panel Admin"
                    },
                    style = MaterialTheme.typography.labelMedium,
                    color = PocketTextMuted,
                )
            }

            Surface(
                color = PocketTerminalBg,
                shape = RoundedCornerShape(10.dp),
                border = BorderStroke(1.dp, PocketBorder),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        modifier = Modifier.weight(1f),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Router,
                            contentDescription = null,
                            tint = PocketCyan,
                            modifier = Modifier.size(18.dp),
                        )
                        Column {
                            Text(
                                text = "Alamat Web Server (LAN)",
                                fontSize = 11.sp,
                                color = PocketTextMuted,
                            )
                            Text(
                                text = localUrl,
                                fontFamily = FontFamily.Monospace,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.SemiBold,
                                color = PocketCyan,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                    IconButton(onClick = { onCopyUrl(localUrl) }) {
                        Icon(
                            imageVector = Icons.Rounded.ContentCopy,
                            contentDescription = "Salin URL",
                            tint = PocketTextMuted,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
            }

            if (state.isServerRunning || state.isServerStarting) {
                Button(
                    onClick = onStopServer,
                    enabled = !state.isServerStarting,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = PocketRed,
                        contentColor = Color.White,
                    ),
                    shape = RoundedCornerShape(12.dp),
                    contentPadding = PaddingValues(vertical = 14.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    if (state.isServerStarting) {
                        CircularProgressIndicator(
                            modifier = Modifier.size(18.dp),
                            strokeWidth = 2.dp,
                            color = Color.White,
                        )
                        Spacer(modifier = Modifier.width(8.dp))
                        Text("Memulai Server...", fontWeight = FontWeight.Bold)
                    } else {
                        Icon(Icons.Rounded.Stop, contentDescription = null)
                        Spacer(modifier = Modifier.width(8.dp))
                        Text("Hentikan Server Utama", fontWeight = FontWeight.Bold)
                    }
                }
            } else {
                Button(
                    onClick = onStartServer,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = PocketEmerald,
                        contentColor = Color(0xFF04261B),
                    ),
                    shape = RoundedCornerShape(12.dp),
                    contentPadding = PaddingValues(vertical = 14.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Icon(Icons.Rounded.PlayArrow, contentDescription = null)
                    Spacer(modifier = Modifier.width(8.dp))
                    Text("Nyalakan Server Utama", fontWeight = FontWeight.Bold)
                }
            }
        }
    }
}

@Composable
private fun WebHostingPanelCard(
    isServerRunning: Boolean,
    localIp: String,
    apiPort: Int,
    usingDefaultPassword: Boolean,
    onOpenBrowser: (String) -> Unit,
    onCopyUrl: (String) -> Unit,
) {
    val panelUrl = "http://$localIp:$apiPort"

    Card(
        colors = CardDefaults.cardColors(containerColor = PocketSurface),
        border = BorderStroke(1.dp, PocketBorder),
        shape = RoundedCornerShape(16.dp),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.OpenInBrowser,
                    contentDescription = null,
                    tint = PocketEmerald,
                )
                Column {
                    Text(
                        text = "Web Hosting Panel (Browser)",
                        style = MaterialTheme.typography.titleMedium,
                    )
                    Text(
                        text = "Upload ZIP website, File Manager, & Code Editor dari laptop/HP",
                        fontSize = 12.sp,
                        color = PocketTextMuted,
                    )
                }
            }

            Surface(
                color = PocketTerminalBg,
                shape = RoundedCornerShape(10.dp),
                border = BorderStroke(1.dp, PocketBorder),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(
                        text = panelUrl,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 13.sp,
                        color = PocketEmerald,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    IconButton(onClick = { onCopyUrl(panelUrl) }) {
                        Icon(
                            imageVector = Icons.Rounded.ContentCopy,
                            contentDescription = "Salin URL Panel",
                            tint = PocketTextMuted,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
            }

            if (usingDefaultPassword) {
                Text(
                    text = "Password login default: pocketvps (segera ubah di menu Settings Web Panel)",
                    fontSize = 11.sp,
                    color = PocketAmber,
                )
            }

            OutlinedButton(
                onClick = { onOpenBrowser(panelUrl) },
                enabled = isServerRunning,
                border = BorderStroke(1.dp, if (isServerRunning) PocketEmerald else PocketBorder),
                colors = ButtonDefaults.outlinedButtonColors(contentColor = PocketEmerald),
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Icon(Icons.Rounded.OpenInBrowser, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(modifier = Modifier.width(8.dp))
                Text("Buka Web Hosting Panel", fontWeight = FontWeight.SemiBold)
            }
        }
    }
}

@Composable
private fun SitesOverviewCard(
    isServerRunning: Boolean,
    sites: List<SiteConfig>,
    onAddSite: () -> Unit,
    onDeleteSite: (String) -> Unit,
) {
    Card(
        colors = CardDefaults.cardColors(containerColor = PocketSurface),
        border = BorderStroke(1.dp, PocketBorder),
        shape = RoundedCornerShape(16.dp),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Language,
                        contentDescription = null,
                        tint = PocketCyan,
                    )
                    Column {
                        Text(
                            text = "Website & Custom Domain (${sites.size})",
                            style = MaterialTheme.typography.titleMedium,
                        )
                        Text(
                            text = "Routing otomatis berdasarkan Host header",
                            fontSize = 11.sp,
                            color = PocketTextMuted,
                        )
                    }
                }
                TextButton(
                    onClick = onAddSite,
                    enabled = isServerRunning,
                ) {
                    Icon(Icons.Rounded.Add, contentDescription = null, modifier = Modifier.size(16.dp))
                    Spacer(modifier = Modifier.width(4.dp))
                    Text("Tambah", fontWeight = FontWeight.Bold)
                }
            }

            if (!isServerRunning) {
                Text(
                    text = "Nyalakan server untuk mengelola daftar website.",
                    fontSize = 12.sp,
                    color = PocketTextMuted,
                )
            } else if (sites.isEmpty()) {
                Text(
                    text = "Memuat daftar website...",
                    fontSize = 12.sp,
                    color = PocketTextMuted,
                )
            } else {
                sites.forEach { site ->
                    Surface(
                        color = PocketTerminalBg,
                        shape = RoundedCornerShape(10.dp),
                        border = BorderStroke(1.dp, PocketBorder),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                ) {
                                    Text(
                                        text = site.name,
                                        fontWeight = FontWeight.SemiBold,
                                        fontSize = 13.sp,
                                        color = PocketTextPrimary,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    Text(
                                        text = if (site.siteType == "proxy") "PROXY" else "STATIC",
                                        fontSize = 10.sp,
                                        fontWeight = FontWeight.Bold,
                                        color = if (site.siteType == "proxy") PocketAmber else PocketEmerald,
                                    )
                                }
                                Text(
                                    text = site.domain,
                                    fontFamily = FontFamily.Monospace,
                                    fontSize = 12.sp,
                                    color = PocketCyan,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            if (site.id != "default") {
                                IconButton(onClick = { onDeleteSite(site.id) }) {
                                    Icon(
                                        imageVector = Icons.Rounded.DeleteOutline,
                                        contentDescription = "Hapus website",
                                        tint = PocketRed,
                                        modifier = Modifier.size(18.dp),
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun MetricsSection(
    serverStatus: ServerStatus?,
    battery: BatteryInfo,
    localIp: String,
) {
    val cpuPercent = serverStatus?.cpuUsagePercent ?: 0f
    val ramPercent = serverStatus?.ramUsagePercent ?: 0f
    val ramSubtitle = if (serverStatus != null && serverStatus.ramTotalMb > 0) {
        "${serverStatus.ramUsedMb} / ${serverStatus.ramTotalMb} MB"
    } else {
        "Menunggu API..."
    }

    val tempColor = when {
        battery.temperatureC > BatteryInfo.OVERHEAT_THRESHOLD_C -> PocketRed
        battery.temperatureC >= 38.0f -> PocketAmber
        else -> PocketEmerald
    }

    val uptimeText = serverStatus?.let { formatUptime(it.uptimeSeconds) } ?: "--:--:--"

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            MetricCard(
                title = "Beban CPU",
                value = if (serverStatus != null) {
                    String.format(Locale.US, "%.1f%%", cpuPercent)
                } else "--",
                subtitle = if (serverStatus != null) "Rust sysinfo" else "Server mati",
                icon = Icons.Rounded.Speed,
                accentColor = PocketCyan,
                progress = (cpuPercent / 100f).coerceIn(0f, 1f),
                modifier = Modifier.weight(1f),
            )
            MetricCard(
                title = "Memori RAM",
                value = if (serverStatus != null) {
                    String.format(Locale.US, "%.0f%%", ramPercent)
                } else "--",
                subtitle = ramSubtitle,
                icon = Icons.Rounded.Memory,
                accentColor = PocketEmerald,
                progress = (ramPercent / 100f).coerceIn(0f, 1f),
                modifier = Modifier.weight(1f),
            )
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            MetricCard(
                title = "Suhu Baterai",
                value = String.format(Locale.US, "%.1f°C", battery.temperatureC),
                subtitle = buildString {
                    append("Baterai ${battery.levelPercent}%")
                    if (battery.isCharging) append(" • Mengisi")
                    if (battery.isOverheating) append(" • PANAS!")
                },
                icon = Icons.Rounded.DeviceThermostat,
                accentColor = tempColor,
                progress = ((battery.temperatureC - 20f) / 35f).coerceIn(0f, 1f),
                highlightBorder = battery.isOverheating,
                modifier = Modifier.weight(1f),
            )
            MetricCard(
                title = "Uptime & IP",
                value = uptimeText,
                subtitle = "IP: $localIp",
                icon = Icons.Rounded.Router,
                accentColor = PocketTextPrimary,
                progress = null,
                modifier = Modifier.weight(1f),
            )
        }
    }
}

@Composable
private fun MetricCard(
    title: String,
    value: String,
    subtitle: String,
    icon: ImageVector,
    accentColor: Color,
    progress: Float?,
    modifier: Modifier = Modifier,
    highlightBorder: Boolean = false,
) {
    Card(
        colors = CardDefaults.cardColors(containerColor = PocketSurface),
        border = BorderStroke(
            width = if (highlightBorder) 1.5.dp else 1.dp,
            color = if (highlightBorder) PocketRed else PocketBorder,
        ),
        shape = RoundedCornerShape(14.dp),
        modifier = modifier,
    ) {
        Column(
            modifier = Modifier.padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Icon(
                    imageVector = icon,
                    contentDescription = null,
                    tint = accentColor,
                    modifier = Modifier.size(16.dp),
                )
                Text(
                    text = title,
                    fontSize = 12.sp,
                    color = PocketTextMuted,
                )
            }
            Text(
                text = value,
                fontSize = 20.sp,
                fontWeight = FontWeight.Bold,
                color = accentColor,
                maxLines = 1,
            )
            if (progress != null) {
                LinearProgressIndicator(
                    progress = { progress },
                    color = accentColor,
                    trackColor = PocketBorder,
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(5.dp)
                        .clip(RoundedCornerShape(999.dp)),
                )
            }
            Text(
                text = subtitle,
                fontSize = 11.sp,
                color = PocketTextMuted,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun CloudflareTunnelCard(
    isServerRunning: Boolean,
    serverStatus: ServerStatus?,
    isTunnelBusy: Boolean,
    onOpenTokenDialog: () -> Unit,
    onStopTunnel: () -> Unit,
) {
    val tunnelRunning = serverStatus?.tunnelRunning == true
    val cloudflaredAvailable = serverStatus?.cloudflaredAvailable ?: true

    Card(
        colors = CardDefaults.cardColors(containerColor = PocketSurface),
        border = BorderStroke(1.dp, PocketBorder),
        shape = RoundedCornerShape(16.dp),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Icon(
                    imageVector = if (tunnelRunning) Icons.Rounded.Cloud else Icons.Rounded.CloudOff,
                    contentDescription = null,
                    tint = if (tunnelRunning) PocketCyan else PocketTextMuted,
                )
                Column {
                    Text(
                        text = "Cloudflare Tunnel (Publik)",
                        style = MaterialTheme.typography.titleMedium,
                    )
                    Text(
                        text = when {
                            !isServerRunning -> "Nyalakan server utama untuk mengaktifkan tunnel"
                            tunnelRunning -> "Terhubung (PID ${serverStatus?.tunnelPid ?: "-"}) • Multi-Domain :8080"
                            !cloudflaredAvailable -> "libcloudflared.so belum terpasang di jniLibs"
                            else -> "Nonaktif — Ekspos multi-domain ke internet"
                        },
                        fontSize = 12.sp,
                        color = if (!cloudflaredAvailable && isServerRunning) PocketAmber else PocketTextMuted,
                    )
                }
            }

            if (tunnelRunning) {
                OutlinedButton(
                    onClick = onStopTunnel,
                    enabled = !isTunnelBusy,
                    border = BorderStroke(1.dp, PocketRed),
                    colors = ButtonDefaults.outlinedButtonColors(contentColor = PocketRed),
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    if (isTunnelBusy) {
                        CircularProgressIndicator(
                            modifier = Modifier.size(16.dp),
                            strokeWidth = 2.dp,
                            color = PocketRed,
                        )
                        Spacer(modifier = Modifier.width(8.dp))
                    }
                    Text("Putuskan Cloudflare Tunnel", fontWeight = FontWeight.SemiBold)
                }
            } else {
                Button(
                    onClick = onOpenTokenDialog,
                    enabled = isServerRunning && !isTunnelBusy,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = PocketCyan,
                        contentColor = Color(0xFF082F49),
                    ),
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    if (isTunnelBusy) {
                        CircularProgressIndicator(
                            modifier = Modifier.size(16.dp),
                            strokeWidth = 2.dp,
                            color = Color(0xFF082F49),
                        )
                        Spacer(modifier = Modifier.width(8.dp))
                    }
                    Text("Hubungkan Tunnel (Input Token)", fontWeight = FontWeight.Bold)
                }
            }
        }
    }
}

@Composable
private fun LiveLogTerminalCard(
    logs: List<LogEntry>,
    isServerRunning: Boolean,
    onClearLogs: () -> Unit,
) {
    val listState = rememberLazyListState()

    LaunchedEffect(logs.size) {
        if (logs.isNotEmpty()) {
            listState.animateScrollToItem(logs.lastIndex)
        }
    }

    Card(
        colors = CardDefaults.cardColors(containerColor = PocketSurface),
        border = BorderStroke(1.dp, PocketBorder),
        shape = RoundedCornerShape(16.dp),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(modifier = Modifier.padding(14.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Terminal,
                        contentDescription = null,
                        tint = PocketEmerald,
                        modifier = Modifier.size(18.dp),
                    )
                    Text(
                        text = "Live Console (WebSocket)",
                        style = MaterialTheme.typography.titleMedium,
                    )
                }
                IconButton(
                    onClick = onClearLogs,
                    enabled = logs.isNotEmpty(),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.DeleteOutline,
                        contentDescription = "Bersihkan log",
                        tint = PocketTextMuted,
                        modifier = Modifier.size(18.dp),
                    )
                }
            }

            Spacer(modifier = Modifier.height(8.dp))

            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(230.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background(PocketTerminalBg)
                    .border(1.dp, PocketBorder, RoundedCornerShape(10.dp))
                    .padding(10.dp),
            ) {
                if (logs.isEmpty()) {
                    Text(
                        text = if (isServerRunning) {
                            "$ Menunggu stream log dari ws://127.0.0.1:9090/api/logs..."
                        } else {
                            "$ Server belum aktif. Tekan 'Nyalakan Server Utama' untuk melihat live log."
                        },
                        fontFamily = FontFamily.Monospace,
                        fontSize = 11.sp,
                        color = PocketTextMuted,
                    )
                } else {
                    LazyColumn(
                        state = listState,
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                        modifier = Modifier.fillMaxSize(),
                    ) {
                        items(logs) { entry ->
                            LogRow(entry = entry)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun LogRow(entry: LogEntry) {
    val levelColor = when (entry.level.uppercase()) {
        "ERROR" -> PocketRed
        "WARN" -> PocketAmber
        "ACCESS" -> PocketEmerald
        "TUNNEL" -> PocketCyan
        else -> PocketTextMuted
    }

    Text(
        text = "[${entry.timestamp}] [${entry.level}] ${entry.message}",
        fontFamily = FontFamily.Monospace,
        fontSize = 11.sp,
        lineHeight = 15.sp,
        color = levelColor,
    )
}

@Composable
private fun CloudflareTokenDialog(
    onDismiss: () -> Unit,
    onConfirm: (String) -> Unit,
) {
    var token by rememberSaveable { mutableStateOf("") }
    var showToken by rememberSaveable { mutableStateOf(false) }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = PocketSurface,
        title = {
            Text(
                text = "Token Cloudflare Tunnel",
                color = PocketTextPrimary,
                fontWeight = FontWeight.Bold,
            )
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    text = "Masukkan token dari Cloudflare Zero Trust. Arahkan Public Hostname website ke http://localhost:8080 (dan opsional subdomain panel ke http://localhost:9090).",
                    fontSize = 13.sp,
                    color = PocketTextMuted,
                )
                OutlinedTextField(
                    value = token,
                    onValueChange = { token = it },
                    label = { Text("Tunnel Token") },
                    placeholder = { Text("eyJhIjoi...") },
                    singleLine = true,
                    visualTransformation = if (showToken) {
                        VisualTransformation.None
                    } else {
                        PasswordVisualTransformation()
                    },
                    trailingIcon = {
                        IconButton(onClick = { showToken = !showToken }) {
                            Icon(
                                imageVector = if (showToken) {
                                    Icons.Rounded.VisibilityOff
                                } else {
                                    Icons.Rounded.Visibility
                                },
                                contentDescription = "Tampilkan token",
                            )
                        }
                    },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = {
            Button(
                onClick = { onConfirm(token.trim()) },
                enabled = token.isNotBlank(),
                colors = ButtonDefaults.buttonColors(
                    containerColor = PocketCyan,
                    contentColor = Color(0xFF082F49),
                ),
            ) {
                Text("Jalankan Tunnel", fontWeight = FontWeight.Bold)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Batal", color = PocketTextMuted)
            }
        }
    )
}

@Composable
private fun AddSiteDialog(
    onDismiss: () -> Unit,
    onConfirm: (name: String, domain: String, siteType: String, spaMode: Boolean, proxyTarget: String?) -> Unit,
) {
    var name by rememberSaveable { mutableStateOf("") }
    var domain by rememberSaveable { mutableStateOf("") }
    var siteType by rememberSaveable { mutableStateOf("static") }
    var spaMode by rememberSaveable { mutableStateOf(true) }
    var proxyTarget by rememberSaveable { mutableStateOf("http://127.0.0.1:8090") }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = PocketSurface,
        title = {
            Text(
                text = "Tambah Website Baru",
                color = PocketTextPrimary,
                fontWeight = FontWeight.Bold,
            )
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = { Text("Nama Website") },
                    placeholder = { Text("Portfolio Saya") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = domain,
                    onValueChange = { domain = it },
                    label = { Text("Custom Domain") },
                    placeholder = { Text("web.domainanda.com") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(
                        selected = siteType == "static",
                        onClick = { siteType = "static" },
                        label = { Text("Static / SPA") },
                    )
                    FilterChip(
                        selected = siteType == "proxy",
                        onClick = { siteType = "proxy" },
                        label = { Text("Reverse Proxy") },
                    )
                }
                if (siteType == "static") {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(checked = spaMode, onCheckedChange = { spaMode = it })
                        Text("SPA Mode (fallback index.html)", fontSize = 13.sp, color = PocketTextPrimary)
                    }
                } else {
                    OutlinedTextField(
                        value = proxyTarget,
                        onValueChange = { proxyTarget = it },
                        label = { Text("Target Backend Lokal") },
                        placeholder = { Text("http://127.0.0.1:8090") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                Text(
                    text = "Setelah dibuat, upload file .zip website Anda lewat Web Hosting Panel di browser (:9090).",
                    fontSize = 11.sp,
                    color = PocketTextMuted,
                )
            }
        },
        confirmButton = {
            Button(
                onClick = {
                    onConfirm(
                        name,
                        domain,
                        siteType,
                        spaMode,
                        if (siteType == "proxy") proxyTarget else null
                    )
                },
                enabled = name.isNotBlank() && domain.isNotBlank(),
                colors = ButtonDefaults.buttonColors(
                    containerColor = PocketEmerald,
                    contentColor = Color(0xFF04261B),
                ),
            ) {
                Text("Simpan", fontWeight = FontWeight.Bold)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Batal", color = PocketTextMuted)
            }
        }
    )
}

private fun formatUptime(totalSeconds: Long): String {
    val hours = totalSeconds / 3600
    val minutes = (totalSeconds % 3600) / 60
    val seconds = totalSeconds % 60
    return String.format(Locale.US, "%02d:%02d:%02d", hours, minutes, seconds)
}
