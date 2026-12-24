package app.versoreader.shared.core

/** Reads the phone's battery when a download starts. */
fun interface BatteryMonitor {
    fun reading(): BatteryReading
}
