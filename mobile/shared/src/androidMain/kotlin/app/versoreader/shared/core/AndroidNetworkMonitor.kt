package app.versoreader.shared.core

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import uniffi.verso_mobile.NetworkLink

/** Android's default network as the core's [NetworkLink]; reports each change to [onChange]. */
class AndroidNetworkMonitor(context: Context) {
    private val manager = context.getSystemService(ConnectivityManager::class.java)
    private var callback: ConnectivityManager.NetworkCallback? = null

    fun current(): NetworkLink {
        val manager = manager ?: return NetworkLink.OFF
        val network = manager.activeNetwork ?: return NetworkLink.OFF
        val capabilities = manager.getNetworkCapabilities(network) ?: return NetworkLink.OFF
        return link(capabilities)
    }

    /** Connected only with a validated internet route, so a captive portal counts as off. */
    private fun link(capabilities: NetworkCapabilities): NetworkLink =
        if (capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) &&
            capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
        ) {
            NetworkLink.CONNECTED
        } else {
            NetworkLink.OFF
        }

    /** Starts reporting; [onChange] runs on a system thread. */
    fun start(onChange: (NetworkLink) -> Unit) {
        val manager = manager ?: return
        stop()
        val next = object : ConnectivityManager.NetworkCallback() {
            // onAvailable carries no capabilities; onCapabilitiesChanged follows it at once.
            override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) =
                onChange(link(capabilities))

            // current() could still answer with the network that was just lost.
            override fun onLost(network: Network) = onChange(NetworkLink.OFF)
        }
        callback = next
        manager.registerDefaultNetworkCallback(next)
    }

    fun stop() {
        val registered = callback ?: return
        callback = null
        try {
            manager?.unregisterNetworkCallback(registered)
        } catch (_: IllegalArgumentException) {
        }
    }
}
