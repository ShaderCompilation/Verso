package app.versoreader.shared.dictionaries

import app.versoreader.shared.core.DictionaryManageError
import app.versoreader.shared.core.PackError
import app.versoreader.shared.imports.MessageSpec

/** The wording of a failed pack job or catalog fetch; null for a job the user cancelled. */
internal fun packErrorSpec(error: PackError): MessageSpec? = when (error) {
    PackError.Cancelled -> null
    is PackError.LowBattery -> MessageSpec(
        "dictionaries-error-low-battery",
        mapOf("percent" to error.percent.toString(), "minimum" to error.minimum.toString()),
    )
    is PackError.NotEnoughSpace -> MessageSpec(
        "dictionaries-error-no-space",
        mapOf("needed" to formatSize(error.needed), "free" to formatSize(error.free)),
    )
    PackError.DiskFull -> MessageSpec("dictionaries-error-disk-full")
    PackError.NoNetwork -> MessageSpec("dictionaries-error-no-network")
    PackError.Timeout, PackError.Unreachable, PackError.Tls, is PackError.HttpStatus, PackError.BadResponse ->
        MessageSpec("dictionaries-error-connection")
    PackError.Signature, PackError.Damaged, is PackError.CatalogInvalid -> MessageSpec("dictionaries-error-damaged")
    PackError.CatalogTooNew, is PackError.UpdateApp -> MessageSpec("dictionaries-error-update-app")
    PackError.StaleCatalog, PackError.NotOffered -> MessageSpec("dictionaries-error-stale")
    PackError.NotSetAside -> MessageSpec("dictionaries-error-not-set-aside")
    PackError.NotInstalled, is PackError.Storage, is PackError.Other -> MessageSpec("dictionaries-error-failed")
}

internal fun manageErrorSpec(error: DictionaryManageError): MessageSpec = when (error) {
    DictionaryManageError.UnknownDictionary -> MessageSpec("dictionaries-error-unknown")
    DictionaryManageError.NotChanged, DictionaryManageError.SaveFailed -> MessageSpec("dictionaries-error-save")
}

/** A size in decimal units with one digit after the point: 850 KB, 12.3 MB, 1.2 GB. */
internal fun formatSize(bytes: Long): String {
    val kb = 1_000L
    val mb = 1_000_000L
    val gb = 1_000_000_000L
    return when {
        bytes >= gb -> "${tenths(bytes, gb)} GB"
        bytes >= mb -> "${tenths(bytes, mb)} MB"
        else -> "${(bytes.coerceAtLeast(0) + kb - 1) / kb} KB"
    }
}

private fun tenths(bytes: Long, unit: Long): String {
    val rounded = (bytes * 10 + unit / 2) / unit
    return "${rounded / 10}.${rounded % 10}"
}
