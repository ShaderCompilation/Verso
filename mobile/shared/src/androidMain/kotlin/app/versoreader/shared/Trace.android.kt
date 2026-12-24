package app.versoreader.shared

import android.os.Trace

internal actual fun beginTrace(name: String) = Trace.beginSection(name)

internal actual fun endTrace() = Trace.endSection()
