package com.pocketvps.app.network

import com.pocketvps.app.model.ApiMessage
import com.pocketvps.app.model.CreateSiteRequest
import com.pocketvps.app.model.LogEntry
import com.pocketvps.app.model.ServerStatus
import com.pocketvps.app.model.SiteConfig
import com.pocketvps.app.model.TunnelActionResponse
import com.pocketvps.app.model.TunnelStartRequest
import com.pocketvps.app.service.ServerForegroundService
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.withContext
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import java.io.IOException
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import java.util.concurrent.TimeUnit

class PanelApiClient(
    private val host: String = "127.0.0.1",
    private val port: Int = 9090,
) {
    private val baseHttpUrl = "http://$host:$port"
    private val logsWsUrl = "ws://$host:$port/api/logs"

    private val json = Json {
        ignoreUnknownKeys = true
        isLenient = true
    }

    private val client = OkHttpClient.Builder()
        .connectTimeout(3, TimeUnit.SECONDS)
        .readTimeout(5, TimeUnit.SECONDS)
        .writeTimeout(5, TimeUnit.SECONDS)
        .pingInterval(20, TimeUnit.SECONDS)
        .build()

    private val jsonMediaType = "application/json; charset=utf-8".toMediaType()
    private val timeFormatter = DateTimeFormatter.ofPattern("HH:mm:ss")

    private fun Request.Builder.withInternalAuth(): Request.Builder {
        val key = ServerForegroundService.internalApiKey
        if (key.isNotEmpty()) {
            header("X-PocketVPS-Key", key)
        }
        return this
    }

    suspend fun getStatus(): Result<ServerStatus> = withContext(Dispatchers.IO) {
        runCatching {
            val request = Request.Builder()
                .url("$baseHttpUrl/api/status")
                .withInternalAuth()
                .get()
                .build()

            client.newCall(request).execute().use { response ->
                val body = response.body?.string().orEmpty()
                if (!response.isSuccessful) {
                    throw IOException("HTTP ${response.code}: $body")
                }
                json.decodeFromString<ServerStatus>(body)
            }
        }
    }

    suspend fun getSites(): Result<List<SiteConfig>> = withContext(Dispatchers.IO) {
        runCatching {
            val request = Request.Builder()
                .url("$baseHttpUrl/api/sites")
                .withInternalAuth()
                .get()
                .build()

            client.newCall(request).execute().use { response ->
                val body = response.body?.string().orEmpty()
                if (!response.isSuccessful) {
                    throw IOException("HTTP ${response.code}: $body")
                }
                json.decodeFromString(ListSerializer(SiteConfig.serializer()), body)
            }
        }
    }

    suspend fun createSite(req: CreateSiteRequest): Result<ApiMessage> = withContext(Dispatchers.IO) {
        runCatching {
            val payload = json.encodeToString(CreateSiteRequest.serializer(), req)
            val request = Request.Builder()
                .url("$baseHttpUrl/api/sites")
                .withInternalAuth()
                .post(payload.toRequestBody(jsonMediaType))
                .build()

            client.newCall(request).execute().use { response ->
                val body = response.body?.string().orEmpty()
                runCatching { json.decodeFromString<ApiMessage>(body) }
                    .getOrElse {
                        ApiMessage(
                            success = response.isSuccessful,
                            message = body.ifBlank { "HTTP ${response.code}" }
                        )
                    }
            }
        }
    }

    suspend fun deleteSite(siteId: String): Result<ApiMessage> = withContext(Dispatchers.IO) {
        runCatching {
            val request = Request.Builder()
                .url("$baseHttpUrl/api/sites/$siteId")
                .withInternalAuth()
                .delete()
                .build()

            client.newCall(request).execute().use { response ->
                val body = response.body?.string().orEmpty()
                runCatching { json.decodeFromString<ApiMessage>(body) }
                    .getOrElse {
                        ApiMessage(
                            success = response.isSuccessful,
                            message = body.ifBlank { "HTTP ${response.code}" }
                        )
                    }
            }
        }
    }

    suspend fun startTunnel(token: String): Result<TunnelActionResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val payload = json.encodeToString(
                TunnelStartRequest.serializer(),
                TunnelStartRequest(token = token.trim())
            )
            val request = Request.Builder()
                .url("$baseHttpUrl/api/tunnel/start")
                .withInternalAuth()
                .post(payload.toRequestBody(jsonMediaType))
                .build()

            client.newCall(request).execute().use { response ->
                val body = response.body?.string().orEmpty()
                runCatching { json.decodeFromString<TunnelActionResponse>(body) }
                    .getOrElse {
                        TunnelActionResponse(
                            success = response.isSuccessful,
                            message = body.ifBlank { "HTTP ${response.code}" },
                        )
                    }
            }
        }
    }

    suspend fun stopTunnel(): Result<TunnelActionResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val request = Request.Builder()
                .url("$baseHttpUrl/api/tunnel/stop")
                .withInternalAuth()
                .post("{}".toRequestBody(jsonMediaType))
                .build()

            client.newCall(request).execute().use { response ->
                val body = response.body?.string().orEmpty()
                runCatching { json.decodeFromString<TunnelActionResponse>(body) }
                    .getOrElse {
                        TunnelActionResponse(
                            success = response.isSuccessful,
                            message = body.ifBlank { "HTTP ${response.code}" },
                        )
                    }
            }
        }
    }

    fun streamLogs(): Flow<LogEntry> = callbackFlow {
        val request = Request.Builder()
            .url(logsWsUrl)
            .withInternalAuth()
            .build()

        val ws = client.newWebSocket(request, object : WebSocketListener() {
            override fun onOpen(webSocket: WebSocket, response: Response) {
                trySend(
                    LogEntry(
                        timestamp = LocalTime.now().format(timeFormatter),
                        level = "INFO",
                        source = "panel",
                        message = "Terhubung ke live log stream ($logsWsUrl)"
                    )
                )
            }

            override fun onMessage(webSocket: WebSocket, text: String) {
                val entry = runCatching {
                    json.decodeFromString<LogEntry>(text)
                }.getOrElse {
                    LogEntry(
                        timestamp = LocalTime.now().format(timeFormatter),
                        level = "INFO",
                        source = "raw",
                        message = text
                    )
                }
                trySend(entry)
            }

            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                close(t)
            }

            override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                close()
            }
        })

        awaitClose {
            ws.close(1000, "Client unsubscribed")
        }
    }

    fun close() {
        client.dispatcher.executorService.shutdown()
        client.connectionPool.evictAll()
    }
}
