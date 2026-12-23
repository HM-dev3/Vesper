package com.vesper.vesper

import android.annotation.SuppressLint
import android.app.PendingIntent
import android.content.Intent
import android.net.VpnService
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import org.json.JSONObject

class VesperTileService : TileService() {
    private var stateReceiver: android.content.BroadcastReceiver? = null

    override fun onStartListening() {
        super.onStartListening()
        registerStateReceiver()
        refreshTile()
    }

    override fun onStopListening() {
        unregisterStateReceiver()
        super.onStopListening()
    }

    @SuppressLint("UnspecifiedRegisterReceiverFlag")
    private fun registerStateReceiver() {
        if (stateReceiver != null) {
            return
        }
        val receiver = object : android.content.BroadcastReceiver() {
            override fun onReceive(context: android.content.Context?, intent: android.content.Intent?) {
                refreshTile()
            }
        }
        val filter = android.content.IntentFilter(VesperVpnContract.EVENT_ACTION)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(receiver, filter, RECEIVER_NOT_EXPORTED)
        } else {
            registerReceiver(receiver, filter, VesperVpnContract.INTERNAL_BROADCAST_PERMISSION, null)
        }
        stateReceiver = receiver
    }

    private fun unregisterStateReceiver() {
        stateReceiver?.let { runCatching { unregisterReceiver(it) } }
        stateReceiver = null
    }

    override fun onClick() {
        super.onClick()
        val keyguard = getSystemService(android.app.KeyguardManager::class.java)
        if (keyguard?.isKeyguardLocked == true) {
            unlockAndRun { toggle() }
        } else {
            toggle()
        }
    }

    private fun toggle() {
        val alive = VesperProcessState.isVpnProcessAlive(this)
        val state = VesperVpnContract.readState(this)
            ?.let { runCatching { JSONObject(it) }.getOrNull() }
        val phase = if (!alive) "disconnected" else state?.optString("phase")
        if (phase == "connected" || phase == "connecting" || phase == "reconnecting") {
            startService(
                Intent(this, VesperVpnService::class.java)
                    .setAction(VesperVpnContract.ACTION_STOP),
            )
            updateTile(Tile.STATE_INACTIVE, "disconnected")
            return
        }
        if (VpnService.prepare(this) != null || !VesperVpnContract.planFile(this).isFile) {
            openApplication()
            return
        }
        val intent = Intent(this, VesperVpnService::class.java)
            .setAction(VesperVpnContract.ACTION_START)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            startForegroundService(intent)
        } else {
            startService(intent)
        }
        updateTile(Tile.STATE_ACTIVE, "connecting")
    }

    private fun refreshTile() {
        val alive = VesperProcessState.isVpnProcessAlive(this)
        val snapshot = if (!alive) {
            null
        } else {
            VesperVpnContract.readState(this)
                ?.let { runCatching { JSONObject(it) }.getOrNull() }
        }
        val rawPhase = snapshot?.optString("phase")
        val phase = when {
            rawPhase == "connected" && snapshot?.optString("engine") == "dns" -> "dns"
            rawPhase == "connecting" || rawPhase == "reconnecting" -> rawPhase
            rawPhase == "connected" -> "connected"
            else -> "disconnected"
        }
        val state = when (phase) {
            "connected", "dns" -> Tile.STATE_ACTIVE
            "connecting", "reconnecting" -> Tile.STATE_UNAVAILABLE
            else -> Tile.STATE_INACTIVE
        }
        updateTile(state, phase)
    }

    private fun updateTile(state: Int, phase: String) {
        qsTile?.apply {
            this.state = state
            label = "Vesper"
            contentDescription = "Vesper · ${VesperNativeStrings.tileState(this@VesperTileService, phase)}"
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                subtitle = VesperNativeStrings.tileState(this@VesperTileService, phase)
            }
            updateTile()
        }
    }

    @SuppressLint("StartActivityAndCollapseDeprecated")
    private fun openApplication() {
        val intent = Intent(this, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        val pending = PendingIntent.getActivity(
            this,
            0,
            intent,
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
            } else {
                PendingIntent.FLAG_UPDATE_CURRENT
            },
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startActivityAndCollapse(pending)
        } else {
            @Suppress("DEPRECATION")
            startActivityAndCollapse(intent)
        }
        updateTile(Tile.STATE_INACTIVE, "disconnected")
    }
}
