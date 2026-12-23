package com.vesper.vesper

import org.json.JSONObject

object VesperGateNative {
    init {
        System.loadLibrary("vpn_core")
    }

    @JvmStatic
    external fun nativeGateCheck(
        appDataDir: String,
        versionName: String,
        versionCode: Long,
    ): String

    fun gateFailure(appDataDir: String): String? {
        val raw = try {
            nativeGateCheck(
                appDataDir,
                BuildConfig.VERSION_NAME,
                BuildConfig.VERSION_CODE.toLong(),
            )
        } catch (_: Throwable) {
            return "ERR_INTEGRITY_FAILED: native gate check failed"
        }
        return try {
            val payload = JSONObject(raw)
            if (payload.optBoolean("ok", false)) {
                null
            } else {
                payload.optString("message").ifBlank {
                    "ERR_UPDATE_REQUIRED: verification required"
                }
            }
        } catch (_: Throwable) {
            "ERR_INTEGRITY_FAILED: native gate response unreadable"
        }
    }
}
