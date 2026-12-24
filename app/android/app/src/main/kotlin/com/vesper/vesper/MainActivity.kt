package com.vesper.vesper

import android.annotation.SuppressLint
import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.VpnService
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.util.Log
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodChannel
import org.json.JSONObject
import java.util.concurrent.Executors

class MainActivity : FlutterActivity() {
    companion object {
        private const val TAG = "VesperMain"
        private const val VPN_REQUEST_CODE = 0x5650
        private const val NOTIFICATION_REQUEST_CODE = 0x5651
        private const val QR_REQUEST_CODE = 0x5652
        private const val SLOW_HANDLER_MS = 8L
    }

    private var methodChannel: MethodChannel? = null
    private var eventSink: EventChannel.EventSink? = null
    private var dnsEventSink: EventChannel.EventSink? = null
    private var pendingVpnResult: MethodChannel.Result? = null
    private var pendingQrResult: MethodChannel.Result? = null
    private var eventReceiver: BroadcastReceiver? = null
    private var dnsEventReceiver: BroadcastReceiver? = null
    private val ioExecutor = Executors.newSingleThreadExecutor()
    private val appsExecutor = Executors.newSingleThreadExecutor()
    private val mainHandler = Handler(Looper.getMainLooper())

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Log.i(TAG, "MainActivity onCreate")
        runCatching { System.loadLibrary("vpn_core") }
        runCatching { VesperKeystore.configure() }
        requestHighRefreshRate()
    }

    private fun requestHighRefreshRate() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
            return
        }
        runCatching {
            val mode = display?.supportedModes
                ?.maxByOrNull { it.refreshRate }
                ?: return
            val attributes = window.attributes
            attributes.preferredDisplayModeId = mode.modeId
            window.attributes = attributes
        }
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        runCatching { VesperKeystore.configure() }
        super.configureFlutterEngine(flutterEngine)
        val messenger = flutterEngine.dartExecutor.binaryMessenger
        methodChannel = MethodChannel(messenger, VesperVpnContract.CHANNEL).apply {
            setMethodCallHandler { call, result -> handleMethod(call.method, call.arguments, result) }
        }
        EventChannel(messenger, VesperVpnContract.EVENTS).setStreamHandler(
            object : EventChannel.StreamHandler {
                override fun onListen(arguments: Any?, events: EventChannel.EventSink) {
                    eventSink = events
                    registerEventReceiver()
                    ioExecutor.execute {
                        val initial = stateEvent(currentStateJson())
                        mainHandler.post {
                            if (eventSink === events) {
                                events.success(initial)
                            }
                        }
                    }
                }

                override fun onCancel(arguments: Any?) {
                    eventSink = null
                    unregisterEventReceiver()
                }
            },
        )
        EventChannel(messenger, VesperVpnContract.DNS_EVENTS).setStreamHandler(
            object : EventChannel.StreamHandler {
                override fun onListen(arguments: Any?, events: EventChannel.EventSink) {
                    dnsEventSink = events
                    registerDnsEventReceiver()
                    ioExecutor.execute {
                        val initial = stateEvent(currentStateJson())
                        mainHandler.post {
                            if (dnsEventSink === events) {
                                events.success(initial)
                            }
                        }
                    }
                }

                override fun onCancel(arguments: Any?) {
                    dnsEventSink = null
                    unregisterDnsEventReceiver()
                }
            },
        )
        appsExecutor.execute { InstalledAppCache.refresh(this) }
    }

    private fun handleMethod(method: String, arguments: Any?, result: MethodChannel.Result) {
        val startedAt = SystemClock.elapsedRealtime()
        try {
            dispatchMethod(method, arguments, result)
        } finally {
            val elapsed = SystemClock.elapsedRealtime() - startedAt
            if (elapsed > SLOW_HANDLER_MS) {
                Log.w(TAG, "platform dispatch $method held the UI thread ${elapsed}ms")
            }
        }
    }

    private fun dispatchMethod(method: String, arguments: Any?, result: MethodChannel.Result) {
        when (method) {
            "prepareVpn" -> prepareVpn(result)

            "startTunnel" -> {
                val args = arguments as? Map<*, *>
                val plan = args?.get("planJson") as? String
                if (plan.isNullOrBlank()) {
                    result.error("plan_missing", "The tunnel plan is empty.", null)
                    return
                }
                ioExecutor.execute {
                    val sealStarted = SystemClock.elapsedRealtime()
                    val sealed = try {
                        VesperKeystore.seal(plan.toByteArray(Charsets.UTF_8))
                    } catch (error: Exception) {
                        mainHandler.post {
                            result.error(
                                "keystore_failed",
                                "Could not protect the tunnel plan at rest.",
                                null,
                            )
                        }
                        return@execute
                    }
                    try {
                        VesperVpnContract.planFile(this).writeBytes(sealed)
                    } catch (error: Exception) {
                        mainHandler.post {
                            result.error(
                                "keystore_failed",
                                "Could not persist the protected tunnel plan.",
                                null,
                            )
                        }
                        return@execute
                    }
                    val sealMs = SystemClock.elapsedRealtime() - sealStarted
                    val intent = Intent(this, VesperVpnService::class.java)
                        .setAction(VesperVpnContract.ACTION_START)
                    try {
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                            startForegroundService(intent)
                        } else {
                            startService(intent)
                        }
                        Log.i(TAG, "startTunnel sealed+persisted in ${sealMs}ms")
                        mainHandler.post {
                            requestNotificationPermission()
                            result.success(true)
                        }
                    } catch (error: Exception) {
                        mainHandler.post {
                            result.error(
                                "service_start",
                                error.message ?: "Could not start the VPN service.",
                                null,
                            )
                        }
                    }
                }
            }

            "stopTunnel" -> {
                sendServiceAction(VesperVpnContract.ACTION_STOP)
                result.success(true)
            }

            "currentTransport" -> {
                ioExecutor.execute {
                    val transport = runCatching { activeTransportName() }.getOrDefault("unknown")
                    mainHandler.post { result.success(transport) }
                }
            }

            "diagnosticHostInfo" -> {
                val transport = runCatching { activeTransportName() }.getOrDefault("unknown")
                val engineVersion = runCatching { io.vesper.libbox.Libbox.version() }.getOrDefault("1.14.11")
                result.success(
                    mapOf<String, Any>(
                        "osRelease" to (Build.VERSION.RELEASE ?: ""),
                        "sdkInt" to Build.VERSION.SDK_INT,
                        "transport" to transport,
                        "engineVersion" to engineVersion,
                    ),
                )
            }

            "runProtocolDiagnostics" -> {
                val args = arguments as? Map<*, *>
                val configJson = args?.get("configJson") as? String ?: ""
                val targetsJson = args?.get("targetsJson") as? String ?: "[]"
                ioExecutor.execute {
                    val response = runCatching {
                        ConnectionDiagnosticsRunner().run(this, configJson, targetsJson)
                    }.getOrElse { error ->
                        android.util.Log.e("MainActivity", "runProtocolDiagnostics failed", error)
                        listOf(
                            mapOf<String, Any?>(
                                "key" to "__runner_error__",
                                "detail" to (error.message ?: error.javaClass.simpleName ?: "runner failed"),
                            ),
                        )
                    }
                    mainHandler.post { result.success(response) }
                }
            }

            "setFirewallRules" -> {
                val args = arguments as? Map<*, *>
                val rulesJson = args?.get("rulesJson") as? String ?: "[]"
                ioExecutor.execute {
                    runCatching { VesperVpnContract.writeFirewallRules(this, rulesJson) }
                    val transport = runCatching { activeTransportName() }.getOrDefault("unknown")
                    val blocked = blockedFromRules(rulesJson, transport)
                    val alive = VesperProcessState.isVpnProcessAlive(this)
                    if (alive) {
                        sendServiceActionNow(VesperVpnContract.ACTION_FIREWALL_SYNC)
                    } else if (blocked.isNotEmpty()) {
                        sendServiceActionNow(VesperVpnContract.ACTION_START_FIREWALL)
                    }
                    mainHandler.post { result.success(true) }
                }
            }

            "applyDnsOverride" -> {
                val args = arguments as? Map<*, *>
                val domain = args?.get("domain") as? String
                val allow = args?.get("allow") as? Boolean ?: false
                if (domain.isNullOrBlank()) {
                    result.error("domain_missing", "A domain is required.", null)
                } else {
                    ioExecutor.execute {
                        val alive = VesperProcessState.isVpnProcessAlive(this)
                        if (alive) {
                            sendServiceActionNow(
                                VesperVpnContract.ACTION_DNS_OVERRIDE,
                                mapOf(
                                    VesperVpnContract.EXTRA_DOMAIN to domain,
                                    VesperVpnContract.EXTRA_ALLOW to allow,
                                ),
                            )
                        }
                        mainHandler.post { result.success(alive) }
                    }
                }
            }

            "removeDnsOverride" -> {
                val args = arguments as? Map<*, *>
                val domain = args?.get("domain") as? String
                if (domain.isNullOrBlank()) {
                    result.error("domain_missing", "A domain is required.", null)
                } else {
                    ioExecutor.execute {
                        val alive = VesperProcessState.isVpnProcessAlive(this)
                        if (alive) {
                            sendServiceActionNow(
                                VesperVpnContract.ACTION_DNS_REMOVE_OVERRIDE,
                                mapOf(VesperVpnContract.EXTRA_DOMAIN to domain),
                            )
                        }
                        mainHandler.post { result.success(alive) }
                    }
                }
            }

            "reloadDnsFilter" -> {
                ioExecutor.execute {
                    if (VesperProcessState.isVpnProcessAlive(this)) {
                        sendServiceActionNow(VesperVpnContract.ACTION_DNS_RELOAD_FILTER)
                    }
                    mainHandler.post { result.success(true) }
                }
            }

            "clearDnsOverrides" -> {
                ioExecutor.execute {
                    if (VesperProcessState.isVpnProcessAlive(this)) {
                        sendServiceActionNow(VesperVpnContract.ACTION_DNS_CLEAR_OVERRIDES)
                    }
                    mainHandler.post { result.success(true) }
                }
            }

            "setDnsGaming" -> {
                val args = arguments as? Map<*, *>
                val enabled = args?.get("enabled") as? Boolean ?: false
                val resolver = args?.get("resolverId") as? String ?: ""
                val jitter = (args?.get("jitterMs") as? Number)?.toDouble() ?: 0.0
                ioExecutor.execute {
                    if (VesperProcessState.isVpnProcessAlive(this)) {
                        sendServiceActionNow(
                            VesperVpnContract.ACTION_DNS_GAMING,
                            mapOf(
                                VesperVpnContract.EXTRA_GAMING to enabled,
                                VesperVpnContract.EXTRA_RESOLVER to resolver,
                                VesperVpnContract.EXTRA_JITTER to jitter,
                            ),
                        )
                    }
                    mainHandler.post { result.success(true) }
                }
            }

            "beginDirectProbes" -> {
                ioExecutor.execute {
                    val bound = runCatching {
                        val manager = getSystemService(Context.CONNECTIVITY_SERVICE) as
                            ConnectivityManager
                        val network = preferredUnderlyingNetwork(manager)
                        network != null && manager.bindProcessToNetwork(network)
                    }.getOrDefault(false)
                    mainHandler.post { result.success(bound) }
                }
            }

            "setLanguage" -> {
                val normalized = "en"
                VesperNativeStrings.setLanguage(this, normalized)
                ioExecutor.execute {
                    if (VesperProcessState.isVpnProcessAlive(this)) {
                        sendServiceActionNow(
                            VesperVpnContract.ACTION_SET_LANGUAGE,
                            mapOf(VesperVpnContract.EXTRA_LANGUAGE to normalized),
                        )
                    }
                }
                result.success(true)
            }

            "endDirectProbes" -> {
                ioExecutor.execute {
                    runCatching {
                        val manager = getSystemService(Context.CONNECTIVITY_SERVICE) as
                            ConnectivityManager
                        manager.bindProcessToNetwork(null)
                    }
                    mainHandler.post { result.success(true) }
                }
            }

            "networkFingerprint" -> {
                ioExecutor.execute {
                    val qaOverride = runCatching {
                        android.provider.Settings.Global.getString(
                            contentResolver,
                            "vesper_qa_fp",
                        )
                    }.getOrNull()
                    if (!qaOverride.isNullOrBlank()) {
                        mainHandler.post { result.success(qaOverride) }
                        return@execute
                    }
                    val fingerprint = runCatching {
                        val manager = getSystemService(Context.CONNECTIVITY_SERVICE) as
                            ConnectivityManager
                        fun transportRank(caps: NetworkCapabilities?): Int = when {
                            caps == null -> 4
                            caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> 0
                            caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> 1
                            caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> 2
                            else -> 3
                        }
                        fun transportName(caps: NetworkCapabilities?): String = when {
                            caps == null -> "none"
                            caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> "wifi"
                            caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> "cell"
                            caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> "eth"
                            caps.hasTransport(NetworkCapabilities.TRANSPORT_USB) -> "usb"
                            else -> "other"
                        }
                        val active = manager.activeNetwork
                        val activeCaps = active?.let { manager.getNetworkCapabilities(it) }
                        val network = if (active != null &&
                            activeCaps?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) != true
                        ) {
                            active
                        } else {
                            val ordered = manager.allNetworks
                                .filter { candidate ->
                                    isUsableUnderlying(manager, candidate, requireValidated = false)
                                }
                                .sortedWith(
                                    compareBy(
                                        { transportRank(manager.getNetworkCapabilities(it)) },
                                        { it.toString() },
                                    ),
                                )
                            ordered.firstOrNull {
                                manager.getNetworkCapabilities(it)?.hasCapability(
                                    NetworkCapabilities.NET_CAPABILITY_VALIDATED,
                                ) == true
                            } ?: ordered.firstOrNull()
                        }
                        val caps = network?.let { manager.getNetworkCapabilities(it) }
                        val properties = network?.let { manager.getLinkProperties(it) }
                        "${network ?: "none"}|${transportName(caps)}|" +
                            (properties?.interfaceName ?: "")
                    }.getOrDefault("none")
                    mainHandler.post { result.success(fingerprint) }
                }
            }

            "openWirelessSettings" -> {
                try {
                    startActivity(Intent(Settings.ACTION_WIRELESS_SETTINGS))
                } catch (_: Exception) {
                    startActivity(Intent(Settings.ACTION_SETTINGS))
                }
                result.success(true)
            }

            "setTelemetry" -> {
                val active = (arguments as? Map<*, *>)?.get("active") as? Boolean ?: false
                result.success(true)
                ioExecutor.execute {
                    if (VesperProcessState.isVpnProcessAlive(this)) {
                        sendServiceActionNow(
                            if (active) {
                                VesperVpnContract.ACTION_SUBSCRIBE
                            } else {
                                VesperVpnContract.ACTION_UNSUBSCRIBE
                            },
                            mapOf(VesperVpnContract.EXTRA_TELEMETRY to active),
                        )
                    }
                }
            }

            "getState" -> ioExecutor.execute {
                val state = currentStateJson()
                mainHandler.post { result.success(state) }
            }

            "listInstalledApps" -> listInstalledApps(result)

            "openSystemVpnSettings" -> {
                try {
                    startActivity(Intent(Settings.ACTION_VPN_SETTINGS))
                } catch (_: Exception) {
                    startActivity(Intent(Settings.ACTION_SETTINGS))
                }
                result.success(true)
            }

            "openBatterySettings" -> {
                try {
                    startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
                } catch (_: Exception) {
                    try {
                        startActivity(Intent(Settings.ACTION_SETTINGS))
                    } catch (_: Exception) {}
                }
                result.success(true)
            }

            "scanQrCode" -> {
                if (pendingQrResult != null) {
                    result.error("scan_busy", "A QR scan is already open.", null)
                } else {
                    pendingQrResult = result
                    startActivityForResult(
                        Intent(this, VesperQrScannerActivity::class.java),
                        QR_REQUEST_CODE,
                    )
                }
            }

            else -> result.notImplemented()
        }
    }

    private fun prepareVpn(result: MethodChannel.Result) {
        if (pendingVpnResult != null) {
            result.error("consent_pending", "The Android VPN consent dialog is already open.", null)
            return
        }
        pendingVpnResult = result
        ioExecutor.execute {
            val intent = runCatching { VpnService.prepare(this) }.getOrElse { error ->
                mainHandler.post {
                    pendingVpnResult = null
                    result.error(
                        "consent_failed",
                        error.message ?: "Could not check the VPN consent state.",
                        null,
                    )
                }
                return@execute
            }
            mainHandler.post {
                if (pendingVpnResult == null) {
                    return@post
                }
                if (intent == null) {
                    pendingVpnResult = null
                    result.success(true)
                    return@post
                }
                try {
                    startActivityForResult(intent, VPN_REQUEST_CODE)
                } catch (error: Exception) {
                    pendingVpnResult = null
                    result.error(
                        "consent_failed",
                        error.message ?: "Could not open the VPN consent dialog.",
                        null,
                    )
                }
            }
        }
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == VPN_REQUEST_CODE) {
            val pending = pendingVpnResult
            pendingVpnResult = null
            pending?.success(resultCode == Activity.RESULT_OK)
        }
        if (requestCode == QR_REQUEST_CODE) {
            val pending = pendingQrResult
            pendingQrResult = null
            pending?.success(
                if (resultCode == Activity.RESULT_OK) {
                    data?.getStringExtra(VesperQrScannerActivity.EXTRA_RESULT)
                } else {
                    null
                },
            )
        }
    }

    private fun requestNotificationPermission() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            requestPermissions(
                arrayOf(android.Manifest.permission.POST_NOTIFICATIONS),
                NOTIFICATION_REQUEST_CODE,
            )
        }
    }

    private fun sendServiceAction(action: String, extras: Map<String, Any?> = emptyMap()) {
        ioExecutor.execute { sendServiceActionNow(action, extras) }
    }

    private fun sendServiceActionNow(action: String, extras: Map<String, Any?> = emptyMap()) {
        val intent = Intent(this, VesperVpnService::class.java).setAction(action)
        for ((key, value) in extras) {
            when (value) {
                is Boolean -> intent.putExtra(key, value)
                is String -> intent.putExtra(key, value)
                is Int -> intent.putExtra(key, value)
                is Long -> intent.putExtra(key, value)
                is Double -> intent.putExtra(key, value)
            }
        }
        try {
            startService(intent)
            Log.i(TAG, "service action dispatched: $action")
        } catch (error: Exception) {
            Log.w(TAG, "service action failed: $action", error)
        }
    }

    private fun currentStateJson(): String {
        val stored = VesperVpnContract.readState(this)
        if (stored == null) {
            return disconnectedState()
        }
        val parsed = runCatching { JSONObject(stored) }.getOrNull()
            ?: return disconnectedState()
        val phase = parsed.optString("phase")
        if (phase != "disconnected" && !VesperProcessState.isVpnProcessAlive(this)) {
            if (phase == "error") {
                return parsed.toString()
            }
            return disconnectedState()
        }
        return parsed.toString()
    }

    private fun isUsableUnderlying(
        manager: ConnectivityManager,
        network: android.net.Network,
        requireValidated: Boolean,
    ): Boolean {
        val caps = manager.getNetworkCapabilities(network) ?: return false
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

    private fun preferredUnderlyingNetwork(manager: ConnectivityManager): android.net.Network? {
        val active = manager.activeNetwork
        val activeCaps = active?.let { manager.getNetworkCapabilities(it) }
        if (active != null && activeCaps != null &&
            !activeCaps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
        ) {
            return active
        }
        val all = manager.allNetworks
        return all.firstOrNull { isUsableUnderlying(manager, it, requireValidated = true) }
            ?: all.firstOrNull { isUsableUnderlying(manager, it, requireValidated = false) }
    }

    private fun disconnectedState(): String = JSONObject()
        .put("phase", "disconnected")
        .put("mode", "global_location")
        .put("transport", "tun")
        .put("protocol", "")
        .put("location", "")
        .put("warp", false)
        .put("engineVersion", "1.14.11")
        .toString()

    private fun activeTransportName(): String {
        val manager = getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        val active = manager.activeNetwork
        val activeCaps = active?.let { manager.getNetworkCapabilities(it) }
        if (activeCaps != null && !activeCaps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) {
            return transportNameOf(activeCaps)
        }
        val candidates = manager.allNetworks.filter {
            isUsableUnderlying(manager, it, requireValidated = false)
        }
        val chosen = candidates.firstOrNull {
            manager.getNetworkCapabilities(it)?.hasCapability(
                NetworkCapabilities.NET_CAPABILITY_VALIDATED,
            ) == true
        } ?: candidates.firstOrNull()
        return transportNameOf(chosen?.let { manager.getNetworkCapabilities(it) })
    }

    private fun transportNameOf(caps: NetworkCapabilities?): String = when {
        caps == null -> "unknown"
        caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> "wifi"
        caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> "mobile"
        caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> "ethernet"
        else -> "other"
    }

    private fun blockedFromRules(rulesJson: String, transport: String): List<String> {
        if (transport != "wifi" && transport != "mobile") {
            return emptyList()
        }
        val parsed = runCatching { org.json.JSONArray(rulesJson) }.getOrNull()
            ?: return emptyList()
        val blocked = mutableListOf<String>()
        for (index in 0 until parsed.length()) {
            val item = parsed.optJSONObject(index) ?: continue
            val id = item.optString("id")
            if (id.isBlank() || id == packageName) {
                continue
            }
            val allowWifi = item.optBoolean("allowWifi", true)
            val allowMobile = item.optBoolean("allowMobile", true)
            if ((transport == "wifi" && !allowWifi) ||
                (transport == "mobile" && !allowMobile)
            ) {
                blocked.add(id)
            }
        }
        return blocked
    }

    private fun stateEvent(state: String): String = JSONObject()
        .put("kind", "state")
        .put("state", JSONObject(state))
        .toString()

    @SuppressLint("UnspecifiedRegisterReceiverFlag")
    private fun registerDnsEventReceiver() {
        if (dnsEventReceiver != null) {
            return
        }
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context?, intent: Intent?) {
                val payload = intent?.getStringExtra(VesperVpnContract.EXTRA_PAYLOAD) ?: return
                dnsEventSink?.success(payload)
            }
        }
        val filter = IntentFilter(VesperVpnContract.EVENT_ACTION)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(receiver, filter, RECEIVER_NOT_EXPORTED)
        } else {
            registerReceiver(receiver, filter, VesperVpnContract.INTERNAL_BROADCAST_PERMISSION, null)
        }
        dnsEventReceiver = receiver
    }

    private fun unregisterDnsEventReceiver() {
        dnsEventReceiver?.let { runCatching { unregisterReceiver(it) } }
        dnsEventReceiver = null
    }

    @SuppressLint("UnspecifiedRegisterReceiverFlag")
    private fun registerEventReceiver() {
        if (eventReceiver != null) {
            return
        }
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context?, intent: Intent?) {
                val payload = intent?.getStringExtra(VesperVpnContract.EXTRA_PAYLOAD) ?: return
                eventSink?.success(payload)
            }
        }
        val filter = IntentFilter(VesperVpnContract.EVENT_ACTION)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(receiver, filter, RECEIVER_NOT_EXPORTED)
        } else {
            registerReceiver(receiver, filter, VesperVpnContract.INTERNAL_BROADCAST_PERMISSION, null)
        }
        eventReceiver = receiver
    }

    private fun unregisterEventReceiver() {
        eventReceiver?.let { runCatching { unregisterReceiver(it) } }
        eventReceiver = null
    }

    private fun listInstalledApps(result: MethodChannel.Result) {
        appsExecutor.execute {
            val cachedSnapshot = InstalledAppCache.read(this)
            if (cachedSnapshot != null) {
                mainHandler.post { result.success(cachedSnapshot) }
                InstalledAppCache.refresh(this)
                return@execute
            }
            val refreshed = InstalledAppCache.refresh(this)
            mainHandler.post {
                if (refreshed != null) {
                    result.success(refreshed)
                } else {
                    result.error(
                        "app_list_failed",
                        "Could not enumerate installed apps.",
                        null,
                    )
                }
            }
        }
    }

    override fun onDestroy() {
        Log.i(TAG, "MainActivity onDestroy")
        unregisterEventReceiver()
        unregisterDnsEventReceiver()
        ioExecutor.shutdownNow()
        appsExecutor.shutdownNow()
        methodChannel = null
        super.onDestroy()
    }
}
