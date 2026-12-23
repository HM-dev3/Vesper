package com.vesper.vesper

import io.vesper.libbox.NeighborEntry
import io.vesper.libbox.NeighborEntryIterator
import io.vesper.libbox.NetworkInterface
import io.vesper.libbox.NetworkInterfaceIterator
import io.vesper.libbox.RoutePrefix
import io.vesper.libbox.RoutePrefixIterator
import io.vesper.libbox.StringIterator

class StringArray(private val values: List<String>) : StringIterator {
    private val iterator = values.iterator()
    override fun hasNext(): Boolean = iterator.hasNext()
    override fun len(): Int = values.size
    override fun next(): String = iterator.next()
}

class RoutePrefixArray(private val values: List<RoutePrefix>) : RoutePrefixIterator {
    private val iterator = values.iterator()
    override fun hasNext(): Boolean = iterator.hasNext()
    override fun next(): RoutePrefix = iterator.next()
}

class NetworkInterfaceArray(private val values: List<NetworkInterface>) : NetworkInterfaceIterator {
    private val iterator = values.iterator()
    override fun hasNext(): Boolean = iterator.hasNext()
    override fun next(): NetworkInterface = iterator.next()
}

class NeighborEntryArray(private val values: List<NeighborEntry>) : NeighborEntryIterator {
    private val iterator = values.iterator()
    override fun hasNext(): Boolean = iterator.hasNext()
    override fun next(): NeighborEntry = iterator.next()
}
