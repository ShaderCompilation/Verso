package app.versoreader.shared.core

import android.util.Log
import java.io.File
import java.io.FileOutputStream
import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

/**
 * Kotlin-side logging: lines go to logcat and to `<data>/verso.log`, the same
 * file Rust's `log` output is appended to. Logging never throws.
 */
internal object VersoLog {
    private const val TAG = "Verso"
    private const val MAX_LOG_BYTES = 1L shl 20
    private val timestamp = DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'").withZone(ZoneOffset.UTC)
    private var stream: FileOutputStream? = null

    /** Opens `<filesDir>/verso/verso.log` for appending, replacing any previous file. */
    @Synchronized
    fun init(filesDir: String) {
        val old = stream
        stream = null
        try {
            old?.close()
        } catch (_: Exception) {
        }
        val dir = File(File(filesDir), "verso")
        val file = File(dir, "verso.log")
        try {
            if (!dir.exists() && !dir.mkdirs()) {
                Log.e(TAG, "cannot create log folder $dir")
                return
            }
            // Starts a new log past 1 MiB, as the Kindle's launcher does. This
            // runs before the Rust App opens and takes its append handle, so
            // both sides write the new file.
            if (file.length() > MAX_LOG_BYTES && !file.renameTo(File(dir, "verso.log.old"))) {
                Log.e(TAG, "cannot rotate log file $file")
            }
            stream = FileOutputStream(file, true)
        } catch (e: Exception) {
            Log.e(TAG, "cannot open log file $file: $e")
        }
    }

    fun d(component: String, message: String) = write(Log.DEBUG, "DEBUG", component, message)
    fun i(component: String, message: String) = write(Log.INFO, "INFO", component, message)
    fun w(component: String, message: String) = write(Log.WARN, "WARN", component, message)
    fun e(component: String, message: String) = write(Log.ERROR, "ERROR", component, message)

    private fun write(priority: Int, level: String, component: String, message: String) {
        Log.println(priority, TAG, "[$component] $message")
        val line = "${timestamp.format(Instant.now())} $level $component: $message\n"
        synchronized(this) {
            val out = stream ?: return
            try {
                out.write(line.toByteArray())
            } catch (_: Exception) {
                // Logcat still has the line; logging must never crash the app.
            }
        }
    }
}
