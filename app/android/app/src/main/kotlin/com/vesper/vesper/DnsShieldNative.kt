package com.vesper.vesper

class DnsSocketProtector(private val service: VesperVpnService) {
    fun protect(fd: Int): Boolean = service.protect(fd)

    fun bind(fd: Int): Boolean = service.bindDnsSocket(fd)
}

object DnsShieldNative {
    init {
        System.loadLibrary("vpn_core")
    }

    @JvmStatic
    external fun nativeStart(fd: Int, configJson: String, dataDir: String, protector: Any): String

    @JvmStatic
    external fun nativeStop()

    @JvmStatic
    external fun nativeSnapshot(sinceSeq: Long): String

    @JvmStatic
    external fun nativeApplyOverride(domain: String, allow: Boolean): Boolean

    @JvmStatic
    external fun nativeRemoveOverride(domain: String): Boolean

    @JvmStatic
    external fun nativeReloadFilter(): String

    @JvmStatic
    external fun nativeClearOverrides(): Boolean

    @JvmStatic
    external fun nativeGamingEnable(resolverId: String, jitterMs: Double): String

    @JvmStatic
    external fun nativeGamingDisable(): String

    @JvmStatic
    external fun nativeGamingScreen(screenOn: Boolean)
}
