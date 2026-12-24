package com.vesper.vesper

import android.net.ConnectivityManager
import android.net.Network
import io.vesper.libbox.ExchangeContext
import io.vesper.libbox.LocalDNSTransport
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress

class VesperLocalDnsTransport(
    private val connectivity: ConnectivityManager,
    private val networkProvider: () -> Network?,
) : LocalDNSTransport {
    override fun raw(): Boolean = true

    override fun lookup(ctx: ExchangeContext, network: String, domain: String) {
        ctx.errnoCode(38)
    }

    override fun exchange(ctx: ExchangeContext, message: ByteArray) {
        val net = networkProvider()
        val servers = LinkedHashSet<InetAddress>()
        val primaryProps = net?.let { runCatching { connectivity.getLinkProperties(it) }.getOrNull() }
        primaryProps?.dnsServers?.let { servers.addAll(it) }
        if (servers.isEmpty()) {
            for (candidate in connectivity.allNetworks) {
                val caps = connectivity.getNetworkCapabilities(candidate) ?: continue
                if (!caps.hasTransport(android.net.NetworkCapabilities.TRANSPORT_VPN) &&
                    caps.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_INTERNET)
                ) {
                    runCatching { connectivity.getLinkProperties(candidate) }.getOrNull()
                        ?.dnsServers?.let { servers.addAll(it) }
                    if (servers.isNotEmpty()) break
                }
            }
        }
        for (server in servers) {
            runCatching {
                DatagramSocket().use { socket ->
                    socket.soTimeout = 2200
                    if (net != null) {
                        runCatching { net.bindSocket(socket) }
                    }
                    socket.send(DatagramPacket(message, message.size, InetSocketAddress(server, 53)))
                    val buffer = ByteArray(4096)
                    val reply = DatagramPacket(buffer, buffer.size)
                    socket.receive(reply)
                    if (reply.length >= 12) {
                        ctx.rawSuccess(reply.data.copyOf(reply.length))
                        return
                    }
                }
            }
        }
        ctx.errnoCode(110)
    }
}
