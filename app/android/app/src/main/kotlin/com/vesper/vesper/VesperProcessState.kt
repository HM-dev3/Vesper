package com.vesper.vesper

import android.app.ActivityManager
import android.content.Context

object VesperProcessState {
    @Suppress("DEPRECATION")
    fun isVpnProcessAlive(context: Context): Boolean {
        val manager = context.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
        val processName = "${context.packageName}:vpn"
        val processes = manager.runningAppProcesses
        if (processes?.any { it.processName == processName } == true) {
            return true
        }
        val running = runCatching { manager.getRunningServices(Int.MAX_VALUE) }.getOrNull()
        if (running?.any { it.process == processName } == true) {
            return true
        }
        return processes == null && running == null
    }
}
