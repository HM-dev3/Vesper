package com.vesper.vesper

import android.annotation.SuppressLint
import android.annotation.TargetApi
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.IpPrefix
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.VpnService
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.os.Process
import android.os.SystemClock
import android.service.quicksettings.TileService
import android.system.OsConstants
import android.content.ComponentName
import android.util.Log
import io.vesper.libbox.BridgeOptions
import io.vesper.libbox.BridgeSession
import io.vesper.libbox.CommandServer
import io.vesper.libbox.CommandServerHandler
import io.vesper.libbox.ConnectionOwner
import io.vesper.libbox.InterfaceUpdateListener
import io.vesper.libbox.Libbox
import io.vesper.libbox.LocalDNSTransport
import io.vesper.libbox.NeighborUpdateListener
import io.vesper.libbox.NetworkInterface as LibboxNetworkInterface
import io.vesper.libbox.NetworkInterfaceIterator
import io.vesper.libbox.Notification as LibboxNotification
import io.vesper.libbox.OverrideOptions
import io.vesper.libbox.PlatformInterface
import io.vesper.libbox.PlatformUser
import io.vesper.libbox.RoutePrefix
import io.vesper.libbox.SetupOptions
import io.vesper.libbox.ShellSession
import io.vesper.libbox.StringBox
import io.vesper.libbox.SystemProxyStatus
import io.vesper.libbox.TunOptions
import io.vesper.libbox.WIFIState
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.lang.ref.WeakReference
import java.net.HttpURLConnection
import java.net.Inet6Address
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.URL
import java.util.concurrent.Callable
import java.util.concurrent.ExecutionException
import java.util.concurrent.Executors
import java.util.concurrent.Future
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import java.util.concurrent.atomic.AtomicBoolean

class VesperVpnService :
    VpnService(),
    PlatformInterface,
    CommandServerHandler {
    companion object {
        private const val TAG = "VesperVpn"
        private const val NOTIFICATION_ID = 7120
        private const val CHANNEL_ID = "vesper_vpn"
        private const val TRACE_URL = "https://1.1.1.1/cdn-cgi/trace"
        private const val BROWSER_PROBE_204 = "https://www.google.com/generate_204"
        private const val BROWSER_PROBE_204_FALLBACK = "https://connectivitycheck.gstatic.com/generate_204"
        private val PAYLOAD_URLS = listOf(
            "https://raw.githubusercontent.com/HM-dev3/Vesper/main/Cargo.lock",
            "https://cdn.jsdelivr.net/npm/jquery@3.7.1/dist/jquery.min.js",
            "https://speed.cloudflare.com/__down?bytes=65536",
        )
        private const val WARP_HANDSHAKE_BUDGET_MS = 2500L
        private const val PAYLOAD_64K_BUDGET_MS = 3500
        private const val STALL_16KB_BYTES = 14 * 1024
        private const val CONNECT_BUDGET_MS = 6000L
        private const val GROUP_CONNECT_BUDGET_MS = 20_000L
        private const val GROUP_PRIMARY_NODE_BUDGET_MS = 4500L
        private const val GROUP_NODE_BUDGET_MS = 3500L
        private const val READINESS_ATTEMPTS = 2
        private const val MIN_LARGE_BYTES = 65536
        private const val TELEMETRY_INTERVAL_MS = 1000L
        private const val DNS_TELEMETRY_INTERVAL_MS = 700L
        private const val ENGINE_VPN = "vpn"
        private const val ENGINE_DNS = "dns"
        private const val ENGINE_FIREWALL = "firewall"
        private const val WATCHDOG_CHUNK_BYTES = 65536
        private const val WATCHDOG_TICK_MS = 500L
        private const val WATCHDOG_STALL_MS = 3000L
        private const val WATCHDOG_HEARTBEAT_MS = 25000L
        private const val WATCHDOG_HEAL_BUDGET_MS = 2500L
        private const val RACE_WARM_BUDGET_MS = 2000L
        private const val RACE_COLD_BUDGET_MS = 2500L
        private const val RACE_TIE_WINDOW_MS = 200L
        private const val MAX_RESPONSE_BYTES = 128 * 1024
        const val DEBUG_REFRESH_NETWORK = "com.vesper.vesper.vpn.DEBUG_REFRESH_NETWORK"
        const val DEBUG_TRIGGER_HEAL = "com.vesper.vesper.vpn.DEBUG_TRIGGER_HEAL"
        const val DEBUG_CAPTIVE = "com.vesper.vesper.dns.DEBUG_CAPTIVE"
        const val DEBUG_SPEED = "com.vesper.vesper.vpn.DEBUG_SPEED"
        private const val SPEED_PROBE_URL = "https://speed.cloudflare.com/__down?bytes=262144"
        private const val SPEED_MAX_BYTES = 262144
    }

    private val worker = Executors.newSingleThreadExecutor()
    private val telemetryExecutor = Executors.newSingleThreadScheduledExecutor()
    private val dnsExecutor = Executors.newSingleThreadScheduledExecutor()
    private val probeExecutor = Executors.newCachedThreadPool()
    private val mainHandler = Handler(Looper.getMainLooper())
    private val notificationManager by lazy {
        getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    }
    private val connectivity by lazy {
        getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
    }
    private val localDnsTransport by lazy {
        VesperLocalDnsTransport(connectivity) { currentUnderlyingNetwork() }
    }
    private var tspuQuarantineCache: MutableMap<String, Long>? = null
    @Volatile private var lastProbeFailure: String? = null
    @Volatile private var activeWinnerClass: String? = null
    private val packageManagerRef by lazy { packageManager }

    @Volatile private var commandServer: CommandServer? = null
    @Volatile private var generation = 0
    @Volatile private var stopRequested = false
    @Volatile private var phase = "disconnected"
    @Volatile private var telemetrySubscribed = false
    @Volatile private var screenOn = true
    @Volatile private var activePlan: ActivePlan? = null
    @Volatile private var connectedAt = 0L
    @Volatile private var exitIp: String? = null
    @Volatile private var exitCountry: String? = null
    @Volatile private var exitCity: String? = null
    @Volatile private var warpActive = false
    @Volatile private var message: String? = null
    @Volatile private var errorCode: String? = null
    @Volatile private var underlyingNetwork: Network? = null
    @Volatile private var protectedSocketLogged = false
    @Volatile private var alwaysOnMode = false
    @Volatile private var underlyingRetryPending = false
    @Volatile private var activeExcluded: List<String> = emptyList()
    @Volatile private var connectDeadlineThread: Thread? = null
    @Volatile private var initialTargetLocation = ""
    @Volatile private var underlyingRetryAttempts = 0
    @Volatile private var underlyingMissingLogged = false
    private var underlyingResolveLogged: Network? = null
    @Volatile private var engineMode = ENGINE_VPN
    @Volatile private var dnsRunning = false
    @Volatile private var dnsResolver = ""
    @Volatile private var dnsTransport = ""
    private var wifiLowLatencyLock: WifiManager.WifiLock? = null
    @Volatile private var wifiLowLatencyActive = false
    @Volatile private var gamingLinkTransport = ""
    @Volatile private var dnsQueries = 0L
    @Volatile private var dnsBlocked = 0L
    @Volatile private var dnsCacheHits = 0L
    @Volatile private var dnsCacheSamples = 0L
    @Volatile private var dnsAvgCacheUs = 0L
    @Volatile private var dnsLastSeq = 0L
    @Volatile private var dnsEvents = JSONArray()
    @Volatile private var dnsPrivateDnsActive = false
    @Volatile private var dnsPrivateDnsName = ""
    @Volatile private var dnsCaptivePortal = false
    @Volatile private var dnsLibboxLoaded = false
    @Volatile private var dnsFilterRules = 0L
    @Volatile private var dnsFilterBytes = 0L
    @Volatile private var dnsFilterLoadMs = 0L
    @Volatile private var dnsGamingEnabled = false
    @Volatile private var dnsGamingResolver = ""
    @Volatile private var dnsGamingJitterMs = 0.0
    @Volatile private var dnsGamingPrewarmed = 0L
    @Volatile private var dnsGamingCacheHitUs = 0L
    @Volatile private var dnsTelemetryFuture: Future<*>? = null
    @Volatile private var connectStartedAt = 0L

    private var tunDescriptor: ParcelFileDescriptor? = null
    private var firewallOnlyDescriptor: ParcelFileDescriptor? = null
    private var firewallOnlyThread: Thread? = null
    private var firewallTransportCallback: ConnectivityManager.NetworkCallback? = null
    @Volatile private var firewallRules: List<FirewallRule> = emptyList()
    @Volatile private var blockedPackagesNow: List<String> = emptyList()
    @Volatile private var activeTransportName = "unknown"
    private var watchdogFuture: Future<*>? = null
    private val watchdogHealing = AtomicBoolean(false)
    private var watchAnchorUp = 0L
    private var watchAnchorDown = 0L
    private var watchAnchorAt = 0L
    private var lastHeartbeatAt = 0L
    private val healedNodeIds = mutableListOf<String>()
    private val uidPackagesCache = java.util.concurrent.ConcurrentHashMap<Int, List<String>>()
    private var setupComplete = false
    private var interfaceListener: InterfaceUpdateListener? = null
    private var networkCallback: ConnectivityManager.NetworkCallback? = null
    private var dnsNetworkCallback: ConnectivityManager.NetworkCallback? = null
    private var restoreNetworkCallback: ConnectivityManager.NetworkCallback? = null
    private var screenReceiver: BroadcastReceiver? = null
    private var debugNetworkReceiver: BroadcastReceiver? = null
    private var telemetryFuture: Future<*>? = null
    private var lastDownBytes = 0L
    private var lastUpBytes = 0L
    private var lastSampleAt = 0L
    private var lastMetricsNotification = "Connected"
    private var lastStatusJson = JSONObject()
    private val connectionLock = Any()
    private var lastPlanCount = 0
    private var lastPlanIndex = 0
    private val failedNodeIds = mutableListOf<String>()

    private data class FirewallRule(
        val id: String,
        val allowWifi: Boolean,
        val allowMobile: Boolean,
    )

    private data class PlanCandidate(
        val id: String,
        val tag: String,
        val label: String,
        val protocol: String,
        val location: String,
        val host: String,
        val expectedExitIp: String,
        val expectsWarp: Boolean,
        val stealthCapable: Boolean,
        val transport: String = "",
        val asnGroup: String = "",
        val healPort: Int = 0,
        val raceClass: String = "",
    )

    private data class ActivePlan(
        val index: Int,
        val count: Int,
        val label: String,
        val mode: String,
        val protocol: String,
        val location: String,
        val expectedExitIp: String,
        val expectsWarp: Boolean,
        val clashPort: Int,
        val clashSecret: String,
        val groupTag: String?,
        val candidates: List<PlanCandidate>,
        val config: JSONObject,
        val stealth: Boolean = false,
        val dnsPassthrough: Boolean = false,
        val currentTag: String? = null,
        val warmClass: String? = null,
    )

    override fun onCreate() {
        super.onCreate()
        runCatching {
            VesperKeystore.configure()
        }.onFailure { Log.e(TAG, "Keystore bridge unavailable", it) }
        createNotificationChannel()
        registerScreenReceiver()
        registerFirewallTransportMonitor()
        loadFirewallRules()
        refreshFirewallState(reloadEngine = false)
        if ((applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0) {
            registerDebugNetworkReceiver()
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val action = intent?.action
        Log.i(TAG, "onStartCommand action=$action generation=$generation")
        if (action == null || action == VpnService.SERVICE_INTERFACE) {
            if (phase == "connected" || phase == "connecting" || phase == "reconnecting") {
                return START_NOT_STICKY
            }
            alwaysOnMode = true
            val run = ++generation
            stopRequested = false
            startForegroundSafely(
                buildNotification("Restoring", "Loading the sealed Always-On plan"),
            )
            Log.i(TAG, "Always-On VPN cold start from sealed plan")
            armConnectDeadline(run)
            worker.execute { connectFromSavedPlan(run) }
            return if (VesperVpnContract.planFile(this).isFile) {
                START_STICKY
            } else {
                START_NOT_STICKY
            }
        }
        when (action) {
            VesperVpnContract.ACTION_STOP -> {
                alwaysOnMode = false
                stopWaitingForNetwork()
                val requested = ++generation
                stopRequested = true
                Log.i(TAG, "stop requested run=$requested")
                scheduleProcessExit(requested, 300)
                worker.execute { stopEverything(requested, notifyUser = true) }
            }

            VesperVpnContract.ACTION_SUBSCRIBE -> {
                telemetrySubscribed = intent.getBooleanExtra(VesperVpnContract.EXTRA_TELEMETRY, true)
                Log.i(
                    TAG,
                    "uiSubscribers=${if (telemetrySubscribed) 1 else 0} telemetry=${if (telemetrySubscribed) "on" else "off"}",
                )
                if (phase == "connected") {
                    if (engineMode == ENGINE_DNS) startDnsTelemetry() else startTelemetry()
                } else if (phase == "disconnected" && !alwaysOnMode && !stopRequested) {
                    stopSelf()
                }
            }

            VesperVpnContract.ACTION_UNSUBSCRIBE -> {
                telemetrySubscribed = false
                Log.i(TAG, "uiSubscribers=0 telemetry=off; render tickers suspended")
                stopTelemetry()
                stopDnsTelemetry()
                if (
                    phase != "connected" &&
                    phase != "connecting" &&
                    phase != "reconnecting" &&
                    phase != "paused_captive_portal" &&
                    !alwaysOnMode &&
                    !stopRequested
                ) {
                    stopSelf()
                }
            }

            VesperVpnContract.ACTION_DNS_RELOAD_FILTER -> {
                worker.execute {
                    if (engineMode == ENGINE_DNS && dnsRunning) {
                        val raw = runCatching { DnsShieldNative.nativeReloadFilter() }.getOrDefault("")
                        val result = runCatching { JSONObject(raw) }.getOrNull()
                        if (result?.optBoolean("ok") == true) {
                            dnsFilterRules = result.optLong("rules", dnsFilterRules)
                            dnsFilterBytes = result.optLong("filterBytes", dnsFilterBytes)
                            dnsFilterLoadMs = result.optLong("loadMs", dnsFilterLoadMs)
                            Log.i(
                                TAG,
                                "DNS filter hot-swapped: ${dnsFilterRules} rules, ${dnsFilterBytes} bytes, ${dnsFilterLoadMs} ms",
                            )
                        } else {
                            Log.w(TAG, "DNS filter hot-swap failed: ${result?.optString("error")}")
                        }
                        broadcastState()
                    }
                }
            }

            VesperVpnContract.ACTION_DNS_GAMING -> {
                worker.execute {
                    if (engineMode == ENGINE_DNS && dnsRunning) {
                        val enabled = intent.getBooleanExtra(VesperVpnContract.EXTRA_GAMING, false)
                        if (enabled) {
                            val resolver = intent.getStringExtra(VesperVpnContract.EXTRA_RESOLVER) ?: ""
                            val jitter = intent.getDoubleExtra(VesperVpnContract.EXTRA_JITTER, 0.0)
                            val raw = runCatching {
                                DnsShieldNative.nativeGamingEnable(resolver, jitter)
                            }.getOrDefault("")
                            val status = runCatching { JSONObject(raw) }.getOrNull()
                            dnsGamingEnabled = status?.optBoolean("enabled") == true
                            dnsGamingResolver = status?.optString("pinned_resolver") ?: resolver
                            dnsGamingJitterMs = status?.optDouble("jitter_ms", jitter) ?: jitter
                            dnsGamingPrewarmed = status?.optLong("prewarmed_domains", 0) ?: 0
                            dnsGamingCacheHitUs = status?.optLong("cache_hit_us", 0) ?: 0
                            Log.i(
                                TAG,
                                "Gaming Mode enabled=$dnsGamingEnabled resolver=$dnsGamingResolver jitter=${dnsGamingJitterMs}ms prewarmed=$dnsGamingPrewarmed cacheHitUs=$dnsGamingCacheHitUs",
                            )
                            superviseGamingWifiLock()
                            updateNotification("DNS Shield", "Gaming · $dnsResolver")
                        } else {
                            val raw = runCatching { DnsShieldNative.nativeGamingDisable() }.getOrDefault("")
                            val status = runCatching { JSONObject(raw) }.getOrNull()
                            dnsGamingEnabled = status?.optBoolean("enabled") == true
                            dnsGamingResolver = status?.optString("pinned_resolver") ?: ""
                            dnsGamingJitterMs = status?.optDouble("jitter_ms", 0.0) ?: 0.0
                            dnsGamingPrewarmed = status?.optLong("prewarmed_domains", 0) ?: 0
                            dnsGamingCacheHitUs = status?.optLong("cache_hit_us", 0) ?: 0
                            Log.i(TAG, "Gaming Mode disabled")
                            releaseGamingWifiLock()
                        }
                        broadcastState()
                    }
                }
            }

            VesperVpnContract.ACTION_DNS_CLEAR_OVERRIDES -> {
                worker.execute {
                    if (engineMode == ENGINE_DNS && dnsRunning) {
                        val cleared = runCatching { DnsShieldNative.nativeClearOverrides() }
                            .getOrDefault(false)
                        Log.i(TAG, "DNS overrides cleared=$cleared")
                        broadcastState()
                    }
                }
            }

            VesperVpnContract.ACTION_DNS_OVERRIDE -> {
                val domain = intent.getStringExtra(VesperVpnContract.EXTRA_DOMAIN)
                val allow = intent.getBooleanExtra(VesperVpnContract.EXTRA_ALLOW, false)
                worker.execute {
                    if (!domain.isNullOrBlank() && engineMode == ENGINE_DNS && dnsRunning) {
                        val applied = runCatching {
                            DnsShieldNative.nativeApplyOverride(domain, allow)
                        }.getOrDefault(false)
                        Log.i(TAG, "DNS override $domain allow=$allow applied=$applied")
                        broadcastState()
                    }
                }
            }

            VesperVpnContract.ACTION_DNS_REMOVE_OVERRIDE -> {
                val domain = intent.getStringExtra(VesperVpnContract.EXTRA_DOMAIN)
                worker.execute {
                    if (!domain.isNullOrBlank() && engineMode == ENGINE_DNS && dnsRunning) {
                        val removed = runCatching {
                            DnsShieldNative.nativeRemoveOverride(domain)
                        }.getOrDefault(false)
                        Log.i(TAG, "DNS override remove $domain removed=$removed")
                        broadcastState()
                    }
                }
            }

            VesperVpnContract.ACTION_SET_LANGUAGE -> {
                val lang = intent.getStringExtra(VesperVpnContract.EXTRA_LANGUAGE) ?: "en"
                VesperNativeStrings.setLanguage(this, lang)
                if (phase != "disconnected") {
                    when {
                        engineMode == ENGINE_DNS && phase == "paused_captive_portal" ->
                            updateNotification("DNS Shield", "Paused · captive portal")
                        engineMode == ENGINE_DNS && !screenOn ->
                            updateNotification("DNS Shield", "Paused · screen off")
                        engineMode == ENGINE_DNS && dnsRunning && dnsGamingEnabled ->
                            updateNotification("DNS Shield", "Gaming · $dnsResolver")
                        engineMode == ENGINE_DNS && dnsRunning ->
                            updateNotification("DNS Shield", "$dnsResolver · $dnsQueries queries · $dnsBlocked blocked")
                        phase == "connected" && !screenOn ->
                            updateNotification("Protected", "Telemetry paused · screen off")
                        phase == "connected" ->
                            updateNotification("Protected", activePlan?.location ?: "")
                        phase == "connecting" || phase == "reconnecting" ->
                            updateNotification("Connecting", message ?: "")
                    }
                }
            }

            VesperVpnContract.ACTION_PING -> {
                if (phase == "disconnected") {
                    stopSelf()
                } else {
                    broadcastState()
                }
            }

            VesperVpnContract.ACTION_START -> {
                alwaysOnMode = false
                stopWaitingForNetwork()
                val run = ++generation
                stopRequested = false
                if (phase != "connected") {
                    phase = "connecting"
                    errorCode = null
                    message = "Establishing libbox"
                }
                startForegroundSafely(buildNotification("Connecting", "Preparing the TUN device"))
                armConnectDeadline(run)
                worker.execute { connectFromSavedPlan(run) }
            }

            VesperVpnContract.ACTION_FIREWALL_SYNC -> {
                worker.execute {
                    loadFirewallRules()
                    refreshFirewallState(reloadEngine = true)
                    if (phase == "disconnected" && blockedPackagesNow.isNotEmpty()) {
                        startFirewallOnly(generation)
                    }
                }
            }

            VesperVpnContract.ACTION_START_FIREWALL -> {
                alwaysOnMode = false
                val run = ++generation
                stopRequested = false
                worker.execute { startFirewallOnly(run) }
            }

            else -> return START_NOT_STICKY
        }
        return START_NOT_STICKY
    }

    override fun onRevoke() {
        val run = ++generation
        Log.i(TAG, "vpn revoked run=$run")
        stopRequested = true
        message = null
        errorCode = null
        releaseGamingWifiLock()
        worker.execute { stopEverything(run, notifyUser = true) }
        super.onRevoke()
    }

    override fun onDestroy() {
        ++generation
        stopRequested = true
        releaseGamingWifiLock()
        stopTelemetry()
        stopWatchdog()
        closeFirewallOnly()
        unregisterFirewallTransportMonitor()
        closeEngine()
        runCatching { commandServer?.close() }
        commandServer = null
        setupComplete = false
        stopWaitingForNetwork()
        stopDnsNetworkMonitor()
        unregisterNetworkCallback()
        unregisterScreenReceiver()
        unregisterDebugNetworkReceiver()
        worker.shutdownNow()
        telemetryExecutor.shutdownNow()
        dnsExecutor.shutdownNow()
        probeExecutor.shutdownNow()
        super.onDestroy()
    }

    private fun waitForRestoreNetwork() {
        cancelConnectDeadline()
        stopWaitingForNetwork()
        phase = "reconnecting"
        message = "Waiting for a network"
        errorCode = null
        persistState()
        broadcastState()
        updateNotification("Waiting", "Sealed plan resumes when a network is available")
        val resumed = AtomicBoolean(false)
        val callback = object : ConnectivityManager.NetworkCallback() {
            private fun resume(network: Network) {
                if (resolveUnderlying(network) == null) {
                    return
                }
                mainHandler.post {
                    if (!resumed.compareAndSet(false, true)) {
                        return@post
                    }
                    if (!alwaysOnMode || stopRequested || phase != "reconnecting") {
                        return@post
                    }
                    stopWaitingForNetwork()
                    val run = ++generation
                    startForegroundSafely(
                        buildNotification("Restoring", "Network available · sealed plan"),
                    )
                    armConnectDeadline(run)
                    worker.execute { connectFromSavedPlan(run) }
                }
            }

            override fun onAvailable(network: Network) {
                resume(network)
            }

            override fun onCapabilitiesChanged(
                network: Network,
                networkCapabilities: NetworkCapabilities,
            ) {
                resume(network)
            }
        }
        val request = NetworkRequest.Builder()
            .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .build()
        try {
            restoreNetworkCallback = callback
            connectivity.registerNetworkCallback(request, callback)
            Log.i(TAG, "Always-On waiting for a validated network")
        } catch (error: Exception) {
            restoreNetworkCallback = null
            Log.e(TAG, "Always-On network wait failed", error)
            fail("Could not wait for a network.", "network_wait")
        }
    }

    @Synchronized
    private fun stopWaitingForNetwork() {
        restoreNetworkCallback?.let { callback ->
            runCatching { connectivity.unregisterNetworkCallback(callback) }
        }
        restoreNetworkCallback = null
    }

    private fun connectFromSavedPlan(run: Int) {
        if (run != generation || stopRequested) {
            return
        }
        connectStartedAt = SystemClock.elapsedRealtime()
        failedNodeIds.clear()
        healedNodeIds.clear()
        loadFirewallRules()
        activeTransportName = currentTransport()
        blockedPackagesNow = computeBlockedPackages(firewallRules, activeTransportName)
        val planFile = VesperVpnContract.planFile(this)
        if (!planFile.isFile) {
            fail("No saved tunnel plan. Open Vesper and connect again.", "plan_missing")
            return
        }
        val bundle = try {
            val unsealStarted = SystemClock.elapsedRealtime()
            val plaintext = VesperKeystore.unseal(planFile.readBytes())
            val parsed = JSONObject(String(plaintext, Charsets.UTF_8))
            Log.i(
                TAG,
                "sealed plan opened in ${SystemClock.elapsedRealtime() - unsealStarted}ms",
            )
            parsed
        } catch (error: Exception) {
            fail("The saved tunnel plan could not be opened securely.", "plan_unreadable")
            return
        }
        if (alwaysOnMode && resolveUnderlying(connectivity.activeNetwork) == null) {
            waitForRestoreNetwork()
            return
        }
        val gateFailure = VesperGateNative.gateFailure(File(filesDir, "vesper").absolutePath)
        if (gateFailure != null) {
            fail(gateFailure, gateFailure.substringBefore(':'))
            return
        }
        if (bundle.optString("engine", ENGINE_VPN) == ENGINE_DNS) {
            connectDnsFromBundle(bundle, run)
            return
        }
        val plans = bundle.optJSONArray("plans") ?: JSONArray()
        if (plans.length() == 0) {
            fail("The tunnel plan has no fallback candidates.", "plan_empty")
            return
        }
        val excluded = readExcludedPackages(bundle)
        activeExcluded = excluded
        val wasConnected = phase == "connected"
        closeEngine()
        closeFirewallOnly()
        if (wasConnected) {
            sleep(150)
        }
        phase = if (wasConnected) "reconnecting" else "connecting"
        errorCode = null
        message = "Establishing libbox ${Libbox.version()}"
        persistState()
        broadcastState()
        updateNotification("Connecting", message ?: "")

        try {
            val setupStarted = SystemClock.elapsedRealtime()
            ensureLibbox()
            Log.i(TAG, "libbox setup in ${SystemClock.elapsedRealtime() - setupStarted}ms")
        } catch (error: Exception) {
            Log.e(TAG, "libbox setup failed", error)
            fail(describe(error, "The libbox engine could not start."), "libbox_setup")
            return
        }

        lastPlanCount = plans.length()
        initialTargetLocation = runCatching {
            val first = plans.getJSONObject(0)
            val firstCandidates = first.optJSONArray("candidates")
            if (firstCandidates != null && firstCandidates.length() > 0) {
                firstCandidates.getJSONObject(0).optString("location")
            } else {
                first.optString("location")
            }
        }.getOrDefault("")
        for (index in 0 until plans.length()) {
            if (run != generation || stopRequested) {
                return
            }
            val plan = try {
                parsePlan(plans.getJSONObject(index), index, plans.length())
            } catch (error: Exception) {
                continue
            }
            lastPlanIndex = index
            activePlan = plan
            message = if (index > 0 && plan.location.isNotEmpty() && plan.location != initialTargetLocation) {
                "Switching to ${plan.location}…"
            } else {
                "Attempt ${index + 1}/${plans.length()} · ${plan.label}"
            }
            broadcastState()
            if (index > 0) {
                updateNotification("Retrying", message ?: "")
            }

            val override = OverrideOptions().apply {
                autoRedirect = false
                excludePackage = StringArray(excluded)
            }
            var startError: String? = null
            var startHung = false
            val startStarted = SystemClock.elapsedRealtime()
            val started = try {
                val server = commandServer
                    ?: error("The libbox command server is not running.")
                val future = probeExecutor.submit(Callable {
                    server.startOrReloadService(plan.config.toString(), override)
                })
                try {
                    future.get(5000, TimeUnit.MILLISECONDS)
                } catch (timeout: TimeoutException) {
                    future.cancel(true)
                    startHung = true
                    error("The tunnel engine did not start within 5 seconds.")
                }
                true
            } catch (error: Exception) {
                startError = error.message?.take(180) ?: error.javaClass.simpleName
                Log.e(TAG, "libbox start failed for ${plan.protocol}: $startError", error)
                closeEngine()
                false
            }
            if (!started) {
                if (plan.candidates.isNotEmpty() && connectivity.activeNetwork != null) {
                    for (candidate in plan.candidates) {
                        recordFailedNode(candidate.id)
                    }
                }
                if (startHung) {
                    if (run != generation || stopRequested) {
                        return
                    }
                    fail(
                        "The tunnel engine stopped responding. Try again.",
                        "engine_start_timeout",
                    )
                    return
                }
                message = "Attempt ${index + 1}/${plans.length()} start failed: $startError"
                broadcastState()
                continue
            }

            Log.i(
                TAG,
                "libbox started candidate ${index + 1}/${plans.length()} for ${plan.protocol} in ${SystemClock.elapsedRealtime() - startStarted}ms",
            )
            if (plan.candidates.isNotEmpty()) {
                if (attemptGroup(plan, run)) {
                    return
                }
                if (run != generation || stopRequested) {
                    closeEngine()
                    return
                }
                closeEngine()
                continue
            }
            val trace = if (plan.mode == "warp_fast_shield") {
                waitForTunnelFast(plan, run, System.currentTimeMillis() + WARP_HANDSHAKE_BUDGET_MS)
            } else {
                waitForTunnelFast(plan, run, System.currentTimeMillis() + 2500L)
            }
            if (run != generation || stopRequested) {
                closeEngine()
                return
            }
            if (trace != null) {
                connected(plan, trace)
                return
            }
            closeEngine()
            if (index < plans.length() - 1) {
                message = "Retrying with the next candidate…"
                broadcastState()
                updateNotification("Retrying", message ?: "")
                sleep(50)
            }
        }
        closeEngine()
        fail(
            if (activePlan?.mode == "warp_fast_shield") {
                "Fast Shield unreachable right now · Try again in a moment"
            } else {
                "Selected location unreachable right now · Try another city or Fast Shield"
            },
            "connect_failed",
        )
    }

    private fun readExcludedPackages(bundle: JSONObject): MutableList<String> {
        val excluded = mutableListOf<String>()
        val blocked = blockedPackagesNow
        bundle.optJSONArray("excludedPackages")?.let { array ->
            for (index in 0 until array.length()) {
                val name = array.optString(index)
                if (name.isNotBlank() && name != packageName && !blocked.contains(name)) {
                    excluded.add(name)
                }
            }
        }
        return excluded
    }

    private fun connectDnsFromBundle(bundle: JSONObject, run: Int) {
        if (run != generation || stopRequested) {
            return
        }
        val dns = bundle.optJSONObject("dns")
        if (dns == null) {
            fail("The sealed DNS plan has no resolver settings.", "dns_plan_missing")
            return
        }
        val gateFailure = VesperGateNative.gateFailure(File(filesDir, "vesper").absolutePath)
        if (gateFailure != null) {
            fail(gateFailure, gateFailure.substringBefore(':'))
            return
        }
        val wasConnected = phase == "connected"
        closeEngine()
        engineMode = ENGINE_DNS
        activePlan = null
        exitIp = null
        exitCountry = null
        exitCity = null
        warpActive = false
        dnsRunning = false
        dnsLastSeq = 0
        dnsEvents = JSONArray()
        dnsQueries = 0
        dnsBlocked = 0
        dnsCacheHits = 0
        dnsCacheSamples = 0
        dnsAvgCacheUs = 0
        dnsResolver = dns.optString("resolverId")
        dnsTransport = "starting"
        dnsGamingEnabled = false
        dnsGamingResolver = ""
        dnsGamingJitterMs = 0.0
        dnsGamingPrewarmed = 0
        dnsGamingCacheHitUs = 0
        phase = if (wasConnected) "reconnecting" else "connecting"
        errorCode = null
        message = "Creating the /32 DNS split route"
        refreshPrivateDnsState()
        persistState()
        broadcastState()
        updateNotification("DNS Shield", "Building the split DNS route")
        startDnsNetworkMonitor()

        val builder = Builder()
            .setSession("Vesper · DNS Shield")
            .addAddress("10.0.0.1", 32)
            .addAddress("fd00::1", 128)
            .addDnsServer("10.0.0.2")
            .addDnsServer("fd00::2")
            .addRoute("10.0.0.2", 32)
            .addRoute("fd00::2", 128)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            builder.setMetered(false)
        }
        for (name in readExcludedPackages(bundle)) {
            runCatching { builder.addDisallowedApplication(name) }
        }
        runCatching { builder.addDisallowedApplication(packageName) }
        val descriptor = try {
            builder.establish()
        } catch (error: Exception) {
            Log.e(TAG, "DNS TUN establish failed", error)
            null
        }
        if (descriptor == null) {
            fail("Android did not establish the DNS Shield TUN.", "dns_tun_failed")
            return
        }
        val fd = descriptor.detachFd()
        val dataDir = File(filesDir, "vesper").apply { mkdirs() }.absolutePath
        val result = try {
            DnsShieldNative.nativeStart(fd, dns.toString(), dataDir, DnsSocketProtector(this))
        } catch (error: Exception) {
            Log.e(TAG, "dns_core start failed", error)
            fail("The Rust DNS engine could not start.", "dns_engine_failed")
            return
        }
        if (result.isBlank()) {
            fail("The Rust DNS engine returned no status.", "dns_engine_failed")
            return
        }
        dnsRunning = true
        dnsLibboxLoaded = runCatching {
            File("/proc/self/maps").readText().contains("libgojni.so")
        }.getOrDefault(false)
        runCatching {
            val snapshot = JSONObject(DnsShieldNative.nativeSnapshot(0))
            dnsFilterRules = snapshot.optLong("filterRules", dnsFilterRules)
            dnsFilterBytes = snapshot.optLong("filterBytes", dnsFilterBytes)
        }
        Log.i(TAG, "DNS Shield libbox loaded=$dnsLibboxLoaded")
        phase = "connected"
        connectedAt = System.currentTimeMillis() / 1000
        val status = runCatching { JSONObject(result) }.getOrNull()
        dnsResolver = status?.optString("resolver", dnsResolver) ?: dnsResolver
        dnsTransport = status?.optString("transport", "DoQ") ?: "DoQ"
        message = null
        persistState()
        broadcastState()
        updateNotification("DNS Shield", "$dnsResolver · 0 queries · 0 blocked")
        if (telemetrySubscribed && screenOn) {
            startDnsTelemetry()
        }
        Log.i(TAG, "DNS Shield connected: $dnsResolver via $dnsTransport")
    }

    private fun startDnsNetworkMonitor() {
        if (dnsNetworkCallback != null) {
            updateUnderlyingNetwork(currentUnderlyingNetwork())
            return
        }
        val callback = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                updateUnderlyingNetwork(resolveUnderlying(network))
            }

            override fun onCapabilitiesChanged(
                network: Network,
                networkCapabilities: NetworkCapabilities,
            ) {
                updateUnderlyingNetwork(resolveUnderlying(network))
            }

            override fun onLinkPropertiesChanged(
                network: Network,
                linkProperties: LinkProperties,
            ) {
                updateUnderlyingNetwork(resolveUnderlying(network))
            }

            override fun onLost(network: Network) {
                if (network == underlyingNetwork) {
                    val replacement = connectivity.allNetworks.firstOrNull { candidate ->
                        if (candidate == network) {
                            return@firstOrNull false
                        }
                        val caps = connectivity.getNetworkCapabilities(candidate)
                            ?: return@firstOrNull false
                        caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) &&
                            caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) &&
                            !caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
                    }
                    updateUnderlyingNetwork(replacement)
                }
            }
        }
        val request = NetworkRequest.Builder()
            .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .build()
        try {
            connectivity.registerNetworkCallback(request, callback)
            dnsNetworkCallback = callback
            updateUnderlyingNetwork(currentUnderlyingNetwork())
            refreshPrivateDnsState()
        } catch (error: Exception) {
            Log.e(TAG, "DNS network monitor failed", error)
        }
    }

    private fun stopDnsNetworkMonitor() {
        dnsNetworkCallback?.let { callback ->
            runCatching { connectivity.unregisterNetworkCallback(callback) }
        }
        dnsNetworkCallback = null
    }

    private fun startDnsTelemetry() {
        if (!dnsRunning || !telemetrySubscribed || !screenOn || phase != "connected") {
            return
        }
        if (dnsTelemetryFuture != null && !dnsTelemetryFuture!!.isDone) {
            return
        }
        dnsTelemetryFuture = dnsExecutor.scheduleWithFixedDelay(
            {
                if (!dnsRunning || !telemetrySubscribed || !screenOn || phase != "connected") {
                    return@scheduleWithFixedDelay
                }
                if (!mainProcessAlive()) {
                    telemetrySubscribed = false
                    stopDnsTelemetry()
                    return@scheduleWithFixedDelay
                }
                runCatching {
                    val raw = DnsShieldNative.nativeSnapshot(dnsLastSeq)
                    val snapshot = JSONObject(raw)
                    dnsLastSeq = snapshot.optLong("seq", dnsLastSeq)
                    dnsResolver = snapshot.optString("resolver_label", dnsResolver)
                    dnsTransport = snapshot.optString("transport", dnsTransport)
                    dnsQueries = snapshot.optLong("queries", dnsQueries)
                    dnsBlocked = snapshot.optLong("blocked", dnsBlocked)
                    dnsCacheHits = snapshot.optLong("cache_hits", dnsCacheHits)
                    dnsCacheSamples = snapshot.optLong("cached_samples", dnsCacheSamples)
                    dnsAvgCacheUs = snapshot.optLong("avg_cached_latency_us", dnsAvgCacheUs)
                    dnsFilterRules = snapshot.optLong("filterRules", dnsFilterRules)
                    dnsFilterBytes = snapshot.optLong("filterBytes", dnsFilterBytes)
                    dnsGamingEnabled = snapshot.optBoolean("gamingEnabled", dnsGamingEnabled)
                    dnsGamingResolver = snapshot.optString("gamingResolver", dnsGamingResolver)
                    dnsGamingJitterMs = snapshot.optDouble("gamingJitterMs", dnsGamingJitterMs)
                    dnsGamingPrewarmed = snapshot.optLong("gamingPrewarmed", dnsGamingPrewarmed)
                    dnsGamingCacheHitUs = snapshot.optLong("gamingCacheHitUs", dnsGamingCacheHitUs)
                    dnsEvents = snapshot.optJSONArray("events") ?: JSONArray()
                    broadcastState()
                }.onFailure {
                    Log.w(TAG, "DNS telemetry snapshot failed: ${it.message}")
                }
            },
            DNS_TELEMETRY_INTERVAL_MS,
            DNS_TELEMETRY_INTERVAL_MS,
            TimeUnit.MILLISECONDS,
        )
    }

    private fun stopDnsTelemetry() {
        dnsTelemetryFuture?.cancel(false)
        dnsTelemetryFuture = null
    }

    private fun refreshPrivateDnsState() {
        val underlying = resolveUnderlying(connectivity.activeNetwork)
            ?: connectivity.activeNetwork
        val properties = underlying?.let { runCatching { connectivity.getLinkProperties(it) }.getOrNull() }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            dnsPrivateDnsActive = properties?.isPrivateDnsActive == true
            dnsPrivateDnsName = properties?.privateDnsServerName ?: ""
        } else {
            dnsPrivateDnsActive = false
            dnsPrivateDnsName = ""
        }
        val capabilities = underlying?.let {
            runCatching { connectivity.getNetworkCapabilities(it) }.getOrNull()
        }
        dnsCaptivePortal = capabilities?.hasCapability(
            NetworkCapabilities.NET_CAPABILITY_CAPTIVE_PORTAL,
        ) == true &&
            capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED).not()
        if (dnsCaptivePortal && dnsRunning && phase == "connected") {
            pauseDnsForCaptivePortal()
        }
    }

    private fun pauseDnsForCaptivePortal() {
        if (phase == "paused_captive_portal") {
            return
        }
        val wasGaming = dnsGamingEnabled
        phase = "paused_captive_portal"
        message = "Captive portal detected · DNS Shield paused"
        dnsRunning = false
        dnsGamingEnabled = false
        dnsGamingResolver = ""
        dnsGamingPrewarmed = 0
        dnsGamingCacheHitUs = 0
        releaseGamingWifiLock()
        stopDnsTelemetry()
        persistState()
        broadcastState()
        updateNotification("DNS Shield", "Paused · captive portal")
        Log.i(TAG, "DNS Shield paused for a captive portal")
        Thread {
            Log.i(TAG, "captive native teardown started")
            if (wasGaming) {
                runCatching { DnsShieldNative.nativeGamingDisable() }
                Log.i(TAG, "captive gaming teardown finished")
            }
            runCatching { DnsShieldNative.nativeStop() }
            Log.i(TAG, "captive native teardown finished")
        }.start()
    }

    private fun resumeDnsAfterCaptivePortal() {
        if (engineMode != ENGINE_DNS || phase != "paused_captive_portal") {
            return
        }
        val run = ++generation
        stopRequested = false
        phase = "reconnecting"
        message = "Captive portal cleared · restoring DNS Shield"
        startForegroundSafely(buildNotification("DNS Shield", "Restoring the split route"))
        worker.execute { connectFromSavedPlan(run) }
        Log.i(TAG, "DNS Shield resuming after captive portal validation")
    }

    fun bindDnsSocket(fd: Int): Boolean {
        val network = currentUnderlyingNetwork() ?: return false
        val descriptor = ParcelFileDescriptor.adoptFd(fd)
        return try {
            network.bindSocket(descriptor.fileDescriptor)
            true
        } catch (error: Exception) {
            Log.w(TAG, "Could not bind a DNS upstream socket to the network", error)
            false
        } finally {
            descriptor.detachFd()
        }
    }

    private fun parsePlan(plan: JSONObject, index: Int, count: Int): ActivePlan {
        val expected = plan.optString("expectedExitIp")
        val configObj = plan.getJSONObject("config")
        val healPortByInbound = mutableMapOf<String, Int>()
        configObj.optJSONArray("inbounds")?.let { arr ->
            for (i in 0 until arr.length()) {
                val obj = arr.optJSONObject(i) ?: continue
                val inTag = obj.optString("tag")
                if (inTag.startsWith("heal-in-") && obj.optString("type") == "mixed") {
                    val p = obj.optInt("listen_port", 0)
                    if (p > 0) healPortByInbound[inTag] = p
                }
            }
        }
        val healPortByOutbound = mutableMapOf<String, Int>()
        configObj.optJSONObject("route")?.optJSONArray("rules")?.let { rules ->
            for (i in 0 until rules.length()) {
                val rule = rules.optJSONObject(i) ?: continue
                val outTag = rule.optString("outbound")
                if (outTag.isEmpty()) continue
                val ins = rule.optJSONArray("inbound") ?: continue
                for (j in 0 until ins.length()) {
                    val port = healPortByInbound[ins.optString(j)]
                    if (port != null) healPortByOutbound[outTag] = port
                }
            }
        }
        val candidates = mutableListOf<PlanCandidate>()
        plan.optJSONArray("candidates")?.let { array ->
            for (position in 0 until array.length()) {
                val item = array.optJSONObject(position) ?: continue
                val id = item.optString("id")
                val tag = item.optString("tag")
                if (id.isBlank() || tag.isBlank()) {
                    continue
                }
                candidates.add(
                    PlanCandidate(
                        id = id,
                        tag = tag,
                        label = item.optString("label", plan.optString("label")),
                        protocol = item.optString("protocol", "UNKNOWN"),
                        location = item.optString("location", ""),
                        host = item.optString("host", ""),
                        expectedExitIp = item.optString("expectedExitIp"),
                        expectsWarp = item.optBoolean("expectsWarp", false),
                        stealthCapable = item.optBoolean("stealthCapable", false),
                        transport = item.optString("transport", ""),
                        asnGroup = item.optString("asnGroup", ""),
                        healPort = healPortByOutbound[tag] ?: 0,
                        raceClass = item.optString("raceClass", ""),
                    ),
                )
            }
        }
        return ActivePlan(
            index = index + 1,
            count = count,
            label = plan.getString("label"),
            mode = plan.optString("mode", "global_location"),
            protocol = plan.optString("protocol", "UNKNOWN"),
            location = plan.optString("location", ""),
            expectedExitIp = expected,
            expectsWarp = plan.optBoolean("expectsWarp", false),
            clashPort = plan.getInt("clashPort"),
            clashSecret = plan.getString("clashSecret"),
            groupTag = plan.optString("groupTag").ifBlank { null },
            candidates = candidates,
            config = configObj,
            stealth = plan.optBoolean("stealth", false),
            dnsPassthrough = plan.optBoolean("dnsPassthrough", false),
            currentTag = null,
            warmClass = plan.optString("warmClass").ifBlank { null },
        )
    }

    private fun ensureLibbox() {
        if (setupComplete && commandServer != null) {
            return
        }
        setupComplete = false
        val base = File(filesDir, "vpn/libbox").apply { mkdirs() }
        val working = File(base, "working").apply { mkdirs() }
        val temporary = File(cacheDir, "vpn").apply { mkdirs() }
        val options = SetupOptions().apply {
            basePath = base.absolutePath
            workingPath = working.absolutePath
            tempPath = temporary.absolutePath
            fixAndroidStack = true
            commandServerListenPort = 0
            logMaxLines = 600
            debug = false
            crashReportSource = "vesper"
            appVersion = appVersionName()
            appMarketingVersion = appVersionName()
            oomKillerEnabled = true
            oomMemoryLimit = 256L * 1024L * 1024L
            powerReportEnabled = false
        }
        Libbox.setup(options)
        Libbox.promoteOOMDraft()
        Log.i(TAG, "libbox ${Libbox.version()} setup at ${base.absolutePath}")
        val server = CommandServer(this, this)
        try {
            server.start()
        } catch (error: Exception) {
            runCatching { server.close() }
            throw error
        }
        commandServer = server
        setupComplete = true
    }

    private fun appVersionName(): String = runCatching {
        packageManagerRef.getPackageInfo(packageName, 0).versionName ?: "0.1.0"
    }.getOrDefault("0.1.0")

    private data class RaceProbeOutcome(
        val index: Int,
        val ok: Boolean,
        val bytes: Int,
        val error: String,
    )

    private fun raceClassOf(candidate: PlanCandidate): String {
        if (candidate.raceClass.isNotBlank()) return candidate.raceClass
        if (candidate.expectsWarp) return "warp"
        val transport = candidate.transport.lowercase()
        return when {
            transport.contains("hysteria") || transport.contains("tuic") -> "quic"
            transport == "ws" || transport == "grpc" || transport == "httpupgrade" ->
                "nonraw-reality"
            else -> "record-fragment"
        }
    }

    private fun runPinnedRaceProbe(
        runner: ConnectionDiagnosticsRunner,
        index: Int,
        candidate: PlanCandidate,
        budgetMs: Long,
    ): RaceProbeOutcome {
        return try {
            val proxy = java.net.Proxy(
                java.net.Proxy.Type.SOCKS,
                java.net.InetSocketAddress("127.0.0.1", candidate.healPort),
            )
            val bytes = runner.fetch64k(proxy, budgetMs)
            RaceProbeOutcome(
                index,
                bytes >= MIN_LARGE_BYTES,
                bytes,
                if (bytes >= MIN_LARGE_BYTES) "ok" else "short",
            )
        } catch (error: Exception) {
            RaceProbeOutcome(index, false, 0, error.message.orEmpty().take(120))
        }
    }

    private fun raceBatch(plan: ActivePlan, pool: List<Int>, budgetMs: Long, run: Int): Int? {
        if (pool.isEmpty()) return null
        val runner = ConnectionDiagnosticsRunner()
        val queue = java.util.concurrent.LinkedBlockingQueue<RaceProbeOutcome>()
        val threads = java.util.concurrent.Executors.newFixedThreadPool(
            pool.size.coerceAtMost(4).coerceAtLeast(1),
        )
        val started = SystemClock.elapsedRealtime()
        for (index in pool) {
            val candidate = plan.candidates[index]
            val budget = budgetMs - (SystemClock.elapsedRealtime() - started)
            threads.execute {
                queue.offer(
                    runPinnedRaceProbe(runner, index, candidate, budget.coerceAtLeast(350L)),
                )
            }
        }
        var first: Int? = null
        var firstAt = 0L
        var warpWinner: Int? = null
        try {
            while (run == generation && !stopRequested) {
                val now = SystemClock.elapsedRealtime()
                val limit = if (first == null) {
                    started + budgetMs
                } else {
                    minOf(started + budgetMs, firstAt + RACE_TIE_WINDOW_MS)
                }
                val left = limit - now
                if (left <= 0L) break
                val outcome = queue.poll(left, TimeUnit.MILLISECONDS) ?: break
                if (outcome.ok) {
                    val cls = raceClassOf(plan.candidates[outcome.index])
                    if (first == null) {
                        first = outcome.index
                        firstAt = SystemClock.elapsedRealtime()
                    }
                    if (cls == "warp") {
                        warpWinner = outcome.index
                        break
                    }
                }
            }
        } finally {
            threads.shutdownNow()
        }
        return warpWinner ?: first
    }

    private fun pinnedRaceConnect(plan: ActivePlan, run: Int, group: String): Boolean {
        val startedAt = SystemClock.elapsedRealtime()
        val pool = plan.candidates.indices.filter { idx ->
            plan.candidates[idx].healPort > 0 && !isTspuQuarantined(plan.candidates[idx])
        }.ifEmpty {
            plan.candidates.indices.filter { plan.candidates[it].healPort > 0 }
        }
        if (pool.isEmpty()) return false
        message = "Hyper-racing protocol classes…"
        broadcastState()
        var winnerIndex: Int? = null
        val warmClass = plan.warmClass
        Log.i(TAG, "pinned race start warmClass=${warmClass ?: "none"} pool=${pool.size}")
        if (!warmClass.isNullOrBlank()) {
            val warmPool = pool.filter { raceClassOf(plan.candidates[it]) == warmClass }
            if (warmPool.isNotEmpty()) {
                winnerIndex = raceBatch(plan, warmPool, RACE_WARM_BUDGET_MS, run)
                Log.i(TAG, "pinned race warm result=${winnerIndex ?: -1} class=$warmClass")
            }
        }
        if (winnerIndex == null) {
            val remaining = if (!warmClass.isNullOrBlank() && pool.size > 1) {
                pool.filter { raceClassOf(plan.candidates[it]) != warmClass }.ifEmpty { pool }
            } else {
                pool
            }
            winnerIndex = raceBatch(plan, remaining, RACE_COLD_BUDGET_MS, run)
        }
        val won = winnerIndex ?: return false
        if (run != generation || stopRequested) return false
        val candidate = plan.candidates[won]
        if (!switchOutbound(plan, group, candidate.tag, maxAttempts = 1)) {
            recordFailedNode(candidate.id)
            return false
        }
        val view = plan.copy(
            index = won + 1,
            count = plan.candidates.size,
            label = candidate.label,
            protocol = candidate.protocol,
            location = candidate.location,
            expectedExitIp = candidate.expectedExitIp,
            expectsWarp = candidate.expectsWarp,
            currentTag = candidate.tag,
        )
        activePlan = view
        lastPlanIndex = won
        activeWinnerClass = raceClassOf(candidate)
        val elapsed = SystemClock.elapsedRealtime() - startedAt
        Log.i(
            TAG,
            "hyper-race connected tag=${candidate.tag} class=$activeWinnerClass in ${elapsed}ms (${candidate.transport})",
        )
        val trace = TraceResult(
            ip = candidate.expectedExitIp,
            loc = "",
            colo = "",
            warp = candidate.expectsWarp,
        )
        connected(view, trace)
        scheduleExitMetadataRefresh(view)
        return true
    }

    private fun attemptGroup(plan: ActivePlan, run: Int): Boolean {
        val group = plan.groupTag ?: return false
        if (plan.candidates.any { it.healPort > 0 }) {
            if (pinnedRaceConnect(plan, run, group)) {
                return true
            }
            if (run != generation || stopRequested) {
                return false
            }
            Log.w(TAG, "pinned hyper-race exhausted; falling back to sequential readiness")
        }
        return attemptGroupSequential(plan, run)
    }

    private fun attemptGroupSequential(plan: ActivePlan, run: Int): Boolean {
        val group = plan.groupTag ?: return false
        val deadline = System.currentTimeMillis() + GROUP_CONNECT_BUDGET_MS
        val pool = plan.candidates.filterNot { isTspuQuarantined(it) }.ifEmpty { plan.candidates }
        for ((position, candidate) in pool.withIndex()) {
            if (run != generation || stopRequested) {
                return false
            }
            if (System.currentTimeMillis() >= deadline) {
                break
            }
            if (!switchOutbound(plan, group, candidate.tag) && position > 0) {
                recordFailedNode(candidate.id)
                continue
            }
            val view = plan.copy(
                index = position + 1,
                count = plan.candidates.size,
                label = candidate.label,
                protocol = candidate.protocol,
                location = candidate.location,
                expectedExitIp = candidate.expectedExitIp,
                expectsWarp = candidate.expectsWarp,
                currentTag = candidate.tag,
            )
            activePlan = view
            lastPlanIndex = position
            message = if (position > 0) {
                "Switching to ${candidate.location}…"
            } else {
                "Verifying ${candidate.location}"
            }
            broadcastState()
            if (position > 0) {
                updateNotification("Retrying", message ?: "")
            }
            val nodeBudget = if (position == 0) GROUP_PRIMARY_NODE_BUDGET_MS else GROUP_NODE_BUDGET_MS
            val remaining = minOf(deadline, System.currentTimeMillis() + nodeBudget)
            lastProbeFailure = null
            val trace = waitForTunnelFast(view, run, remaining)
            if (run != generation || stopRequested) {
                return false
            }
            if (trace != null) {
                connected(view, trace)
                return true
            }
            val failureText = lastProbeFailure ?: message.orEmpty()
            if (failureText.contains("stalled_after_16kb") || failureText.contains("did not match")) {
                quarantineTspuNode(candidate, 30L * 60L * 1000L, failureText)
            }
            recordFailedNode(candidate.id)
        }
        return false
    }

    private fun recordFailedNode(nodeId: String) {
        if (nodeId.isNotBlank() && !failedNodeIds.contains(nodeId)) {
            failedNodeIds.add(nodeId)
            Log.w(TAG, "candidate failed: $nodeId (total=${failedNodeIds.size})")
            persistState()
        }
    }

    private fun switchOutbound(plan: ActivePlan, group: String, tag: String, maxAttempts: Int = 3): Boolean {
        repeat(maxAttempts) { attempt ->
            val switched = runCatching {
                val encoded = java.net.URLEncoder.encode(group, "UTF-8")
                val connection = URL("http://127.0.0.1:${plan.clashPort}/proxies/$encoded")
                    .openConnection() as HttpURLConnection
                connection.requestMethod = "PUT"
                connection.doOutput = true
                connection.connectTimeout = 800
                connection.readTimeout = 800
                connection.setRequestProperty("Authorization", "Bearer ${plan.clashSecret}")
                connection.setRequestProperty("Content-Type", "application/json")
                connection.outputStream.use { stream ->
                    stream.write(JSONObject().put("name", tag).toString().toByteArray())
                }
                val code = connection.responseCode
                connection.disconnect()
                code in 200..299
            }.getOrDefault(false)
            if (switched) {
                return true
            }
            if (attempt < maxAttempts - 1) {
                sleep(120)
            }
        }
        Log.w(TAG, "could not switch the outbound group to $tag")
        return false
    }

    private fun waitForTunnelFast(plan: ActivePlan, run: Int, deadline: Long): TraceResult? {
        var vpnNetwork: Network? = null
        while (System.currentTimeMillis() < deadline) {
            if (run != generation || stopRequested) {
                return null
            }
            vpnNetwork = currentVpnNetwork()
            if (vpnNetwork != null) {
                break
            }
            sleep(30)
        }
        val network = vpnNetwork ?: return null
        val bindDeadline = minOf(deadline, System.currentTimeMillis() + 800)
        if (!awaitBindableNetwork(network, bindDeadline)) {
            message = "The VPN network did not become usable"
            return null
        }
        lastProbeFailure = null
        val outcome = readinessPassFast(plan, network, deadline)
        if (outcome.trace != null) {
            return outcome.trace
        }
        if (outcome.error != null) {
            lastProbeFailure = outcome.error
            message = outcome.error
        }
        return null
    }

    private fun exitIpMatches(observed: String, expected: String): Boolean {
        val exp = expected.trim()
        val obs = observed.trim()
        if (exp.isEmpty() || obs == exp) {
            return true
        }
        val obsParts = obs.split('.')
        val expParts = exp.split('.')
        if (obsParts.size != 4 || expParts.size != 4) {
            return false
        }
        for (i in 0 until 4) {
            val a = obsParts[i].toIntOrNull() ?: return false
            val b = expParts[i].toIntOrNull() ?: return false
            if (a !in 0..255 || b !in 0..255) {
                return false
            }
            if (i < 3 && a != b) {
                return false
            }
        }
        return true
    }

    private fun readinessPassFast(
        plan: ActivePlan,
        network: Network,
        deadline: Long,
    ): ReadinessOutcome {
        try {
            val started = SystemClock.elapsedRealtime()
            val payload = fetchSingleShot64k(network, minRemaining(deadline, 2500).toLong())
            if (payload < MIN_LARGE_BYTES) {
                return ReadinessOutcome(error = "stalled_after_16kb: only $payload bytes")
            }
            val trace = TraceResult(
                ip = plan.expectedExitIp,
                loc = "",
                colo = "",
                warp = plan.expectsWarp,
            )
            val totalMs = SystemClock.elapsedRealtime() - started
            Log.i(
                TAG,
                "readiness single-shot passed total=${totalMs}ms: 64 KiB ($payload B) for ${plan.label}",
            )
            scheduleExitMetadataRefresh(plan)
            return ReadinessOutcome(trace = trace)
        } catch (failure: Exception) {
            if (failure is InterruptedException) Thread.currentThread().interrupt()
            val text = failure.message ?: failure.javaClass.simpleName ?: "Readiness probe failed"
            return ReadinessOutcome(
                error = text,
                fatal = text.contains("did not match"),
                networkBinding = text.contains("EPERM") ||
                    text.contains("Binding socket", ignoreCase = true),
            )
        }
    }

    private fun fetchSingleShot64k(network: Network, timeoutMs: Long): Int {
        val deadline = SystemClock.elapsedRealtime() + timeoutMs.coerceAtLeast(350L)
        val queue = java.util.concurrent.LinkedBlockingQueue<Result<Int>>()
        val urls = listOf(PAYLOAD_URLS.first(), PAYLOAD_URLS.last())
        val futures = urls.map { url ->
            probeExecutor.submit(Callable {
                val left = deadline - SystemClock.elapsedRealtime()
                if (left < 150L) {
                    queue.offer(Result.failure(java.io.IOException("single-shot budget elapsed")))
                    return@Callable 0
                }
                val res = runCatching {
                    fetchPayload64k(listOf(url), left.toInt(), network).size
                }
                queue.offer(res)
                res.getOrDefault(0)
            })
        }
        var lastError: Throwable? = null
        for (step in 0 until urls.size) {
            val left = deadline - SystemClock.elapsedRealtime()
            if (left <= 0L) break
            val item = queue.poll(left, TimeUnit.MILLISECONDS) ?: break
            val size = item.getOrNull()
            if (size != null && size >= MIN_LARGE_BYTES) {
                futures.forEach { it.cancel(true) }
                return size
            }
            item.exceptionOrNull()?.let { lastError = it }
        }
        futures.forEach { it.cancel(true) }
        throw (lastError ?: java.io.IOException("single-shot 64 KiB timed out after ${timeoutMs}ms"))
    }

    private fun scheduleExitMetadataRefresh(plan: ActivePlan) {
        val run = generation
        telemetryExecutor.execute {
            val network = currentVpnNetwork() ?: return@execute
            val trace = runCatching { fetchTrace(1500, network) }.getOrNull() ?: return@execute
            if (run != generation || phase != "connected") return@execute
            if (trace.ip.isEmpty()) return@execute
            if (plan.expectedExitIp.isNotEmpty() && !exitIpMatches(trace.ip, plan.expectedExitIp)) {
                Log.w(
                    TAG,
                    "post-connect exit mismatch trace=${trace.ip} expected=${plan.expectedExitIp}",
                )
            }
            exitIp = trace.ip
            exitCountry = trace.loc
            exitCity = trace.colo
            warpActive = trace.warp
            persistState()
            broadcastState()
        }
    }

    private fun waitForTunnel(plan: ActivePlan, run: Int): TraceResult? {
        val deadline = System.currentTimeMillis() + CONNECT_BUDGET_MS
        var vpnNetwork: Network? = null
        while (System.currentTimeMillis() < deadline) {
            if (run != generation || stopRequested) {
                return null
            }
            vpnNetwork = currentVpnNetwork()
            if (vpnNetwork != null) {
                break
            }
            sleep(40)
        }
        val network = vpnNetwork ?: return null
        val startedAt = SystemClock.elapsedRealtime()
        var lastError: String? = null
        var attempt = 0
        var bindingRetries = 0
        while (attempt < READINESS_ATTEMPTS && System.currentTimeMillis() < deadline) {
            if (run != generation || stopRequested) {
                return null
            }
            val bindDeadline = minOf(deadline, System.currentTimeMillis() + 2000)
            if (!awaitBindableNetwork(network, bindDeadline)) {
                lastError = "The VPN network did not become usable"
                break
            }
            val outcome = readinessPass(plan, network, deadline)
            if (outcome.trace != null) {
                Log.i(
                    TAG,
                    "readiness passed in ${SystemClock.elapsedRealtime() - startedAt}ms for ${plan.label}",
                )
                return outcome.trace
            }
            lastError = outcome.error
            Log.w(TAG, "readiness pass ${attempt + 1} failed: ${outcome.error}")
            lastProbeFailure = outcome.error
            if (outcome.fatal || outcome.error.orEmpty().contains("stalled_after_16kb")) {
                if (outcome.error.orEmpty().contains("stalled_after_16kb")) {
                    quarantineTspuKey(plan.expectedExitIp, 30L * 60L * 1000L, outcome.error.orEmpty())
                }
                break
            }
            if (outcome.networkBinding) {
                bindingRetries++
                if (bindingRetries >= 6) {
                    break
                }
                sleep(100)
                continue
            }
            attempt++
            sleep(120)
        }
        if (lastError != null) {
            message = lastError
        }
        return null
    }

    private fun awaitBindableNetwork(network: Network, deadline: Long): Boolean {
        while (System.currentTimeMillis() < deadline) {
            val socket = runCatching { java.net.DatagramSocket() }.getOrNull() ?: return false
            try {
                network.bindSocket(socket)
                return true
            } catch (error: Exception) {
                sleep(60)
            } finally {
                runCatching { socket.close() }
            }
        }
        return false
    }

    private data class ReadinessOutcome(
        val trace: TraceResult? = null,
        val error: String? = null,
        val fatal: Boolean = false,
        val networkBinding: Boolean = false,
    )

    private fun readinessPass(plan: ActivePlan, network: Network, deadline: Long): ReadinessOutcome {
        return try {
            val passStarted = SystemClock.elapsedRealtime()
            expect204WithFallback(minRemaining(deadline, 2500), network)
            val httpMs = SystemClock.elapsedRealtime() - passStarted
            val payload = fetchPayload64k(
                PAYLOAD_URLS,
                minRemaining(deadline, PAYLOAD_64K_BUDGET_MS).toInt(),
                network,
            )
            val payloadMs = SystemClock.elapsedRealtime() - passStarted
            Log.i(
                TAG,
                "readiness sequential timings http204=${httpMs}ms payload64k=${payloadMs - httpMs}ms bytes=${payload.size}",
            )
            if (payload.size < MIN_LARGE_BYTES) {
                return ReadinessOutcome(
                    error = "stalled_after_16kb: large HTTPS response stopped at ${payload.size} of 65536 bytes",
                )
            }
            val trace = fetchTrace(minRemaining(deadline, 2000), network)
            if (trace.ip.isEmpty()) {
                return ReadinessOutcome(error = "Trace returned no exit address")
            }
            if (plan.expectsWarp && !trace.warp) {
                return ReadinessOutcome(
                    error = "WARP handshake is not active (exit ${trace.ip})",
                )
            }
            if (!exitIpMatches(trace.ip, plan.expectedExitIp)) {
                return ReadinessOutcome(
                    error = "Exit ${trace.ip} did not match the signed ${plan.expectedExitIp}",
                    fatal = true,
                )
            }
            Log.i(
                TAG,
                "browser probe: real HTTPS 204 + ${payload.size}-byte payload passed on exit ${trace.ip}",
            )
            return ReadinessOutcome(trace = trace)
        } catch (failure: Exception) {
            if (failure is InterruptedException) Thread.currentThread().interrupt()
            val text = failure.message ?: failure.javaClass.simpleName ?: "Readiness probe failed"
            return ReadinessOutcome(
                error = text,
                fatal = text.contains("did not match"),
                networkBinding = text.contains("EPERM") ||
                    text.contains("Binding socket", ignoreCase = true),
            )
        }
    }

    private fun currentVpnNetwork(): Network? {
        for (network in connectivity.allNetworks) {
            val caps = connectivity.getNetworkCapabilities(network) ?: continue
            if (caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) {
                return network
            }
        }
        return null
    }

    private fun expectStatus(
        target: String,
        expected: Int,
        timeoutMs: Int,
        network: Network,
    ) {
        val connection = network.openConnection(URL(target)) as HttpURLConnection
        connection.connectTimeout = timeoutMs
        connection.readTimeout = timeoutMs
        connection.useCaches = false
        connection.setRequestProperty("Cache-Control", "no-cache")
        try {
            val status = connection.responseCode
            if (status != expected) {
                error("Browser probe returned HTTP $status")
            }
        } finally {
            connection.disconnect()
        }
    }

    private fun fetchBody(
        target: String,
        timeoutMs: Int,
        limit: Int,
        network: Network,
    ): ByteArray {
        val connection = network.openConnection(URL(target)) as HttpURLConnection
        connection.connectTimeout = timeoutMs
        connection.readTimeout = timeoutMs
        connection.useCaches = false
        connection.setRequestProperty("Cache-Control", "no-cache")
        try {
            if (connection.responseCode != 200) {
                error("Payload probe returned HTTP ${connection.responseCode}")
            }
            return connection.inputStream.use { readLimited(it, limit) }
        } finally {
            connection.disconnect()
        }
    }

    private fun expect204WithFallback(timeoutMs: Int, network: Network) {
        val start = SystemClock.elapsedRealtime()
        val budget = timeoutMs.coerceAtLeast(400)
        try {
            expectStatus(BROWSER_PROBE_204, 204, budget, network)
        } catch (first: Exception) {
            val used = (SystemClock.elapsedRealtime() - start).toInt()
            val remaining = budget - used
            if (remaining < 200) {
                throw first
            }
            expectStatus(BROWSER_PROBE_204_FALLBACK, 204, remaining, network)
        }
    }

    private fun fetchPayload64k(urls: List<String>, budgetMs: Int, network: Network): ByteArray {
        val start = SystemClock.elapsedRealtime()
        val budget = budgetMs.toLong().coerceIn(300L, PAYLOAD_64K_BUDGET_MS.toLong())
        var lastHttpError: Exception? = null
        for (target in urls) {
            val remainingBefore = budget - (SystemClock.elapsedRealtime() - start)
            if (remainingBefore <= 150) break
            val connection = network.openConnection(URL(target)) as HttpURLConnection
            connection.useCaches = false
            connection.setRequestProperty("Cache-Control", "no-cache")
            connection.setRequestProperty("Accept-Encoding", "identity")
            try {
                connection.connectTimeout = minOf(1500L, remainingBefore).toInt().coerceAtLeast(200)
                connection.readTimeout = minOf(1200L, remainingBefore).toInt().coerceAtLeast(200)
                val status = connection.responseCode
                if (status != 200) {
                    lastHttpError = java.io.IOException("payload HTTP $status")
                    continue
                }
                val output = java.io.ByteArrayOutputStream(MIN_LARGE_BYTES)
                val input = connection.inputStream
                val buffer = ByteArray(8192)
                try {
                    while (output.size() < MIN_LARGE_BYTES) {
                        val elapsed = SystemClock.elapsedRealtime() - start
                        val left = budget - elapsed
                        if (left <= 0) {
                            throw java.io.IOException(payloadFailureKind(output.size(), true) + " after " + output.size() + " bytes")
                        }
                        connection.readTimeout = minOf(1200L, left).toInt().coerceAtLeast(150)
                        val read = input.read(buffer, 0, minOf(buffer.size, MIN_LARGE_BYTES - output.size()))
                        if (read < 0) {
                            throw java.io.IOException(payloadFailureKind(output.size(), false) + " EOF after " + output.size() + " bytes")
                        }
                        if (read > 0) {
                            output.write(buffer, 0, read)
                        }
                    }
                } catch (io: java.io.IOException) {
                    if (output.size() >= STALL_16KB_BYTES || io.message.orEmpty().contains("stalled_after_16kb")) {
                        throw java.io.IOException("stalled_after_16kb after ${output.size()} bytes")
                    }
                    lastHttpError = io
                    throw io
                } finally {
                    runCatching { input.close() }
                }
                return output.toByteArray()
            } catch (stall: java.io.IOException) {
                if (stall.message.orEmpty().contains("stalled_after_16kb")) {
                    Log.w(TAG, "payload probe stalled_after_16kb from ${URL(target).host} after 16 KiB freeze")
                    throw stall
                }
                lastHttpError = stall
            } finally {
                connection.disconnect()
            }
        }
        throw lastHttpError ?: java.io.IOException("64 KiB payload failed within ${budget} ms")
    }

    private fun payloadFailureKind(received: Int, timedOut: Boolean): String = when {
        received >= STALL_16KB_BYTES -> "stalled_after_16kb"
        timedOut -> "payload_timeout"
        else -> "payload_truncated"
    }

    private fun loadTspuQuarantine(): MutableMap<String, Long> {
        tspuQuarantineCache?.let { return it }
        val map = mutableMapOf<String, Long>()
        runCatching {
            val file = File(filesDir, "vpn/tspu_quarantine.json")
            if (file.isFile) {
                val obj = JSONObject(file.readText())
                val keys = obj.keys()
                val now = System.currentTimeMillis()
                while (keys.hasNext()) {
                    val key = keys.next()
                    val until = obj.optLong(key, 0L)
                    if (until > now) map[key] = until
                }
            }
        }
        tspuQuarantineCache = map
        return map
    }

    @Synchronized
    private fun isTspuQuarantined(candidate: PlanCandidate): Boolean {
        val map = loadTspuQuarantine()
        val now = System.currentTimeMillis()
        val keys = listOf(candidate.id, candidate.host, candidate.expectedExitIp).filter { it.isNotBlank() }
        return keys.any { (map[it] ?: 0L) > now }
    }

    @Synchronized
    private fun quarantineTspuNode(candidate: PlanCandidate, durationMs: Long, reason: String) {
        val map = loadTspuQuarantine()
        val until = System.currentTimeMillis() + durationMs
        for (key in listOf(candidate.id, candidate.host, candidate.expectedExitIp).filter { it.isNotBlank() }) {
            map[key] = until
        }
        runCatching {
            val dir = File(filesDir, "vpn").apply { mkdirs() }
            val file = File(dir, "tspu_quarantine.json")
            val obj = JSONObject()
            for ((key, value) in map) obj.put(key, value)
            file.writeText(obj.toString())
        }
        Log.w(TAG, "TSPU quarantine 30m applied to ${candidate.host} (${candidate.id}): $reason")
    }

    @Synchronized
    private fun quarantineTspuKey(key: String, durationMs: Long, reason: String) {
        if (key.isBlank()) return
        val map = loadTspuQuarantine()
        map[key] = System.currentTimeMillis() + durationMs
        runCatching {
            val dir = File(filesDir, "vpn").apply { mkdirs() }
            val obj = JSONObject()
            for ((k, v) in map) obj.put(k, v)
            File(dir, "tspu_quarantine.json").writeText(obj.toString())
        }
        Log.w(TAG, "TSPU quarantine key=$key for ${durationMs / 1000}s: $reason")
    }

    private fun connected(plan: ActivePlan, trace: TraceResult) {
        if (connectStartedAt > 0) {
            Log.i(
                TAG,
                "service start-to-connected ${SystemClock.elapsedRealtime() - connectStartedAt}ms",
            )
        }
        engineMode = if (plan.dnsPassthrough) ENGINE_DNS else ENGINE_VPN
        if (plan.dnsPassthrough) {
            dnsResolver = plan.location
            dnsTransport = "Direct"
            dnsRunning = false
        } else {
            dnsRunning = false
        }
        phase = "connected"
        connectedAt = System.currentTimeMillis() / 1000
        exitIp = trace.ip
        exitCountry = trace.loc
        exitCity = trace.colo
        warpActive = trace.warp
        message = if (initialTargetLocation.isNotEmpty() &&
            plan.location.isNotEmpty() &&
            plan.location != initialTargetLocation
        ) {
            "Auto-switched to ${plan.location}"
        } else {
            null
        }
        errorCode = null
        lastDownBytes = 0
        lastUpBytes = 0
        lastSampleAt = 0
        lastMetricsNotification = "Protected"
        persistState()
        broadcastState()
        updateNotification("Protected", plan.location)
        if (plan.candidates.size >= 2 && plan.groupTag != null) {
            startWatchdog()
        }
        if (telemetrySubscribed && screenOn) {
            startTelemetry()
            telemetryExecutor.execute { emitMetrics() }
        }
    }

    private fun fail(text: String, code: String) {
        val run = generation
        Log.w(TAG, "tunnel failed: $text ($code)")
        scheduleProcessExit(run, 1000)
        phase = "error"
        message = text
        errorCode = code
        persistState()
        broadcastState()
        closeEngine()
        stopTelemetry()
        mainHandler.post {
            notificationManager.notify(
                NOTIFICATION_ID,
                buildNotification("Tunnel failed", text),
            )
        }
        stopForegroundCompat()
        runCatching { commandServer?.close() }
        commandServer = null
        setupComplete = false
        stopSelf()
    }

    private fun scheduleProcessExit(run: Int, delayMs: Long) {
        Thread {
            try {
                Thread.sleep(delayMs)
            } catch (_: InterruptedException) {
                Thread.currentThread().interrupt()
                return@Thread
            }
            val current = generation
            if (run == current) {
                Log.i(TAG, "halting the vpn process (run=$run generation=$current)")
                Runtime.getRuntime().halt(0)
            } else {
                Log.i(TAG, "skip process exit run=$run generation=$current phase=$phase")
            }
        }.start()
    }

    private fun armConnectDeadline(run: Int) {
        cancelConnectDeadline()
        val thread = Thread {
            try {
                Thread.sleep(20_000)
            } catch (_: InterruptedException) {
                Thread.currentThread().interrupt()
                return@Thread
            }
            if (run != generation || stopRequested) {
                return@Thread
            }
            val current = phase
            if (current == "connecting" || current == "reconnecting") {
                Log.w(TAG, "connect deadline exceeded in phase=$current")
                fail(
                    "The tunnel did not finish connecting. Try again.",
                    "connect_deadline",
                )
            }
        }
        connectDeadlineThread = thread
        thread.start()
    }

    private fun cancelConnectDeadline() {
        connectDeadlineThread?.interrupt()
        connectDeadlineThread = null
    }

    private fun stopEverything(run: Int, notifyUser: Boolean) {
        Log.i(TAG, "stopEverything run=$run generation=$generation")
        if (run != generation) {
            return
        }
        scheduleProcessExit(run, 800)
        stopWaitingForNetwork()
        stopTelemetry()
        stopWatchdog()
        closeFirewallOnly()
        phase = "disconnected"
        message = null
        errorCode = null
        exitIp = null
        exitCountry = null
        exitCity = null
        warpActive = false
        activePlan = null
        releaseGamingWifiLock()
        persistState()
        broadcastState()
        closeEngine()
        if (notifyUser) {
            runCatching { commandServer?.close() }
            commandServer = null
            setupComplete = false
        }
        if (run != generation) {
            Log.i(TAG, "stop superseded by generation=$generation")
            return
        }
        stopForegroundCompat()
        stopSelf()
    }

    private fun closeEngine() {
        stopTelemetry()
        stopDnsTelemetry()
        stopWatchdog()
        if (dnsRunning) {
            dnsRunning = false
            runCatching { DnsShieldNative.nativeStop() }
        }
        stopDnsNetworkMonitor()
        synchronized(connectionLock) {
            runCatching { commandServer?.closeService() }
            runCatching { tunDescriptor?.close() }
            tunDescriptor = null
        }
    }

    private fun stopForegroundCompat() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            stopForeground(STOP_FOREGROUND_REMOVE)
        } else {
            @Suppress("DEPRECATION")
            stopForeground(true)
        }
    }

    private fun persistState() {
        superviseGamingWifiLock()
        val plan = activePlan
        val dnsMode = engineMode == ENGINE_DNS
        val status = JSONObject().apply {
            put("phase", phase)
            put("engine", engineMode)
            put("mode", if (dnsMode) "dns_shield" else plan?.mode ?: "global_location")
            put("transport", if (dnsMode) "dns" else "tun")
            put("protocol", if (dnsMode) dnsTransport else plan?.protocol ?: "")
            put("location", if (dnsMode) dnsResolver else plan?.location ?: "")
            exitIp?.let { put("exitIp", it) }
            exitCountry?.let { put("exitCountry", it) }
            exitCity?.let { put("exitCity", it) }
            put("warp", warpActive)
            put(
                "engineVersion",
                if (dnsMode) "dns_core" else runCatching { Libbox.version() }.getOrDefault("1.14.11"),
            )
            put("stealth", plan?.stealth == true)
            plan?.currentTag?.let { put("currentTag", it) }
            activeWinnerClass?.takeIf { it.isNotBlank() }?.let { put("winnerClass", it) }
            if (connectedAt > 0 && phase == "connected") {
                put("startedAt", connectedAt)
            }
            if (dnsMode) {
                put("resolver", dnsResolver)
                put("dnsTransport", dnsTransport)
                put("queries", dnsQueries)
                put("blocked", dnsBlocked)
                put("cacheHits", dnsCacheHits)
                put("cacheSamples", dnsCacheSamples)
                put("avgCachedLatencyUs", dnsAvgCacheUs)
                put("filterRules", dnsFilterRules)
                put("filterBytes", dnsFilterBytes)
                put("filterLoadMs", dnsFilterLoadMs)
                put("gamingEnabled", dnsGamingEnabled)
                put("gamingResolver", dnsGamingResolver)
                put("gamingJitterMs", dnsGamingJitterMs)
                put("gamingPrewarmed", dnsGamingPrewarmed)
                put("gamingCacheHitUs", dnsGamingCacheHitUs)
                put("gamingWifiOptimized", wifiLowLatencyActive)
                put("gamingWifiAdapter", gamingLinkTransport)
                put("gamingEthernetDirect", gamingLinkTransport == "eth")
                put("privateDnsActive", dnsPrivateDnsActive)
                put("privateDnsName", dnsPrivateDnsName)
                put("captivePortal", dnsCaptivePortal)
                put("libboxLoaded", dnsLibboxLoaded)
            } else {
                put("privateDnsActive", dnsPrivateDnsActive)
                put("privateDnsName", dnsPrivateDnsName)
                put("libboxLoaded", true)
            }
            message?.let { put("message", it) }
            errorCode?.let { put("errorCode", it) }
            put("planIndex", lastPlanIndex)
            put("planCount", lastPlanCount)
            put("failedNodes", JSONArray(failedNodeIds))
            put("healedNodes", JSONArray(healedNodeIds))
            put("firewallBlocked", blockedPackagesNow.size)
            put("transportName", activeTransportName)
        }
        lastStatusJson = status
        runCatching { VesperVpnContract.writeState(this, status.toString()) }
    }

    private fun broadcastState() {
        persistState()
        val payload = JSONObject()
            .put("kind", "state")
            .put("state", lastStatusJson)
            .put("events", dnsEvents)
            .toString()
        sendBroadcast(
            Intent(VesperVpnContract.EVENT_ACTION)
                .setPackage(packageName)
                .putExtra(VesperVpnContract.EXTRA_PAYLOAD, payload),
        )
        mainHandler.post {
            runCatching {
                TileService.requestListeningState(
                    this,
                    ComponentName(this, VesperTileService::class.java),
                )
            }
        }
    }

    private fun broadcastMetrics(metrics: JSONObject) {
        val payload = JSONObject()
            .put("kind", "metrics")
            .put("metrics", metrics)
            .toString()
        sendBroadcast(
            Intent(VesperVpnContract.EVENT_ACTION)
                .setPackage(packageName)
                .putExtra(VesperVpnContract.EXTRA_PAYLOAD, payload),
        )
    }

    private fun startTelemetry() {
        if (!telemetrySubscribed || !screenOn || phase != "connected") {
            return
        }
        if (telemetryFuture != null && !telemetryFuture!!.isDone) {
            return
        }
        telemetryFuture = telemetryExecutor.scheduleWithFixedDelay(
            {
                if (!telemetrySubscribed || !screenOn || phase != "connected") {
                    return@scheduleWithFixedDelay
                }
                if (!mainProcessAlive()) {
                    telemetrySubscribed = false
                    stopTelemetry()
                    return@scheduleWithFixedDelay
                }
                emitMetrics()
            },
            TELEMETRY_INTERVAL_MS,
            TELEMETRY_INTERVAL_MS,
            TimeUnit.MILLISECONDS,
        )
    }

    private fun stopTelemetry() {
        telemetryFuture?.cancel(false)
        telemetryFuture = null
    }

    private fun emitMetrics() {
        val plan = activePlan ?: return
        val sample = try {
            readClashConnections(plan)
        } catch (error: Exception) {
            broadcastMetrics(
                JSONObject()
                    .put("ok", false)
                    .put("downBps", 0)
                    .put("upBps", 0)
                    .put("activeConnections", 0)
                    .put("memoryBytes", 0)
                    .put("uptimeSecs", uptime())
                    .put("warp", warpActive)
                    .put("message", "Clash telemetry: ${error.message}"),
            )
            return
        }
        val now = System.currentTimeMillis()
        val elapsed = if (lastSampleAt == 0L) 1.0 else ((now - lastSampleAt).coerceAtLeast(1) / 1000.0)
        val downDelta = (sample.downloadTotal - lastDownBytes).coerceAtLeast(0)
        val upDelta = (sample.uploadTotal - lastUpBytes).coerceAtLeast(0)
        val downBps = ((downDelta * 8) / elapsed).toLong()
        val upBps = ((upDelta * 8) / elapsed).toLong()
        lastDownBytes = sample.downloadTotal
        lastUpBytes = sample.uploadTotal
        lastSampleAt = now
        val metrics = JSONObject()
            .put("ok", true)
            .put("downBps", downBps)
            .put("upBps", upBps)
            .put("activeConnections", sample.connections)
            .put("memoryBytes", sample.memory)
            .put("uptimeSecs", uptime())
            .put("warp", warpActive)
        exitIp?.let { metrics.put("exitIp", it) }
        exitCountry?.let { metrics.put("exitCountry", it) }
        broadcastMetrics(metrics)

    }

    private fun readClashConnections(plan: ActivePlan): ClashSample {
        val connection = URL("http://127.0.0.1:${plan.clashPort}/connections")
            .openConnection() as HttpURLConnection
        connection.connectTimeout = 1500
        connection.readTimeout = 1500
        connection.setRequestProperty("Authorization", "Bearer ${plan.clashSecret}")
        connection.useCaches = false
        try {
            if (connection.responseCode != 200) {
                error("HTTP ${connection.responseCode}")
            }
            val bytes = connection.inputStream.use { readLimited(it, MAX_RESPONSE_BYTES) }
            val root = JSONObject(String(bytes, Charsets.UTF_8))
            return ClashSample(
                downloadTotal = root.optLong("downloadTotal", 0),
                uploadTotal = root.optLong("uploadTotal", 0),
                memory = root.optLong("memory", 0),
                connections = root.optJSONArray("connections")?.length() ?: 0,
            )
        } finally {
            connection.disconnect()
        }
    }

    private data class ClashSample(
        val downloadTotal: Long,
        val uploadTotal: Long,
        val memory: Long,
        val connections: Int,
    )

    private fun uptime(): Long = if (connectedAt == 0L) {
        0
    } else {
        (System.currentTimeMillis() / 1000 - connectedAt).coerceAtLeast(0)
    }

    private fun formatRate(bits: Long): String {
        val bytes = bits / 8.0
        return when {
            bytes >= 1024 * 1024 -> String.format(java.util.Locale.US, "%.1f MB/s", bytes / (1024 * 1024))
            bytes >= 1024 -> String.format(java.util.Locale.US, "%.1f KB/s", bytes / 1024)
            else -> "${bytes.toInt()} B/s"
        }
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "Vesper VPN",
                NotificationManager.IMPORTANCE_LOW,
            ).apply {
                description = VesperNativeStrings.channelDescription(applicationContext)
                setShowBadge(false)
            }
            notificationManager.createNotificationChannel(channel)
        }
    }

    private fun buildNotification(title: String, text: String): Notification {
        val contentIntent = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java)
                .setFlags(Intent.FLAG_ACTIVITY_REORDER_TO_FRONT),
            pendingFlags(),
        )
        val stopIntent = PendingIntent.getService(
            this,
            1,
            Intent(this, VesperVpnService::class.java)
                .setAction(VesperVpnContract.ACTION_STOP),
            pendingFlags(),
        )
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }
        val localizedTitle = VesperNativeStrings.title(this, title)
        val localizedText = VesperNativeStrings.body(this, text)
        builder
            .setSmallIcon(R.drawable.ic_vesper_tile)
            .setColor(0xFF000000.toInt())
            .setContentTitle("Vesper · $localizedTitle")
            .setContentText(localizedText)
            .setContentIntent(contentIntent)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setShowWhen(false)
            .setCategory(Notification.CATEGORY_SERVICE)
            .setPriority(Notification.PRIORITY_LOW)
            .addAction(
                Notification.Action.Builder(
                    null,
                    VesperNativeStrings.disconnect(this),
                    stopIntent,
                ).build(),
            )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        }
        return builder.build()
    }

    private fun startForegroundSafely(notification: Notification) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startForeground(
                NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE,
            )
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    @Suppress("DEPRECATION")
    private fun mainProcessAlive(): Boolean {
        val manager = getSystemService(Context.ACTIVITY_SERVICE) as android.app.ActivityManager
        val processes = manager.runningAppProcesses ?: return true
        return processes.any { it.processName == packageName }
    }

    private fun updateNotification(title: String, text: String) {
        mainHandler.post {
            notificationManager.notify(NOTIFICATION_ID, buildNotification(title, text))
        }
    }

    private fun pendingFlags(): Int =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        } else {
            PendingIntent.FLAG_UPDATE_CURRENT
        }

    private fun gamingLinkTransport(): String {
        val manager = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return ""
        val active = manager.activeNetwork
        var caps = active?.let { manager.getNetworkCapabilities(it) }
        if (caps != null && caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) {
            caps = manager.allNetworks.asSequence()
                .mapNotNull { manager.getNetworkCapabilities(it) }
                .firstOrNull {
                    it.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) &&
                        !it.hasTransport(NetworkCapabilities.TRANSPORT_VPN) &&
                        (it.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ||
                            it.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) ||
                            it.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET))
                }
        }
        return when {
            caps == null -> ""
            caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> "wifi"
            caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> "cell"
            caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> "eth"
            else -> ""
        }
    }

    @Synchronized
    private fun superviseGamingWifiLock() {
        val transport = gamingLinkTransport()
        gamingLinkTransport = transport
        val shouldHold =
            engineMode == ENGINE_DNS && phase == "connected" && dnsRunning && dnsGamingEnabled && screenOn
        if (!shouldHold || transport != "wifi") {
            releaseGamingWifiLock()
            return
        }
        if (wifiLowLatencyLock?.isHeld == true) {
            wifiLowLatencyActive = true
            return
        }
        val manager = getSystemService(Context.WIFI_SERVICE) as? WifiManager ?: return
        @Suppress("DEPRECATION")
        val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            WifiManager.WIFI_MODE_FULL_LOW_LATENCY
        } else {
            WifiManager.WIFI_MODE_FULL_HIGH_PERF
        }
        val lock = manager.createWifiLock(mode, "vesper:gaming-low-latency").apply {
            setReferenceCounted(false)
        }
        runCatching { lock.acquire() }
            .onSuccess {
                wifiLowLatencyLock = lock
                wifiLowLatencyActive = true
                Log.i(TAG, "Wi-Fi low-latency lock acquired transport=$transport")
            }
            .onFailure {
                wifiLowLatencyActive = false
                Log.w(TAG, "Wi-Fi low-latency lock failed", it)
            }
    }

    @Synchronized
    private fun releaseGamingWifiLock() {
        wifiLowLatencyActive = false
        val lock = wifiLowLatencyLock ?: return
        runCatching { if (lock.isHeld) lock.release() }
        wifiLowLatencyLock = null
        Log.i(TAG, "Wi-Fi low-latency lock released")
    }

    private fun registerScreenReceiver() {
        if (screenReceiver != null) {
            return
        }
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context?, intent: Intent?) {
                when (intent?.action) {
                    Intent.ACTION_SCREEN_ON -> {
                        screenOn = true
                        if (dnsRunning) {
                            runCatching { DnsShieldNative.nativeGamingScreen(true) }
                        }
                        superviseGamingWifiLock()
                        Log.i(TAG, "screen on: telemetry resume")
                        if (phase == "connected" && activePlan != null) {
                            startWatchdog()
                        }
                        if (phase == "connected" && telemetrySubscribed) {
                            if (engineMode == ENGINE_DNS) {
                                startDnsTelemetry()
                            } else {
                                startTelemetry()
                                telemetryExecutor.execute { emitMetrics() }
                            }
                        }
                    }

                    Intent.ACTION_SCREEN_OFF -> {
                        screenOn = false
                        if (dnsRunning) {
                            runCatching { DnsShieldNative.nativeGamingScreen(false) }
                        }
                        releaseGamingWifiLock()
                        stopTelemetry()
                        stopDnsTelemetry()
                        stopWatchdog()
                        Log.i(TAG, "screen off: telemetry and rate updates paused")
                        if (phase == "connected") {
                            if (engineMode == ENGINE_DNS) {
                                updateNotification("DNS Shield", "Paused · screen off")
                            } else {
                                updateNotification("Protected", "Telemetry paused · screen off")
                            }
                        }
                    }
                }
            }
        }
        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_SCREEN_ON)
            addAction(Intent.ACTION_SCREEN_OFF)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(receiver, filter, RECEIVER_NOT_EXPORTED)
        } else {
            registerReceiver(receiver, filter)
        }
        screenReceiver = receiver
    }

    private fun unregisterScreenReceiver() {
        screenReceiver?.let { runCatching { unregisterReceiver(it) } }
        screenReceiver = null
    }

    @SuppressLint("UnspecifiedRegisterReceiverFlag")
    private fun registerDebugNetworkReceiver() {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context?, intent: Intent?) {
                when (intent?.action) {
                    DEBUG_REFRESH_NETWORK -> {
                        worker.execute {
                            val active = connectivity.activeNetwork
                            val resolved = resolveUnderlying(active)
                            updateUnderlyingNetwork(resolved)
                            Log.i(
                                TAG,
                                "debug network refresh: active=${active ?: "none"} " +
                                    "underlying=${resolved ?: "none"}",
                            )
                        }
                    }
                    DEBUG_SPEED -> {
                        worker.execute {
                            val network = currentVpnNetwork()
                            if (phase != "connected" || network == null) {
                                Log.w(TAG, "speed probe skipped: phase=$phase")
                                return@execute
                            }
                            val started = SystemClock.elapsedRealtime()
                            runCatching {
                                fetchBody(SPEED_PROBE_URL, 12000, SPEED_MAX_BYTES, network)
                            }.onSuccess { payload ->
                                val elapsed = (SystemClock.elapsedRealtime() - started).coerceAtLeast(1)
                                val kbps = (payload.size / 1024L) * 1000L / elapsed
                                Log.i(
                                    TAG,
                                    "speed probe: bytes=${payload.size} ms=$elapsed kbps=$kbps",
                                )
                            }.onFailure { error ->
                                Log.w(TAG, "speed probe failed: ${error.message}")
                            }
                        }
                    }
                    DEBUG_TRIGGER_HEAL -> {
                        Log.i(
                            TAG,
                            "debug simulated stall trigger: phase=$phase currentTag=${activePlan?.currentTag} blackhole=${
                                intent.getBooleanExtra("blackhole", false)
                            }",
                        )
                        triggerAutoHeal("simulated_stall")
                    }
                    DEBUG_CAPTIVE -> {
                        val captive = intent.getBooleanExtra("captive", false)
                        dnsExecutor.execute {
                            Log.i(TAG, "debug captive task engine=$engineMode phase=$phase")
                            if (captive) {
                                if (engineMode == ENGINE_DNS && phase == "connected") {
                                    pauseDnsForCaptivePortal()
                                    Log.i(TAG, "debug captive pause applied")
                                }
                            } else if (phase == "paused_captive_portal") {
                                resumeDnsAfterCaptivePortal()
                                Log.i(TAG, "debug captive resume applied")
                            }
                        }
                    }
                }
            }
        }
        val filter = IntentFilter().apply {
            addAction(DEBUG_REFRESH_NETWORK)
            addAction(DEBUG_CAPTIVE)
            addAction(DEBUG_SPEED)
            addAction(DEBUG_TRIGGER_HEAL)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(receiver, filter, RECEIVER_EXPORTED)
        } else {
            registerReceiver(receiver, filter, VesperVpnContract.INTERNAL_BROADCAST_PERMISSION, null)
        }
        debugNetworkReceiver = receiver
    }

    private fun unregisterDebugNetworkReceiver() {
        debugNetworkReceiver?.let { runCatching { unregisterReceiver(it) } }
        debugNetworkReceiver = null
    }

    private fun submitReload() {
        worker.execute {
            if (phase == "connected") {
                val plan = activePlan ?: return@execute
                val override = OverrideOptions().apply {
                    autoRedirect = false
                    excludePackage = StringArray(activeExcluded)
                }
                runCatching {
                    commandServer?.startOrReloadService(
                        plan.config.toString(),
                        override,
                    )
                }
            }
        }
    }

    private fun loadFirewallRules() {
        val file = VesperVpnContract.firewallFile(this)
        val parsed = runCatching { JSONArray(file.readText()) }.getOrNull() ?: JSONArray()
        val rules = mutableListOf<FirewallRule>()
        for (index in 0 until parsed.length()) {
            val item = parsed.optJSONObject(index) ?: continue
            val id = item.optString("id")
            if (id.isBlank() || id == packageName) {
                continue
            }
            rules.add(
                FirewallRule(
                    id = id,
                    allowWifi = item.optBoolean("allowWifi", true),
                    allowMobile = item.optBoolean("allowMobile", true),
                ),
            )
        }
        firewallRules = rules
    }

    private fun currentTransport(): String {
        val manager = connectivity
        val active = manager.activeNetwork
        val activeCaps = active?.let { manager.getNetworkCapabilities(it) }
        if (activeCaps != null && !activeCaps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) {
            return transportName(activeCaps)
        }
        val candidates = manager.allNetworks.filter { candidate ->
            val caps = manager.getNetworkCapabilities(candidate) ?: return@filter false
            !caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN) &&
                caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
        }
        val chosen = candidates.firstOrNull { candidate ->
            manager.getNetworkCapabilities(candidate)?.hasCapability(
                NetworkCapabilities.NET_CAPABILITY_VALIDATED,
            ) == true
        } ?: candidates.firstOrNull()
        return transportName(chosen?.let { manager.getNetworkCapabilities(it) })
    }

    private fun transportName(caps: NetworkCapabilities?): String = when {
        caps == null -> "unknown"
        caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> "wifi"
        caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> "mobile"
        caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> "ethernet"
        else -> "other"
    }

    private fun computeBlockedPackages(
        rules: List<FirewallRule>,
        transport: String,
    ): List<String> = when (transport) {
        "wifi" -> rules.filter { !it.allowWifi }.map { it.id }
        "mobile" -> rules.filter { !it.allowMobile }.map { it.id }
        else -> emptyList()
    }

    private fun registerFirewallTransportMonitor() {
        if (firewallTransportCallback != null) {
            return
        }
        val callback = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                queueFirewallRefresh()
            }

            override fun onCapabilitiesChanged(
                network: Network,
                networkCapabilities: NetworkCapabilities,
            ) {
                queueFirewallRefresh()
            }

            override fun onLost(network: Network) {
                queueFirewallRefresh()
            }
        }
        val request = NetworkRequest.Builder()
            .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .build()
        runCatching { connectivity.registerNetworkCallback(request, callback) }
            .onSuccess { firewallTransportCallback = callback }
    }

    private fun queueFirewallRefresh() {
        if (phase == "disconnected" && !VesperProcessState.isVpnProcessAlive(this)) {
            return
        }
        worker.execute { refreshFirewallState(reloadEngine = true) }
    }

    private fun unregisterFirewallTransportMonitor() {
        firewallTransportCallback?.let { callback ->
            runCatching { connectivity.unregisterNetworkCallback(callback) }
        }
        firewallTransportCallback = null
    }

    private fun refreshFirewallState(reloadEngine: Boolean) {
        val transport = currentTransport()
        activeTransportName = transport
        val blocked = computeBlockedPackages(firewallRules, transport)
        val changed = blocked != blockedPackagesNow
        blockedPackagesNow = blocked
        Log.i(
            TAG,
            "firewall transport=$transport blocked=${blocked.size} changed=$changed engine=$engineMode phase=$phase",
        )
        if (engineMode == ENGINE_FIREWALL) {
            if (phase == "firewall") {
                if (changed) {
                    restartFirewallOnly()
                }
                persistState()
                broadcastState()
            }
            return
        }
        if (!changed || !reloadEngine) {
            return
        }
        if (phase == "connected" && activePlan != null) {
            hotApplyFirewallToTunnel()
        }
        persistState()
        broadcastState()
    }

    private fun hotApplyFirewallToTunnel() {
        val plan = activePlan ?: return
        if (plan.config.length() == 0) {
            return
        }
        val patched = patchBlockedPackages(plan.config, blockedPackagesNow)
        val override = OverrideOptions().apply {
            autoRedirect = false
            excludePackage = StringArray(activeExcluded)
        }
        val applied = runCatching {
            val server = commandServer ?: error("The libbox command server is not running.")
            server.startOrReloadService(patched.toString(), override)
        }.isSuccess
        if (applied) {
            activePlan = plan.copy(config = patched)
            Log.i(TAG, "firewall hot-applied to tunnel blocked=${blockedPackagesNow.size}")
        } else {
            Log.w(TAG, "firewall hot-apply failed; the rule applies on the next connect")
        }
    }

    private fun patchBlockedPackages(source: JSONObject, blocked: List<String>): JSONObject {
        val config = JSONObject(source.toString())
        val route = config.optJSONObject("route") ?: JSONObject().also { config.put("route", it) }
        route.put("rules", withPackageRejectRule(route.optJSONArray("rules"), blocked))
        val dns = config.optJSONObject("dns")
        if (dns != null) {
            dns.put("rules", withPackageRejectRule(dns.optJSONArray("rules"), blocked))
        }
        return config
    }

    private fun withPackageRejectRule(existing: JSONArray?, blocked: List<String>): JSONArray {
        val retained = JSONArray()
        if (existing != null) {
            for (index in 0 until existing.length()) {
                val item = existing.optJSONObject(index) ?: continue
                if (item.has("package_name") && item.optString("action") == "reject") {
                    continue
                }
                retained.put(item)
            }
        }
        val rebuilt = JSONArray()
        if (blocked.isNotEmpty()) {
            rebuilt.put(
                JSONObject()
                    .put("package_name", JSONArray(blocked))
                    .put("action", "reject"),
            )
        }
        for (index in 0 until retained.length()) {
            rebuilt.put(retained.get(index))
        }
        return rebuilt
    }

    private fun startFirewallOnly(run: Int) {
        if (run != generation || stopRequested) {
            return
        }
        loadFirewallRules()
        activeTransportName = currentTransport()
        blockedPackagesNow = computeBlockedPackages(firewallRules, activeTransportName)
        val blocked = blockedPackagesNow
        if (blocked.isEmpty()) {
            Log.i(TAG, "firewall-only skipped: nothing is blocked on $activeTransportName")
            if (phase == "firewall") {
                stopEverything(run, notifyUser = false)
            } else {
                stopSelf()
            }
            return
        }
        if (VpnService.prepare(this) != null) {
            Log.w(TAG, "firewall-only skipped: Android VPN consent is missing")
            return
        }
        closeEngine()
        engineMode = ENGINE_FIREWALL
        activePlan = null
        phase = "firewall"
        message = "App Firewall active"
        errorCode = null
        startForegroundSafely(buildNotification("App Firewall", "${blocked.size} app(s) blocked"))
        if (!establishFirewallTun(blocked)) {
            fail("Android refused to establish the App Firewall interface.", "firewall_tun_failed")
            return
        }
        persistState()
        broadcastState()
        Log.i(TAG, "firewall-only active transport=$activeTransportName blocked=${blocked.size}")
    }

    private fun establishFirewallTun(blocked: List<String>): Boolean {
        val builder = Builder()
            .setSession("Vesper · App Firewall")
            .addAddress("10.7.0.1", 32)
            .addRoute("0.0.0.0", 0)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            builder.setMetered(false)
        }
        for (pkg in blocked) {
            runCatching { builder.addAllowedApplication(pkg) }
        }
        val descriptor = runCatching { builder.establish() }.getOrNull() ?: return false
        synchronized(connectionLock) {
            runCatching { firewallOnlyThread?.interrupt() }
            runCatching { firewallOnlyDescriptor?.close() }
            firewallOnlyDescriptor = descriptor
            val thread = Thread {
                val buffer = ByteArray(4096)
                runCatching {
                    java.io.FileInputStream(descriptor.fileDescriptor).use { input ->
                        while (!Thread.currentThread().isInterrupted) {
                            if (input.read(buffer) < 0) {
                                break
                            }
                        }
                    }
                }
            }
            firewallOnlyThread = thread
            thread.start()
        }
        return true
    }

    private fun restartFirewallOnly() {
        val blocked = computeBlockedPackages(firewallRules, activeTransportName)
        if (blocked.isEmpty()) {
            closeFirewallOnly()
            phase = "disconnected"
            message = null
            engineMode = ENGINE_VPN
            stopForegroundCompat()
            stopSelf()
            return
        }
        if (establishFirewallTun(blocked)) {
            updateNotification("App Firewall", "${blocked.size} app(s) blocked")
            Log.i(TAG, "firewall-only re-established for ${blocked.size} app(s)")
        }
    }

    private fun closeFirewallOnly() {
        synchronized(connectionLock) {
            runCatching { firewallOnlyThread?.interrupt() }
            firewallOnlyThread = null
            runCatching { firewallOnlyDescriptor?.close() }
            firewallOnlyDescriptor = null
        }
    }

    private fun startWatchdog() {
        stopWatchdog()
        if (phase != "connected" || activePlan == null) {
            return
        }
        if (watchdogFuture != null && !watchdogFuture!!.isDone) {
            return
        }
        lastHeartbeatAt = System.currentTimeMillis()
        watchdogFuture = telemetryExecutor.scheduleWithFixedDelay(
            { watchdogTick() },
            WATCHDOG_TICK_MS,
            WATCHDOG_TICK_MS,
            TimeUnit.MILLISECONDS,
        )
    }

    private fun stopWatchdog() {
        watchdogFuture?.cancel(false)
        watchdogFuture = null
        watchAnchorAt = 0
    }

    private fun watchdogTick() {
        if (!screenOn || phase != "connected" || stopRequested) {
            return
        }
        val plan = activePlan ?: return
        if (plan.candidates.size < 2 || plan.groupTag == null) {
            return
        }
        if (watchdogHealing.get()) {
            return
        }
        val sample = runCatching { readClashConnections(plan) }.getOrNull() ?: return
        val now = System.currentTimeMillis()
        if (watchAnchorAt == 0L) {
            watchAnchorUp = sample.uploadTotal
            watchAnchorDown = sample.downloadTotal
            watchAnchorAt = now
        } else {
            val upDelta = sample.uploadTotal - watchAnchorUp
            val downDelta = sample.downloadTotal - watchAnchorDown
            if (downDelta > 0) {
                watchAnchorUp = sample.uploadTotal
                watchAnchorDown = sample.downloadTotal
                watchAnchorAt = now
            } else if (now - watchAnchorAt >= WATCHDOG_STALL_MS && upDelta >= 4096) {
                watchAnchorUp = sample.uploadTotal
                watchAnchorDown = sample.downloadTotal
                watchAnchorAt = now
                Log.w(TAG, "watchdog: in-tunnel stall detected up=$upDelta down=0")
                triggerAutoHeal("stall")
                return
            }
        }
        if (now - lastHeartbeatAt >= WATCHDOG_HEARTBEAT_MS) {
            lastHeartbeatAt = now
            val network = currentVpnNetwork()
            if (network != null) {
                val hb = watchdogHeartbeat(network)
                if (hb != "ok") {
                    Log.w(TAG, "watchdog: 64 KiB heartbeat failed ($hb); re-routing")
                    triggerAutoHeal(if (hb == "stalled_after_16kb") "stalled_after_16kb" else "heartbeat")
                }
            }
        }
    }

    private fun watchdogHeartbeat(network: Network): String {
        val statusFuture = probeExecutor.submit(Callable {
            runCatching { expect204WithFallback(2200, network) }.isSuccess
        })
        val chunkFuture = probeExecutor.submit(Callable {
            try {
                val ok = fetchPayload64k(PAYLOAD_URLS, 3500, network).size >= WATCHDOG_CHUNK_BYTES
                if (ok) "ok" else "failed"
            } catch (error: Exception) {
                if (error.message.orEmpty().contains("stalled_after_16kb")) "stalled_after_16kb" else "failed"
            }
        })
        return try {
            val s204 = statusFuture.get(3800, TimeUnit.MILLISECONDS)
            val chunk = chunkFuture.get(3800, TimeUnit.MILLISECONDS)
            when {
                s204 && chunk == "ok" -> "ok"
                chunk == "stalled_after_16kb" -> "stalled_after_16kb"
                else -> "failed"
            }
        } catch (_: Exception) {
            "failed"
        } finally {
            statusFuture.cancel(true)
            chunkFuture.cancel(true)
        }
    }

    private fun triggerAutoHeal(reason: String) {
        if (!watchdogHealing.compareAndSet(false, true)) {
            return
        }
        val run = generation
        probeExecutor.execute {
            try {
                healTunnel(run, reason)
            } catch (error: Exception) {
                Log.w(TAG, "auto-heal failed: ${error.message}")
            } finally {
                watchdogHealing.set(false)
            }
        }
    }

    private fun healTunnel(run: Int, reason: String) {
        val healTotalStart = SystemClock.elapsedRealtime()
        val plan = activePlan
        if (run != generation || stopRequested || phase != "connected" || plan == null) {
            return
        }
        val group = plan.groupTag ?: return
        if (plan.candidates.size < 2) {
            return
        }
        val currentIndex = plan.candidates.indexOfFirst { it.tag == plan.currentTag }
            .let { if (it >= 0) it else 0 }
        val previous = plan.candidates.getOrNull(currentIndex)
        message = "Re-routing..."
        broadcastState()
        Log.w(TAG, "auto-heal ($reason): re-routing from ${previous?.id ?: "unknown"}")
        if (previous != null) {
            if (reason == "stalled_after_16kb" || reason == "stall" || reason == "simulated_stall") {
                quarantineTspuNode(previous, 30L * 60L * 1000L, "watchdog $reason")
            }
            recordFailedNode(previous.id)
            recordHealedNode(previous.id)
        }
        val remaining = (1 until plan.candidates.size)
            .map { (currentIndex + it) % plan.candidates.size }
            .filter { index -> !isTspuQuarantined(plan.candidates[index]) }
        val usable = remaining.ifEmpty {
            (1 until plan.candidates.size).map { (currentIndex + it) % plan.candidates.size }
        }
        val order = usable
            .filter { index ->
                previous == null ||
                    plan.candidates[index].host.isEmpty() ||
                    previous.host.isEmpty() ||
                    plan.candidates[index].host != previous.host
            }
            .ifEmpty { usable }
            .sortedWith(
                compareBy<Int>(
                    { index ->
                        val candidate = plan.candidates[index]
                        when {
                            previous == null -> 0
                            candidate.host != previous.host &&
                                candidate.asnGroup.isNotEmpty() &&
                                candidate.asnGroup == previous.asnGroup &&
                                candidate.transport != previous.transport -> 2
                            candidate.host != previous.host &&
                                (candidate.asnGroup.isEmpty() || candidate.asnGroup != previous.asnGroup) &&
                                candidate.transport != previous.transport &&
                                candidate.protocol != previous.protocol -> 0
                            candidate.host != previous.host &&
                                (candidate.asnGroup != previous.asnGroup || candidate.protocol != previous.protocol) -> 1
                            else -> 3
                        }
                    },
                    { it },
                ),
            )
        val batchIndices = mutableListOf<Int>()
        val batchHosts = mutableSetOf<String>()
        for (index in order) {
            val candidate = plan.candidates[index]
            if (candidate.healPort <= 0) continue
            val key = candidate.host.ifEmpty { candidate.id }
            if (!batchHosts.add(key)) continue
            batchIndices.add(index)
            if (batchIndices.size >= 4) break
        }
        if (batchIndices.isNotEmpty()) {
            val runner = ConnectionDiagnosticsRunner()
            val resultQueue = java.util.concurrent.LinkedBlockingQueue<HealProbeOutcome>()
            val pool = java.util.concurrent.Executors.newFixedThreadPool(batchIndices.size)
            for (index in batchIndices) {
                val candidate = plan.candidates[index]
                pool.execute {
                    resultQueue.offer(runHealCandidateProbe(runner, index, candidate))
                }
            }
            val windowMs = 1_800L
            var winnerIndex: Int? = null
            try {
                while (SystemClock.elapsedRealtime() - healTotalStart < windowMs) {
                    val left = windowMs - (SystemClock.elapsedRealtime() - healTotalStart)
                    val res = resultQueue.poll(left.coerceAtLeast(1), TimeUnit.MILLISECONDS) ?: break
                    if (!res.ok) {
                        val failed = plan.candidates[res.index]
                        recordFailedNode(failed.id)
                        if (res.error.contains("stalled_after_16kb")) {
                            quarantineTspuNode(failed, 30L * 60L * 1000L, "heal probe stalled_after_16kb")
                        }
                        continue
                    }
                    winnerIndex = res.index
                    break
                }
            } finally {
                pool.shutdownNow()
            }
            if (run != generation || stopRequested) {
                return
            }
            val winIdx = winnerIndex
            if (winIdx != null) {
                val candidate = plan.candidates[winIdx]
                if (switchOutbound(plan, group, candidate.tag, maxAttempts = 1)) {
                    val view = plan.copy(
                        index = winIdx + 1,
                        count = plan.candidates.size,
                        label = candidate.label,
                        protocol = candidate.protocol,
                        location = candidate.location,
                        expectedExitIp = candidate.expectedExitIp,
                        expectsWarp = candidate.expectsWarp,
                        currentTag = candidate.tag,
                    )
                    activePlan = view
                    lastPlanIndex = winIdx
                    if (candidate.expectedExitIp.isNotEmpty()) exitIp = candidate.expectedExitIp
                    exitCountry = null
                    exitCity = null
                    warpActive = candidate.expectsWarp
                    lastDownBytes = 0
                    lastUpBytes = 0
                    lastSampleAt = 0
                    watchAnchorAt = 0
                    lastHeartbeatAt = System.currentTimeMillis()
                    val totalMs = SystemClock.elapsedRealtime() - healTotalStart
                    val note = "Re-routed to ${candidate.location}"
                    message = note
                    persistState()
                    broadcastState()
                    updateNotification("Protected", candidate.location)
                    Log.i(
                        TAG,
                        "auto-heal hot-swapped to ${candidate.id} (${candidate.transport}) in ${totalMs}ms (parallel pinned probe)",
                    )
                    telemetryExecutor.schedule(
                        {
                            if (message == note) {
                                message = null
                                broadcastState()
                            }
                        },
                        4000,
                        TimeUnit.MILLISECONDS,
                    )
                    return
                }
            }
            message = "Connection stalled · check your connection"
            persistState()
            broadcastState()
            Log.w(TAG, "auto-heal parallel batch exhausted in ${SystemClock.elapsedRealtime() - healTotalStart}ms")
            return
        }
        for (index in order) {
            if (run != generation || stopRequested) {
                return
            }
            val candidate = plan.candidates[index]
            if (!switchOutbound(plan, group, candidate.tag)) {
                recordFailedNode(candidate.id)
                continue
            }
            val view = plan.copy(
                index = index + 1,
                count = plan.candidates.size,
                label = candidate.label,
                protocol = candidate.protocol,
                location = candidate.location,
                expectedExitIp = candidate.expectedExitIp,
                expectsWarp = candidate.expectsWarp,
                currentTag = candidate.tag,
            )
            val startedAt = System.currentTimeMillis()
            val trace = verifyHealedOutbound(view, startedAt)
            if (trace == null) {
                recordFailedNode(candidate.id)
                continue
            }
            activePlan = view
            lastPlanIndex = index
            exitIp = trace.ip
            exitCountry = trace.loc
            exitCity = trace.colo
            warpActive = trace.warp
            lastDownBytes = 0
            lastUpBytes = 0
            lastSampleAt = 0
            watchAnchorAt = 0
            lastHeartbeatAt = System.currentTimeMillis()
            val note = "Re-routed to ${candidate.location}"
            message = note
            persistState()
            broadcastState()
            updateNotification("Protected", candidate.location)
            Log.i(
                TAG,
                "auto-heal hot-swapped to ${candidate.id} (${candidate.protocol}) in ${System.currentTimeMillis() - startedAt}ms",
            )
            telemetryExecutor.schedule(
                {
                    if (message == note) {
                        message = null
                        broadcastState()
                    }
                },
                4000,
                TimeUnit.MILLISECONDS,
            )
            return
        }
        message = "Connection stalled · check your connection"
        persistState()
        broadcastState()
        Log.w(TAG, "auto-heal exhausted every backup outbound")
    }

    private data class HealProbeOutcome(
        val index: Int,
        val ok: Boolean,
        val bytes: Int,
        val error: String,
    )

    private fun runHealCandidateProbe(
        runner: ConnectionDiagnosticsRunner,
        index: Int,
        candidate: PlanCandidate,
    ): HealProbeOutcome {
        val budgetMs = 1_800L
        val start = SystemClock.elapsedRealtime()
        return try {
            val proxy = java.net.Proxy(
                java.net.Proxy.Type.SOCKS,
                java.net.InetSocketAddress("127.0.0.1", candidate.healPort),
            )
            val leftFirst = budgetMs - (SystemClock.elapsedRealtime() - start)
            runner.expect204(proxy, minOf(750L, leftFirst))
            val leftAfter = budgetMs - (SystemClock.elapsedRealtime() - start)
            if (leftAfter < 250L) {
                HealProbeOutcome(index, false, 0, "timeout before 64 KiB")
            } else {
                val bytes = runner.fetch64k(proxy, leftAfter)
                HealProbeOutcome(index, bytes >= MIN_LARGE_BYTES, bytes, if (bytes >= MIN_LARGE_BYTES) "ok" else "short")
            }
        } catch (error: Exception) {
            HealProbeOutcome(index, false, 0, error.message.orEmpty().take(120))
        }
    }

    private fun verifyHealedOutbound(view: ActivePlan, startedAt: Long): TraceResult? {
        val deadline = startedAt + WATCHDOG_HEAL_BUDGET_MS + 400
        while (System.currentTimeMillis() < deadline) {
            val network = currentVpnNetwork()
            if (network != null) {
                val outcome = readinessPassFast(view, network, deadline)
                if (outcome.trace != null) {
                    return outcome.trace
                }
                if (deadline - System.currentTimeMillis() < 600) {
                    return null
                }
            }
            sleep(60)
        }
        return null
    }

    private fun recordHealedNode(nodeId: String) {
        if (nodeId.isNotBlank() && !healedNodeIds.contains(nodeId)) {
            healedNodeIds.add(nodeId)
            persistState()
        }
    }

    override fun serviceStop() {
        val stopRun = generation
        scheduleProcessExit(stopRun, 500)
        if (stopRun != generation) {
            return
        }
        stopRequested = true
        closeEngine()
        if (stopRun != generation) {
            return
        }
        phase = "disconnected"
        message = "The engine stopped the tunnel."
        persistState()
        broadcastState()
        stopForegroundCompat()
        stopSelf()
    }

    override fun serviceReload() {
        submitReload()
    }

    override fun getSystemProxyStatus(): SystemProxyStatus =
        SystemProxyStatus().apply {
            available = false
            enabled = false
        }

    override fun setSystemProxyEnabled(enabled: Boolean) {
        submitReload()
    }

    override fun triggerNativeCrash() {
    }

    override fun writeDebugMessage(message: String) {
    }

    override fun connectSSHAgent(): Int = -1

    override fun usePlatformAutoDetectInterfaceControl(): Boolean = true

    override fun autoDetectInterfaceControl(fd: Int) {
        val protected = protect(fd)
        if (!protected) {
            Log.w(TAG, "VpnService.protect rejected an outbound engine socket")
            return
        }
        if (!protectedSocketLogged) {
            protectedSocketLogged = true
            Log.i(TAG, "protecting outbound engine sockets; first fd=$fd")
        }
        val network = currentUnderlyingNetwork()
        if (network == null) {
            if (!underlyingMissingLogged) {
                underlyingMissingLogged = true
                Log.w(TAG, "no underlying network for engine socket fd=$fd; retrying resolution")
            }
            scheduleUnderlyingRetry()
            return
        }
        underlyingMissingLogged = false
        val descriptor = runCatching { ParcelFileDescriptor.adoptFd(fd) }.getOrNull() ?: return
        try {
            network.bindSocket(descriptor.fileDescriptor)
        } catch (error: Exception) {
            Log.w(TAG, "Could not bind an engine socket to the underlying network", error)
        } finally {
            descriptor.detachFd()
        }
    }

    override fun openTun(options: TunOptions): Int {
        Log.i(TAG, "openTun mtu=${options.mtu} autoRoute=${options.autoRoute}")
        if (VpnService.prepare(this) != null) {
            error("Android VPN consent is missing")
        }
        val builder = Builder()
            .setSession("Vesper · ${activePlan?.label ?: "Tunnel"}")
            .setMtu(options.mtu)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            builder.setMetered(false)
        }
        val inet4 = options.inet4Address
        while (inet4.hasNext()) {
            val prefix = inet4.next()
            builder.addAddress(prefix.address(), prefix.prefix())
        }
        val inet6 = options.inet6Address
        while (inet6.hasNext()) {
            val prefix = inet6.next()
            builder.addAddress(prefix.address(), prefix.prefix())
        }
        if (options.autoRoute) {
            val dnsMode = options.dnsMode
            if (dnsMode == null || dnsMode.value != Libbox.DNSModeDisabled) {
                val dns = options.dnsServerAddress
                while (dns.hasNext()) {
                    builder.addDnsServer(dns.next())
                }
            }
            addRoutes(builder, options)
            val include = options.includePackage
            while (include.hasNext()) {
                addAllowed(builder, include.next())
            }
            val exclude = options.excludePackage
            while (exclude.hasNext()) {
                addDisallowed(builder, exclude.next())
            }
        }
        val descriptor = builder.establish()
            ?: error("Android refused to establish the TUN interface")
        synchronized(connectionLock) {
            runCatching { tunDescriptor?.close() }
            tunDescriptor = descriptor
        }
        Log.i(TAG, "TUN established fd=${descriptor.fd}")
        return descriptor.fd
    }

    private fun addRoutes(builder: Builder, options: TunOptions) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            var added4 = false
            val routes4 = options.inet4RouteAddress
            while (routes4.hasNext()) {
                val prefix = routes4.next()
                builder.addRoute(toIpPrefix(prefix))
                added4 = true
            }
            if (!added4 && options.inet4Address.hasNext()) {
                builder.addRoute("0.0.0.0", 0)
            }
            var added6 = false
            val routes6 = options.inet6RouteAddress
            while (routes6.hasNext()) {
                val prefix = routes6.next()
                builder.addRoute(toIpPrefix(prefix))
                added6 = true
            }
            if (!added6 && options.inet6Address.hasNext()) {
                builder.addRoute("::", 0)
            }
            val exclude4 = options.inet4RouteExcludeAddress
            while (exclude4.hasNext()) {
                builder.excludeRoute(toIpPrefix(exclude4.next()))
            }
            val exclude6 = options.inet6RouteExcludeAddress
            while (exclude6.hasNext()) {
                builder.excludeRoute(toIpPrefix(exclude6.next()))
            }
        } else {
            val routes4 = options.inet4RouteRange
            while (routes4.hasNext()) {
                val prefix = routes4.next()
                builder.addRoute(prefix.address(), prefix.prefix())
            }
            val routes6 = options.inet6RouteRange
            while (routes6.hasNext()) {
                val prefix = routes6.next()
                builder.addRoute(prefix.address(), prefix.prefix())
            }
        }
    }

    @TargetApi(Build.VERSION_CODES.TIRAMISU)
    private fun toIpPrefix(prefix: RoutePrefix): IpPrefix {
        val address = InetAddress.getByName(prefix.address())
        return IpPrefix(address, prefix.prefix())
    }

    private fun addAllowed(builder: Builder, name: String) {
        try {
            builder.addAllowedApplication(name)
        } catch (error: PackageManager.NameNotFoundException) {
            Log.w(TAG, "Excluded app disappeared: $name")
        }
    }

    private fun addDisallowed(builder: Builder, name: String) {
        if (blockedPackagesNow.contains(name)) {
            return
        }
        try {
            builder.addDisallowedApplication(name)
        } catch (error: PackageManager.NameNotFoundException) {
            Log.w(TAG, "Excluded app disappeared: $name")
        }
    }

    override fun findConnectionOwner(
        ipProtocol: Int,
        sourceAddress: String,
        sourcePort: Int,
        destinationAddress: String,
        destinationPort: Int,
    ): ConnectionOwner {
        val owner = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val uid = connectivity.getConnectionOwnerUid(
                ipProtocol,
                InetSocketAddress(sourceAddress, sourcePort),
                InetSocketAddress(destinationAddress, destinationPort),
            )
            if (uid == Process.INVALID_UID) {
                error("connection owner not found")
            }
            ConnectionOwner().apply { userId = uid }
        } else {
            Libbox.findConnectionOwner(
                ipProtocol,
                sourceAddress,
                sourcePort,
                destinationAddress,
                destinationPort,
            )
        }
        val packages = uidPackagesCache.getOrPut(owner.userId) {
            packageManagerRef.getPackagesForUid(owner.userId)?.toList().orEmpty()
        }
        owner.userName = packages.firstOrNull() ?: ""
        owner.setAndroidPackageNames(
            StringArray(packages),
        )
        return owner
    }

    override fun getInterfaces(): NetworkInterfaceIterator {
        val result = mutableListOf<LibboxNetworkInterface>()
        for (network in connectivity.allNetworks) {
            val capabilities = connectivity.getNetworkCapabilities(network) ?: continue
            if (capabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) {
                continue
            }
            val properties = connectivity.getLinkProperties(network) ?: continue
            val name = properties.interfaceName ?: continue
            val javaInterface = java.net.NetworkInterface.getByName(name) ?: continue
            val entry = LibboxNetworkInterface().apply {
                index = javaInterface.index
                mtu = runCatching { javaInterface.mtu }.getOrDefault(0)
                this.name = name
                addresses = StringArray(
                    javaInterface.interfaceAddresses.mapNotNull { address -> address.toPrefix() },
                )
                type = when {
                    capabilities.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> Libbox.InterfaceTypeWIFI
                    capabilities.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> Libbox.InterfaceTypeCellular
                    capabilities.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> Libbox.InterfaceTypeEthernet
                    else -> Libbox.InterfaceTypeOther
                }
                flags = interfaceFlags(javaInterface, capabilities)
                dnsServer = StringArray(properties.dnsServers.mapNotNull { it.hostAddress })
                gateway = StringArray(
                    properties.routes
                        .filter { it.destination.prefixLength == 0 }
                        .mapNotNull { it.gateway?.hostAddress },
                )
                metered = !capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
            }
            result.add(entry)
        }
        return NetworkInterfaceArray(result)
    }

    private fun interfaceFlags(
        networkInterface: java.net.NetworkInterface,
        capabilities: NetworkCapabilities,
    ): Int {
        var flags = 0
        if (capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)) {
            flags = flags or OsConstants.IFF_UP or OsConstants.IFF_RUNNING
        }
        if (networkInterface.isLoopback) {
            flags = flags or OsConstants.IFF_LOOPBACK
        }
        if (networkInterface.isPointToPoint) {
            flags = flags or OsConstants.IFF_POINTOPOINT
        }
        if (runCatching { networkInterface.supportsMulticast() }.getOrDefault(false)) {
            flags = flags or OsConstants.IFF_MULTICAST
        }
        return flags
    }

    private fun java.net.InterfaceAddress.toPrefix(): String? {
        val raw = address ?: return null
        return if (raw is Inet6Address) {
            "${Inet6Address.getByAddress(null, raw.address, 0).hostAddress}/$networkPrefixLength"
        } else {
            "${raw.hostAddress}/$networkPrefixLength"
        }
    }

    override fun startDefaultInterfaceMonitor(listener: InterfaceUpdateListener) {
        interfaceListener = listener
        if (networkCallback != null) {
            updateUnderlyingNetwork(currentUnderlyingNetwork())
            if (underlyingNetwork == null) {
                scheduleUnderlyingRetry()
            }
            return
        }
        val callback = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                updateUnderlyingNetwork(resolveUnderlying(network))
            }

            override fun onCapabilitiesChanged(
                network: Network,
                networkCapabilities: NetworkCapabilities,
            ) {
                updateUnderlyingNetwork(resolveUnderlying(network))
            }

            override fun onLinkPropertiesChanged(
                network: Network,
                linkProperties: LinkProperties,
            ) {
                updateUnderlyingNetwork(resolveUnderlying(network))
            }

            override fun onLost(network: Network) {
                if (network == underlyingNetwork) {
                    updateUnderlyingNetwork(resolveUnderlying(null, exclude = network))
                    if (underlyingNetwork == null) {
                        scheduleUnderlyingRetry()
                    }
                }
            }
        }
        val request = NetworkRequest.Builder()
            .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .build()
        try {
            connectivity.registerNetworkCallback(request, callback)
            networkCallback = callback
            updateUnderlyingNetwork(currentUnderlyingNetwork())
            if (underlyingNetwork == null) {
                Log.w(TAG, "no underlying network at monitor start; retrying in the background")
                scheduleUnderlyingRetry()
            }
        } catch (error: Exception) {
            Log.e(TAG, "Default interface monitor failed", error)
        }
    }

    override fun closeDefaultInterfaceMonitor(listener: InterfaceUpdateListener) {
        if (interfaceListener === listener) {
            interfaceListener = null
        }
    }

    private fun networkOf(network: Network?): Network? = network

    private fun updateUnderlyingNetwork(network: Network?) {
        val changed = underlyingNetwork != network
        underlyingNetwork = network
        if (changed) {
            underlyingRetryAttempts = 0
            runCatching {
                setUnderlyingNetworks(network?.let { arrayOf(it) })
            }.onFailure {
                Log.w(TAG, "setUnderlyingNetworks failed", it)
            }
            Log.i(
                TAG,
                "underlying network -> ${network ?: "none"}",
            )
        }
        if (network != null) {
            underlyingMissingLogged = false
        }
        interfaceListener?.let { reportInterface(network, it) }
        if (network != null) {
            mainHandler.post {
                refreshPrivateDnsState()
                if (phase == "paused_captive_portal" && !dnsCaptivePortal) {
                    resumeDnsAfterCaptivePortal()
                }
            }
        }
    }

    private fun reportInterface(network: Network?, listener: InterfaceUpdateListener?) {
        listener ?: return
        if (network == null) {
            listener.updateDefaultInterface("", -1, false, false)
            return
        }
        val properties = connectivity.getLinkProperties(network) ?: return
        val name = properties.interfaceName ?: return
        val index = runCatching {
            java.net.NetworkInterface.getByName(name)?.index ?: -1
        }.getOrDefault(-1)
        val capabilities = connectivity.getNetworkCapabilities(network)
        val expensive = capabilities?.hasCapability(
            NetworkCapabilities.NET_CAPABILITY_NOT_METERED,
        ) == false
        val constrained = capabilities?.hasCapability(
            NetworkCapabilities.NET_CAPABILITY_NOT_CONGESTED,
        ) == false
        listener.updateDefaultInterface(name, index, expensive, constrained)
        listener.updateNetworkPath(network.toString())
    }

    private fun resolveUnderlying(network: Network?, exclude: Network? = null): Network? {
        if (network != null && network != exclude) {
            val caps = connectivity.getNetworkCapabilities(network)
            if (caps != null && !caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN) &&
                connectivity.activeNetwork == network
            ) {
                return network
            }
        }
        val best = bestUnderlying(exclude)
        underlyingNetwork?.let { current ->
            if (current != exclude && isUsableUnderlying(current, requireValidated = false)) {
                if (best != null && best != current &&
                    isUsableUnderlying(best, requireValidated = true) &&
                    transportRank(connectivity.getNetworkCapabilities(best)) <
                    transportRank(connectivity.getNetworkCapabilities(current))
                ) {
                    return best
                }
                return current
            }
        }
        return best
    }

    private fun bestUnderlying(exclude: Network? = null): Network? {
        val usable = connectivity.allNetworks.filter {
            it != exclude && isUsableUnderlying(it, false)
        }
        if (usable.isEmpty()) {
            return null
        }
        val validated = usable.filter { isUsableUnderlying(it, true) }
        val pool = if (validated.isNotEmpty()) validated else usable
        return pool.minWithOrNull(
            compareBy(
                { transportRank(connectivity.getNetworkCapabilities(it)) },
                { it.toString() },
            ),
        )
    }

    private fun transportRank(caps: NetworkCapabilities?): Int = when {
        caps == null -> 4
        caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> 0
        caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> 1
        caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> 2
        else -> 3
    }

    private fun isUsableUnderlying(candidate: Network, requireValidated: Boolean): Boolean {
        val caps = connectivity.getNetworkCapabilities(candidate) ?: return false
        if (caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) {
            return false
        }
        if (!caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)) {
            return false
        }
        if (requireValidated &&
            !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
        ) {
            return false
        }
        return true
    }

    private fun scheduleUnderlyingRetry() {
        if (underlyingRetryPending || stopRequested || underlyingRetryAttempts >= 15) {
            return
        }
        underlyingRetryPending = true
        underlyingRetryAttempts++
        mainHandler.postDelayed({
            underlyingRetryPending = false
            if (underlyingNetwork == null && !stopRequested) {
                updateUnderlyingNetwork(currentUnderlyingNetwork())
                if (underlyingNetwork == null) {
                    scheduleUnderlyingRetry()
                }
            }
        }, 400)
    }

    private fun currentUnderlyingNetwork(): Network? {
        underlyingNetwork?.let { return it }
        val active = connectivity.activeNetwork
        val resolved = resolveUnderlying(active)
        if (resolved != null && underlyingResolveLogged != resolved) {
            underlyingResolveLogged = resolved
            Log.i(TAG, "underlying resolved active=${active ?: "none"} -> $resolved")
        }
        underlyingNetwork = resolved
        if (resolved != null) {
            underlyingRetryAttempts = 0
        }
        return resolved
    }

    private fun unregisterNetworkCallback() {
        networkCallback?.let { callback ->
            runCatching { connectivity.unregisterNetworkCallback(callback) }
        }
        networkCallback = null
        interfaceListener = null
    }

    override fun underNetworkExtension(): Boolean = false

    override fun underAppStore(): Boolean = false

    override fun includeAllNetworks(): Boolean = false

    override fun clearDNSCache() {
    }

    override fun readWIFIState(): WIFIState = WIFIState("", "")

    override fun localDNSTransport(): LocalDNSTransport? = localDnsTransport

    override fun startNeighborMonitor(listener: NeighborUpdateListener) {
        listener.updateNeighborTable(NeighborEntryArray(emptyList()))
    }

    override fun closeNeighborMonitor(listener: NeighborUpdateListener) {
    }

    override fun sendNotification(notification: LibboxNotification) {
        val text = notification.body.ifBlank { notification.subtitle.ifBlank { notification.title } }
        if (phase == "connected" && text.isNotBlank()) {
            mainHandler.post {
                notificationManager.notify(
                    NOTIFICATION_ID,
                    buildNotification("Protected", text),
                )
            }
        }
    }

    override fun cancelNotification(identifier: String, typeID: Int) {
    }

    override fun registerMyInterface(name: String) {
    }

    override fun usePlatformShell(): Boolean = false

    override fun checkPlatformShell() {
    }

    override fun openShellSession(
        user: PlatformUser?,
        command: String?,
        environ: io.vesper.libbox.StringIterator?,
        term: String?,
        rows: Int,
        cols: Int,
    ): ShellSession = throw UnsupportedOperationException("No platform shell on Android")

    override fun lookupUser(username: String?): PlatformUser =
        throw UnsupportedOperationException("No platform user lookup on Android")

    override fun lookupSFTPServer(): String =
        throw UnsupportedOperationException("No SFTP server on Android")

    override fun readSystemSSHHostKey(): String =
        throw UnsupportedOperationException("No SSH host key on Android")

    override fun tailscaleHostname(): String = ""

    override fun usePlatformBridge(): Boolean = false

    override fun createBridge(options: BridgeOptions?): BridgeSession =
        throw UnsupportedOperationException("No platform bridge on Android")

    private fun minRemaining(deadline: Long, cap: Int): Int =
        (deadline - System.currentTimeMillis()).coerceAtLeast(250).coerceAtMost(cap.toLong()).toInt()

    private fun fetchTrace(timeoutMs: Int, network: Network): TraceResult {
        val connection = network.openConnection(URL(TRACE_URL)) as HttpURLConnection
        connection.connectTimeout = timeoutMs
        connection.readTimeout = timeoutMs
        connection.useCaches = false
        connection.setRequestProperty("Cache-Control", "no-cache")
        try {
            if (connection.responseCode != 200) {
                error("Trace returned HTTP ${connection.responseCode}")
            }
            val body = connection.inputStream.use {
                String(readLimited(it, MAX_RESPONSE_BYTES), Charsets.UTF_8)
            }
            val values = body.lineSequence()
                .mapNotNull { line ->
                    val separator = line.indexOf('=')
                    if (separator <= 0) null else line.substring(0, separator) to line.substring(separator + 1)
                }
                .toMap()
            return TraceResult(
                ip = values["ip"].orEmpty(),
                loc = values["loc"],
                colo = values["colo"],
                warp = values["warp"] == "on",
            )
        } finally {
            connection.disconnect()
        }
    }

    private data class TraceResult(
        val ip: String,
        val loc: String?,
        val colo: String?,
        val warp: Boolean,
    )

    private fun describe(error: Exception, fallback: String): String =
        error.message?.takeIf { it.isNotBlank() } ?: fallback

    private fun readLimited(input: java.io.InputStream, limit: Int): ByteArray {
        val buffer = ByteArray(8192)
        val output = java.io.ByteArrayOutputStream()
        while (output.size() < limit) {
            val read = input.read(buffer, 0, minOf(buffer.size, limit - output.size()))
            if (read <= 0) {
                break
            }
            output.write(buffer, 0, read)
        }
        return output.toByteArray()
    }

    private fun sleep(milliseconds: Long) {
        try {
            Thread.sleep(milliseconds)
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
        }
    }
}
