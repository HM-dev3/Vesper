package com.vesper.vesper

import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.system.OsConstants
import android.util.Log
import io.vesper.libbox.BridgeOptions
import io.vesper.libbox.BridgeSession
import io.vesper.libbox.CommandServer
import io.vesper.libbox.CommandServerHandler
import io.vesper.libbox.ConnectionOwner
import io.vesper.libbox.InterfaceUpdateListener
import io.vesper.libbox.Libbox
import io.vesper.libbox.LocalDNSTransport
import io.vesper.libbox.NeighborEntryIterator
import io.vesper.libbox.NeighborUpdateListener
import io.vesper.libbox.NetworkInterface as LibboxNetworkInterface
import io.vesper.libbox.NetworkInterfaceIterator
import io.vesper.libbox.Notification as LibboxNotification
import io.vesper.libbox.OverrideOptions
import io.vesper.libbox.PlatformInterface
import io.vesper.libbox.PlatformUser
import io.vesper.libbox.SetupOptions
import io.vesper.libbox.ShellSession
import io.vesper.libbox.SystemProxyStatus
import io.vesper.libbox.TunOptions
import io.vesper.libbox.WIFIState
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.DatagramSocket
import java.net.HttpURLConnection
import java.net.Inet6Address
import java.net.InetSocketAddress
import java.net.InterfaceAddress
import java.net.Proxy
import java.net.Socket
import java.net.SocketTimeoutException
import java.net.URL
import java.util.concurrent.Callable
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

class ConnectionDiagnosticsRunner {
    companion object {
        private const val TAG = "VesperDiag"
        private const val MIN_LARGE_BYTES = 65536
        private const val STALL_16KB_BYTES = 14 * 1024
        private const val CHUNK_STALL_MS = 1200L
        private const val PAYLOAD_64K_BUDGET_MS = 3500L
        private val P204_URLS = listOf(
            "https://www.google.com/generate_204",
            "https://connectivitycheck.gstatic.com/generate_204",
        )
        private val PAYLOAD_URLS = listOf(
            "https://raw.githubusercontent.com/HM-dev3/Vesper/main/Cargo.lock",
            "https://cdn.jsdelivr.net/npm/jquery@3.7.1/dist/jquery.min.js",
            "https://speed.cloudflare.com/__down?bytes=65536",
        )

        @Volatile private var libboxDiagSetupDone = false
    }

    fun run(context: Context, configJson: String, targetsJson: String): List<Map<String, Any?>> {
        val targetList = mutableListOf<JSONObject>()
        val arr = JSONArray(targetsJson)
        for (i in 0 until arr.length()) {
            targetList.add(arr.getJSONObject(i))
        }
        ensureDiagLibbox(context)
        Libbox.checkConfig(configJson)

        val handler = DiagHandler()
        val platform = DiagPlatform(context)
        var server: CommandServer? = null
        val pool = Executors.newFixedThreadPool(minOf(6, maxOf(1, targetList.size)))
        try {
            val srv = CommandServer(handler, platform)
            server = srv
            srv.start()
            val override = OverrideOptions().apply {
                autoRedirect = false
            }
            srv.startOrReloadService(configJson, override)
            platform.reportNow()

            val futures = targetList.map { target ->
                val key = target.optString("key")
                key to pool.submit(Callable {
                    try {
                        probeTarget(target)
                    } catch (error: Exception) {
                        Log.w(TAG, "target probe failed", error)
                        baseRaw(
                            key,
                            cleanError(error.message ?: error.javaClass.simpleName),
                        )
                    }
                })
            }
            val results = mutableListOf<Map<String, Any?>>()
            for ((key, future) in futures) {
                results.add(
                    try {
                        future.get(5_200, TimeUnit.MILLISECONDS)
                    } catch (error: Exception) {
                        future.cancel(true)
                        baseRaw(key, "probe exceeded runner deadline")
                    },
                )
            }
            return results
        } finally {
            pool.shutdownNow()
            runCatching { server?.closeService() }
            runCatching { server?.close() }
            runCatching { platform.close() }
        }
    }

    private fun ensureDiagLibbox(context: Context) {
        if (libboxDiagSetupDone) return
        synchronized(this) {
            if (libboxDiagSetupDone) return
            val base = File(context.filesDir, "diag-libbox/base").apply { mkdirs() }
            val working = File(context.filesDir, "diag-libbox/working").apply { mkdirs() }
            val temporary = File(context.cacheDir, "diag-libbox-tmp").apply { mkdirs() }
            val appVer = runCatching {
                context.packageManager.getPackageInfo(context.packageName, 0).versionName ?: "1.1.2"
            }.getOrDefault("1.1.2")
            val options = SetupOptions().apply {
                basePath = base.absolutePath
                workingPath = working.absolutePath
                tempPath = temporary.absolutePath
                fixAndroidStack = true
                commandServerListenPort = 0
                logMaxLines = 200
                debug = false
                crashReportSource = "vesper-diag"
                appVersion = appVer
                appMarketingVersion = appVer
                oomKillerEnabled = false
                oomKillerDisabled = true
                oomMemoryLimit = 512L * 1024L * 1024L
                powerReportEnabled = false
            }
            Libbox.setup(options)
            libboxDiagSetupDone = true
            Log.i(TAG, "libbox diag setup in main process version=${Libbox.version()} dir=${working.absolutePath}")
        }
    }

    private fun baseRaw(key: String, detail: String? = null): MutableMap<String, Any?> {
        val map = linkedMapOf<String, Any?>()
        map["key"] = key
        map["tcpMs"] = null
        map["tcpError"] = null
        map["tls204Ok"] = false
        map["tls204Ms"] = null
        map["http204Error"] = null
        map["streamOk"] = false
        map["streamBytes"] = 0
        map["streamMs"] = null
        map["streamError"] = null
        map["handshakeOk"] = false
        map["handshakeMs"] = null
        map["warpOn"] = null
        map["exitIpMasked"] = null
        map["detail"] = detail
        return map
    }

    private fun probeTarget(target: JSONObject): Map<String, Any?> {
        val key = target.optString("key")
        if (!target.optBoolean("available", false)) {
            return baseRaw(key, target.optString("unavailableReason"))
        }
        val kind = target.optString("kind", "tcp_tls")
        val localPort = target.optInt("localPort")
        val out = baseRaw(key)
        val socksProxy = Proxy(Proxy.Type.SOCKS, InetSocketAddress("127.0.0.1", localPort))
        val budgetMs = if (kind == "warp") 4000L else 3600L
        val start = SystemClock.elapsedRealtime()
        val deadline = start + budgetMs

        if (kind == "warp") {
            try {
                val text = httpText(
                    "https://www.cloudflare.com/cdn-cgi/trace",
                    socksProxy,
                    minOf(4000L, (deadline - SystemClock.elapsedRealtime()).coerceAtLeast(250L)),
                )
                val ms = (SystemClock.elapsedRealtime() - start).toInt()
                val warpOn = text.lineSequence().any { it.trim() == "warp=on" }
                val ip = text.lineSequence()
                    .firstOrNull { it.startsWith("ip=") }
                    ?.removePrefix("ip=")?.trim().orEmpty()
                out["warpOn"] = warpOn
                out["handshakeMs"] = ms
                out["handshakeOk"] = warpOn
                if (ip.isNotEmpty()) out["exitIpMasked"] = maskIp(ip)
                if (!warpOn) out["detail"] = "WARP trace returned warp=off after $ms ms"
            } catch (error: Exception) {
                val msg = cleanError(error.message ?: error.javaClass.simpleName)
                out["handshakeOk"] = false
                out["detail"] = if (isTimeoutErr(error)) {
                    "WARP handshake timed out within 4000 ms"
                } else {
                    "WARP handshake/UDP failed: $msg"
                }
            }
            return out
        }

        if (kind == "udp_hy2") {
            try {
                expect204(socksProxy, minOf(2000L, (deadline - SystemClock.elapsedRealtime()).coerceAtLeast(200L)))
                val ms = (SystemClock.elapsedRealtime() - start).toInt()
                out["handshakeOk"] = true
                out["handshakeMs"] = ms
                out["tls204Ok"] = true
                out["tls204Ms"] = ms
                val sStart = SystemClock.elapsedRealtime()
                val bytes = fetch64k(socksProxy, minOf(PAYLOAD_64K_BUDGET_MS, (deadline - SystemClock.elapsedRealtime()).coerceAtLeast(250L)))
                out["streamOk"] = true
                out["streamBytes"] = bytes
                out["streamMs"] = (SystemClock.elapsedRealtime() - sStart).toInt()
            } catch (error: Exception) {
                val msg = cleanError(error.message ?: error.javaClass.simpleName)
                if (out["handshakeOk"] != true) {
                    out["handshakeOk"] = false
                    out["http204Error"] = msg
                    out["detail"] = "Hysteria2 QUIC handshake/204 failed: $msg"
                } else {
                    out["streamError"] = msg
                }
            }
            return out
        }

        val host = target.optString("host")
        val port = target.optInt("port")
        try {
            val tcpStart = SystemClock.elapsedRealtime()
            Socket().use { socket ->
                socket.connect(InetSocketAddress(host, port), 1200)
            }
            out["tcpMs"] = (SystemClock.elapsedRealtime() - tcpStart).toInt()
        } catch (error: Exception) {
            val tcpErr = if (isTimeoutErr(error)) "timeout after 1200 ms" else cleanError(error.message ?: error.javaClass.simpleName)
            out["tcpError"] = tcpErr
            out["detail"] = "TCP connect failed: $tcpErr"
            return out
        }

        try {
            val httpStart = SystemClock.elapsedRealtime()
            expect204(socksProxy, minOf(1000L, (deadline - SystemClock.elapsedRealtime()).coerceAtLeast(200L)))
            out["tls204Ok"] = true
            out["tls204Ms"] = (SystemClock.elapsedRealtime() - httpStart).toInt()
        } catch (error: Exception) {
            val msg = cleanError(error.message ?: error.javaClass.simpleName)
            val prefix = if (isTlsLike(msg)) "TLS fail: " else "204 fail: "
            out["http204Error"] = "$prefix$msg"
            out["detail"] = out["http204Error"]
            return out
        }

        try {
            val sStart = SystemClock.elapsedRealtime()
            val bytes = fetch64k(socksProxy, minOf(PAYLOAD_64K_BUDGET_MS, (deadline - SystemClock.elapsedRealtime()).coerceAtLeast(250L)))
            out["streamOk"] = true
            out["streamBytes"] = bytes
            out["streamMs"] = (SystemClock.elapsedRealtime() - sStart).toInt()
        } catch (error: Exception) {
            out["streamError"] = cleanError(error.message ?: "64 KiB stream failed")
        }
        return out
    }

    fun expect204(proxy: Proxy, budgetMs: Long) {
        val start = SystemClock.elapsedRealtime()
        val budget = budgetMs.coerceAtLeast(300L)
        var last: Exception? = null
        for (url in P204_URLS) {
            val left = budget - (SystemClock.elapsedRealtime() - start)
            if (left <= 50) break
            val conn = URL(url).openConnection(proxy) as HttpURLConnection
            try {
                val t = left.toInt().coerceAtLeast(200)
                conn.connectTimeout = minOf(t, 1200)
                conn.readTimeout = minOf(t, 1200)
                conn.useCaches = false
                conn.setRequestProperty("Cache-Control", "no-cache")
                if (conn.responseCode == 204) return
                last = java.io.IOException("HTTP ${conn.responseCode}")
            } catch (e: Exception) {
                last = e
            } finally {
                conn.disconnect()
            }
        }
        throw last ?: java.io.IOException("204 probe timed out")
    }

    private fun httpText(url: String, proxy: Proxy, budgetMs: Long): String {
        val conn = URL(url).openConnection(proxy) as HttpURLConnection
        try {
            val t = budgetMs.toInt().coerceAtLeast(250)
            conn.connectTimeout = minOf(t, 1500)
            conn.readTimeout = minOf(t, 1500)
            conn.useCaches = false
            if (conn.responseCode != 200) throw java.io.IOException("HTTP ${conn.responseCode}")
            return conn.inputStream.bufferedReader().use { it.readText() }
        } finally {
            conn.disconnect()
        }
    }

    fun fetch64k(proxy: Proxy, budgetMs: Long): Int {
        val start = SystemClock.elapsedRealtime()
        val budget = budgetMs.coerceIn(300L, PAYLOAD_64K_BUDGET_MS)
        var lastError: Exception? = null
        for (target in PAYLOAD_URLS) {
            val leftBefore = budget - (SystemClock.elapsedRealtime() - start)
            if (leftBefore <= 150) break
            val conn = URL(target).openConnection(proxy) as HttpURLConnection
            try {
                conn.useCaches = false
                conn.setRequestProperty("Cache-Control", "no-cache")
                conn.setRequestProperty("Accept-Encoding", "identity")
                conn.connectTimeout = minOf(1200L, leftBefore).toInt().coerceAtLeast(200)
                conn.readTimeout = minOf(CHUNK_STALL_MS, leftBefore).toInt().coerceAtLeast(200)
                if (conn.responseCode != 200) {
                    lastError = java.io.IOException("HTTP ${conn.responseCode}")
                    continue
                }
                val input = conn.inputStream
                val buffer = ByteArray(8192)
                var received = 0
                try {
                    while (received < MIN_LARGE_BYTES) {
                        val left = budget - (SystemClock.elapsedRealtime() - start)
                        if (left <= 0) {
                            throw java.io.IOException((if (received >= STALL_16KB_BYTES) "stalled_after_16kb" else "timeout") + " after $received bytes")
                        }
                        conn.readTimeout = minOf(CHUNK_STALL_MS, left).toInt().coerceAtLeast(150)
                        val read = input.read(buffer, 0, minOf(buffer.size, MIN_LARGE_BYTES - received))
                        if (read < 0) {
                            throw java.io.IOException((if (received >= STALL_16KB_BYTES) "stalled_after_16kb EOF" else "truncated EOF") + " after $received bytes")
                        }
                        received += read
                    }
                    return received
                } catch (io: java.io.IOException) {
                    if (received >= STALL_16KB_BYTES || io.message.orEmpty().contains("stalled_after_16kb")) {
                        throw java.io.IOException("stalled_after_16kb ($received bytes)")
                    }
                    throw io
                } finally {
                    runCatching { input.close() }
                }
            } catch (error: Exception) {
                if (error.message.orEmpty().contains("stalled_after_16kb")) throw error
                lastError = error
            } finally {
                conn.disconnect()
            }
        }
        throw lastError ?: java.io.IOException("64 KiB transfer failed within ${budget} ms")
    }

    private fun isTimeoutErr(error: Throwable): Boolean =
        error is SocketTimeoutException || error.message.orEmpty().contains("timed out", ignoreCase = true)

    private fun isTlsLike(text: String): Boolean {
        val lower = text.lowercase()
        return lower.contains("tls") || lower.contains("ssl") || lower.contains("certificate") ||
            lower.contains("handshake") || lower.contains("reset")
    }

    private fun maskIp(raw: String): String {
        val parts = raw.trim().split('.')
        if (parts.size == 4 && parts.all { it.toIntOrNull() in 0..255 }) {
            return "${parts[0]}.${parts[1]}.${parts[2]}.x/24"
        }
        return "masked"
    }

    private fun cleanError(text: String): String {
        val masked = Regex("""\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}""").replace(text) { m ->
            val v = m.value
            if (v == "127.0.0.1") v else maskIp(v)
        }.replace('\n', ' ').replace('\r', ' ').trim()
        return if (masked.length > 140) masked.take(140) + "…" else masked
    }

    private class DiagHandler : CommandServerHandler {
        override fun serviceStop() {}
        override fun serviceReload() {}
        override fun getSystemProxyStatus(): SystemProxyStatus = SystemProxyStatus().apply {
            available = false
            enabled = false
        }
        override fun setSystemProxyEnabled(enabled: Boolean) {}
        override fun triggerNativeCrash() {}
        override fun writeDebugMessage(message: String) {
            Log.d(TAG, message)
        }
        override fun connectSSHAgent(): Int = -1
    }

    private class DiagPlatform(private val context: Context) : PlatformInterface {
        private val connectivity = context.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        private var listener: InterfaceUpdateListener? = null
        private var callback: ConnectivityManager.NetworkCallback? = null
        private val localDns = VesperLocalDnsTransport(connectivity) { directNetwork() }

        fun directNetwork(): Network? {
            val candidates = connectivity.allNetworks.filter { net ->
                val caps = connectivity.getNetworkCapabilities(net)
                caps != null &&
                    !caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN) &&
                    caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            }
            if (candidates.isEmpty()) return null
            return candidates.sortedBy { net ->
                val caps = connectivity.getNetworkCapabilities(net)
                when {
                    caps?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true -> 0
                    caps?.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) == true -> 1
                    caps?.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) == true -> 2
                    else -> 3
                }
            }.first()
        }

        fun reportNow() {
            listener?.let { reportInterface(directNetwork(), it) }
        }

        fun close() {
            callback?.let { runCatching { connectivity.unregisterNetworkCallback(it) } }
            callback = null
            listener = null
        }

        private fun reportInterface(network: Network?, target: InterfaceUpdateListener) {
            if (network == null) {
                target.updateDefaultInterface("", -1, false, false)
                return
            }
            val props: LinkProperties = connectivity.getLinkProperties(network) ?: return
            val name = props.interfaceName ?: return
            val index = runCatching { java.net.NetworkInterface.getByName(name)?.index ?: -1 }.getOrDefault(-1)
            val caps = connectivity.getNetworkCapabilities(network)
            val expensive = caps?.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) == false
            val constrained = caps?.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_CONGESTED) == false
            target.updateDefaultInterface(name, index, expensive, constrained)
            target.updateNetworkPath(network.toString())
        }

        override fun usePlatformAutoDetectInterfaceControl(): Boolean = true

        override fun autoDetectInterfaceControl(fd: Int) {
            val network = directNetwork() ?: return
            val descriptor = runCatching { ParcelFileDescriptor.adoptFd(fd) }.getOrNull() ?: return
            try {
                network.bindSocket(descriptor.fileDescriptor)
            } catch (_: Exception) {
            } finally {
                descriptor.detachFd()
            }
        }

        override fun openTun(options: TunOptions): Int =
            throw UnsupportedOperationException("Diagnostics runs non-TUN mixed inbounds only")

        override fun startDefaultInterfaceMonitor(listener: InterfaceUpdateListener) {
            this.listener = listener
            reportInterface(directNetwork(), listener)
            val cb = object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) {
                    reportInterface(directNetwork(), listener)
                }
                override fun onCapabilitiesChanged(network: Network, networkCapabilities: NetworkCapabilities) {
                    reportInterface(directNetwork(), listener)
                }
                override fun onLinkPropertiesChanged(network: Network, linkProperties: LinkProperties) {
                    reportInterface(directNetwork(), listener)
                }
            }
            runCatching {
                connectivity.registerNetworkCallback(
                    NetworkRequest.Builder().addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET).build(),
                    cb,
                )
                callback = cb
            }
        }

        override fun closeDefaultInterfaceMonitor(listener: InterfaceUpdateListener) {
            if (this.listener === listener) {
                this.listener = null
            }
            callback?.let { runCatching { connectivity.unregisterNetworkCallback(it) } }
            callback = null
        }

        override fun findConnectionOwner(
            ipProtocol: Int,
            sourceAddress: String,
            sourcePort: Int,
            destinationAddress: String,
            destinationPort: Int,
        ): ConnectionOwner = throw UnsupportedOperationException("No connection owner lookup for non-TUN diagnostics")

        override fun getInterfaces(): NetworkInterfaceIterator {
            val result = mutableListOf<LibboxNetworkInterface>()
            for (network in connectivity.allNetworks) {
                val capabilities = connectivity.getNetworkCapabilities(network) ?: continue
                if (capabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) continue
                val properties = connectivity.getLinkProperties(network) ?: continue
                val name = properties.interfaceName ?: continue
                val javaInterface = java.net.NetworkInterface.getByName(name) ?: continue
                result.add(
                    LibboxNetworkInterface().apply {
                        index = javaInterface.index
                        mtu = runCatching { javaInterface.mtu }.getOrDefault(1500)
                        this.name = name
                        addresses = StringArray(
                            javaInterface.interfaceAddresses.mapNotNull { addr -> toPrefix(addr) },
                        )
                        type = when {
                            capabilities.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> Libbox.InterfaceTypeWIFI
                            capabilities.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> Libbox.InterfaceTypeCellular
                            capabilities.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> Libbox.InterfaceTypeEthernet
                            else -> Libbox.InterfaceTypeOther
                        }
                        flags = OsConstants.IFF_UP or OsConstants.IFF_RUNNING
                        dnsServer = StringArray(properties.dnsServers.mapNotNull { it.hostAddress })
                        gateway = StringArray(
                            properties.routes.filter { it.destination.prefixLength == 0 }.mapNotNull { it.gateway?.hostAddress },
                        )
                        metered = !capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
                    },
                )
            }
            return NetworkInterfaceArray(result)
        }

        private fun toPrefix(address: InterfaceAddress): String? {
            val raw = address.address ?: return null
            if (raw is Inet6Address) return null
            return "${raw.hostAddress}/${address.networkPrefixLength}"
        }

        override fun usePlatformBridge(): Boolean = false
        override fun createBridge(options: BridgeOptions?): BridgeSession =
            throw UnsupportedOperationException("No bridge")
        override fun usePlatformShell(): Boolean = false
        override fun checkPlatformShell() {}
        override fun openShellSession(
            user: PlatformUser?,
            command: String?,
            environ: io.vesper.libbox.StringIterator?,
            term: String?,
            rows: Int,
            cols: Int,
        ): ShellSession = throw UnsupportedOperationException("No shell")
        override fun lookupUser(username: String?): PlatformUser =
            throw UnsupportedOperationException("No user lookup")
        override fun lookupSFTPServer(): String = throw UnsupportedOperationException("No sftp")
        override fun readSystemSSHHostKey(): String = throw UnsupportedOperationException("No ssh")
        override fun tailscaleHostname(): String = ""
        override fun underNetworkExtension(): Boolean = false
        override fun underAppStore(): Boolean = false
        override fun includeAllNetworks(): Boolean = false
        override fun clearDNSCache() {}
        override fun readWIFIState(): WIFIState = WIFIState("", "")
        override fun localDNSTransport(): LocalDNSTransport? = localDns
        override fun startNeighborMonitor(listener: NeighborUpdateListener) {
            listener.updateNeighborTable(NeighborEntryArray(emptyList()))
        }
        override fun closeNeighborMonitor(listener: NeighborUpdateListener) {}
        override fun sendNotification(notification: LibboxNotification) {}
        override fun cancelNotification(identifier: String, typeID: Int) {}
        override fun registerMyInterface(name: String) {}
    }
}
